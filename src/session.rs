use crate::config::Config;
use crate::shells::Shell;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config as TermConfig, Term};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle};
use futures::channel::mpsc::UnboundedSender;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

pub type EventTx = UnboundedSender<(u64, Event)>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    pub cell_w: u16,
    pub cell_h: u16,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

impl From<Size> for WindowSize {
    fn from(s: Size) -> Self {
        WindowSize {
            num_lines: s.rows as u16,
            num_cols: s.cols as u16,
            cell_width: s.cell_w,
            cell_height: s.cell_h,
        }
    }
}

/// Okuma iş parçacığından arayüze köprü.
#[derive(Clone)]
pub struct Proxy {
    id: u64,
    tx: EventTx,
    /// Arayüz henüz çizmediyse ikinci "uyan" mesajı gönderilmez. Bir komut
    /// saniyede binlerce satır bassa da ekran kare başına bir kez çizilir.
    awake: Arc<AtomicBool>,
    pty: Arc<OnceLock<EventLoopSender>>,
}

#[cfg(test)]
impl Proxy {
    pub fn detached() -> Self {
        let tx = futures::channel::mpsc::unbounded().0;
        Self { id: 0, tx, awake: Default::default(), pty: Default::default() }
    }
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => {
                if !self.awake.swap(true, Ordering::AcqRel) {
                    let _ = self.tx.unbounded_send((self.id, Event::Wakeup));
                }
            }
            // Kabuğun sorularına arayüzü beklemeden cevap ver. ConPTY açılışta
            // bir cevap bekliyor, gecikirse ilk satır geç geliyor.
            Event::PtyWrite(text) => {
                if let Some(pty) = self.pty.get() {
                    let _ = pty.send(Msg::Input(text.into_bytes().into()));
                }
            }
            Event::MouseCursorDirty | Event::CursorBlinkingChange => {}
            e => {
                let _ = self.tx.unbounded_send((self.id, e));
            }
        }
    }
}

/// Çalışan bir kabuk ve onun ekran durumu.
pub struct Session {
    pub id: u64,
    pub shell: Shell,
    pub title: Option<String>,
    pub started: Instant,
    pub term: Arc<FairMutex<Term<Proxy>>>,
    pub size: Size,
    awake: Arc<AtomicBool>,
    pty: EventLoopSender,
}

pub fn term_config(cfg: &Config) -> TermConfig {
    let shape = match cfg.cursor.as_str() {
        "block" | "blok" => CursorShape::Block,
        "underline" | "altcizgi" => CursorShape::Underline,
        _ => CursorShape::Beam,
    };
    TermConfig {
        scrolling_history: cfg.scrollback_lines,
        default_cursor_style: CursorStyle { shape, blinking: false },
        ..Default::default()
    }
}

impl Session {
    /// `folder` verilmezse ayardaki başlangıç klasöründe açılır.
    pub fn spawn(
        id: u64,
        shell: Shell,
        cfg: &Config,
        size: Size,
        folder: Option<PathBuf>,
        tx: EventTx,
    ) -> anyhow::Result<Self> {
        let cwd = folder
            .filter(|p| p.is_dir())
            .or_else(|| Some(PathBuf::from(&cfg.start_folder)).filter(|p| p.is_dir()))
            .or_else(std::env::home_dir);

        let mut env = HashMap::from([
            ("COLORTERM".to_string(), "truecolor".to_string()),
            ("TERM_PROGRAM".to_string(), "Tez".to_string()),
            ("TERM_PROGRAM_VERSION".to_string(), env!("CARGO_PKG_VERSION").to_string()),
        ]);
        if !cfg!(windows) {
            env.insert("TERM".into(), "xterm-256color".into());
        }

        let mut args = shell.args.clone();
        if cfg.command_blocks {
            let (more, vars) = crate::shells::integration(&shell);
            args.extend(more);
            env.extend(vars);
        }

        // Windows program adını olduğu gibi alıyor, boşluklu yolu biz tırnaklıyoruz.
        let program = if cfg!(windows) && shell.program.contains(' ') {
            format!("\"{}\"", shell.program)
        } else {
            shell.program.clone()
        };
        let options = tty::Options {
            shell: Some(tty::Shell::new(program, args)),
            working_directory: cwd,
            drain_on_exit: true,
            env,
            #[cfg(windows)]
            escape_args: true,
        };

        let awake = Arc::new(AtomicBool::new(false));
        let cell = Arc::new(OnceLock::new());
        let proxy = Proxy { id, tx, awake: awake.clone(), pty: cell.clone() };
        let term = Arc::new(FairMutex::new(Term::new(term_config(cfg), &size, proxy.clone())));
        let pty = tty::new(&options, size.into(), id)?;
        let event_loop = EventLoop::new(term.clone(), proxy, pty, true, false)?;
        let sender = event_loop.channel();
        let _ = cell.set(sender.clone());
        event_loop.spawn();

        Ok(Self { id, shell, title: None, started: Instant::now(), term, size, awake, pty: sender })
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            let _ = self.pty.send(Msg::Input(bytes));
        }
    }

    pub fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            let _ = self.pty.send(Msg::Resize(size.into()));
            self.term.lock().resize(size);
        }
    }

    /// Arayüz uyandı; bundan sonraki çıktı yeni bir çizim isteyebilir.
    pub fn acknowledge(&self) {
        self.awake.store(false, Ordering::Release);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.pty.send(Msg::Shutdown);
    }
}
