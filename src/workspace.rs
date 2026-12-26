use crate::config::{self, Config};
use crate::dialog::Dialog;
use crate::lang::{self, t as t_};
use crate::session::{EventTx, Session, Size, term_config};
use crate::panes::{Dir, Node, Pane, neighbor};
use crate::shells::{self, Shell};
use crate::shortcuts::{self, GROUPS, Row};
use crate::term_view::{SharedLook, TermView};
use crate::tf;
use crate::theme::{self, THEMES, Theme, hsla};
use alacritty_terminal::event::Event;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    AnyElement, ClipboardItem, Context, CursorStyle, Entity, FontWeight, KeyDownEvent, MouseButton,
    MouseMoveEvent, SharedString, Subscription, Window, WindowControlArea, anchored, canvas, deferred, div,
    point, prelude::*, px, relative, svg,
};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const BAR: f32 = 38.;
const DEFAULT_FONT: &str = "JetBrains Mono";

struct Tab {
    id: u64,
    /// Yalnız son panel çıkarılırken bir anlığına boş kalır.
    root: Option<Node<Pane>>,
    /// Klavyenin yazdığı panel.
    focus: u64,
}

impl Tab {
    fn panes(&self) -> Vec<&Pane> {
        self.root.as_ref().map(|r| r.leaves()).unwrap_or_default()
    }

    fn focused(&self) -> Option<&Pane> {
        let panes = self.panes();
        panes.iter().find(|p| p.id == self.focus).or(panes.first()).copied()
    }

    fn title(&self) -> SharedString {
        self.focused().map(|p| p.title.clone()).unwrap_or_default()
    }
}

/// Kullanıcının kapatmak istediği şey.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Pane(u64),
    Tab(u64),
    Window,
}

pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    look: SharedLook,
    shells: Vec<(&'static str, Shell)>,
    default_shell: Shell,
    /// Arka planda hazır bekleyen kabuk; yeni sekme bunu alır.
    spare: Option<Session>,
    tx: EventTx,
    next_id: u64,
    menu: bool,
    help: bool,
    /// Çalışan komut yüzünden onay bekleyen kapatma.
    closing: Option<(Target, Vec<String>)>,
    /// Farenin sürüklediği panel çizgisi.
    drag: Option<u64>,
    show_latency: bool,
    notice: Option<SharedString>,
    config_time: Option<SystemTime>,
    refocus: bool,
    window_title: SharedString,
    _subs: Vec<Subscription>,
}

/// Kabuklar pencere başlığına kendi tam yollarını yazıyor; onu gösterme.
fn clean_title(raw: &str, shell: &Shell) -> String {
    let t = raw.trim();
    let lower = t.to_ascii_lowercase();
    if t.is_empty() || lower.ends_with(".exe") || lower == "windows powershell" {
        return shell.label.clone();
    }
    t.to_string()
}

impl Workspace {
    pub fn new(
        first: anyhow::Result<Session>,
        look: SharedLook,
        shells: Vec<(&'static str, Shell)>,
        (tx, mut rx): (EventTx, UnboundedReceiver<(u64, Event)>),
        config_error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_shell = shells::choose(&look.borrow().config.shell, &shells);
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.reload_config(cx);
            }
            cx.notify();
        });
        let mut this = Self {
            tabs: Vec::new(),
            active: 0,
            look,
            shells,
            default_shell,
            spare: None,
            tx,
            next_id: 2,
            menu: false,
            help: false,
            closing: None,
            drag: None,
            show_latency: false,
            notice: config_error.map(|e| tf!("Ayar dosyası okunamadı: {e}", "Could not read the settings file: {e}").into()),
            config_time: config::modified(),
            refocus: true,
            window_title: SharedString::default(),
            _subs: vec![activation],
        };
        this.check_font(cx);
        match first {
            Ok(s) => this.add(s, cx),
            Err(e) => this.notice = Some(tf!("Kabuk başlatılamadı: {e}", "Could not start the shell: {e}").into()),
        }
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            view.update(cx, |ws, cx| ws.may_close(Target::Window, cx)).unwrap_or(true)
        });
        cx.spawn(async move |this, cx| {
            while let Some((id, event)) = rx.next().await {
                if this.update(cx, |ws, cx| ws.on_event(id, event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        this.prepare_spare(cx);
        this
    }

    /// Bilgisayarda olmayan bir yazı tipi seçildiyse gömülü olana döner.
    /// Yoksa sistem orantılı bir yazı tipi verir ve sütunlar kayar.
    fn check_font(&mut self, cx: &Context<Self>) {
        let mut look = self.look.borrow_mut();
        let wanted = look.config.font.clone();
        if wanted == DEFAULT_FONT {
            return;
        }
        let names = cx.text_system().all_font_names();
        match names.into_iter().find(|n| n.eq_ignore_ascii_case(&wanted)) {
            Some(name) => look.config.font = name,
            None => {
                look.config.font = DEFAULT_FONT.into();
                self.notice = Some(tf!("\"{wanted}\" yazı tipi bulunamadı, {DEFAULT_FONT} kullanılıyor.", "Font \"{wanted}\" not found, using {DEFAULT_FONT}.").into());
            }
        }
    }

    fn size(&self, cx: &Context<Self>) -> Size {
        self.focused_view()
            .map(|v| v.read(cx).session.size)
            .unwrap_or(Size { cols: 120, rows: 30, cell_w: 8, cell_h: 18 })
    }

    fn start(&mut self, shell: Shell, folder: Option<PathBuf>, cx: &Context<Self>) -> anyhow::Result<Session> {
        let id = self.next_id;
        self.next_id += 1;
        let look = self.look.borrow();
        Session::spawn(id, shell, &look.config, self.size(cx), folder, self.tx.clone())
    }

    /// Açık kabuk yerleştikten sonra bir yenisini sessizce hazırlar. Erken başlarsa
    /// tam yazmaya başladığın anda işlemciyi ilk kabukla paylaşır.
    fn prepare_spare(&mut self, cx: &mut Context<Self>) {
        if !self.look.borrow().config.spare_tab {
            self.spare = None;
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = this.update(cx, |ws, cx| {
                if ws.spare.is_none() && ws.look.borrow().config.spare_tab {
                    ws.spare = ws.start(ws.default_shell.clone(), None, cx).ok();
                }
            });
        })
        .detach();
    }

    fn focused_view(&self) -> Option<&Entity<TermView>> {
        Some(&self.tabs.get(self.active)?.focused()?.view)
    }

    fn pane(&self, session: Session, cx: &mut Context<Self>) -> Pane {
        session.acknowledge();
        let title = clean_title(session.title.as_deref().unwrap_or(""), &session.shell).into();
        let id = session.id;
        let look = self.look.clone();
        Pane { id, title, view: cx.new(|cx| TermView::new(session, look, cx)) }
    }

    fn add(&mut self, session: Session, cx: &mut Context<Self>) {
        let pane = self.pane(session, cx);
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, Tab { id: pane.id, focus: pane.id, root: Some(Node::Leaf(pane)) });
        self.select(at, cx);
    }

    /// İstenen kabuğu açar; varsayılansa hazır bekleyeni kullanır. Hazır kabuk
    /// başlangıç klasöründedir, başka klasör isteniyorsa yenisi açılır.
    fn obtain(&mut self, shell: Shell, folder: Option<PathBuf>, cx: &mut Context<Self>) -> Option<Session> {
        let elsewhere = folder.as_ref().is_some_and(|f| {
            self.spare.as_ref().and_then(|s| s.term.lock().cwd().map(PathBuf::from)).as_ref() != Some(f)
        });
        if shell == self.default_shell
            && !elsewhere
            && let Some(s) = self.spare.take()
        {
            self.prepare_spare(cx);
            return Some(s);
        }
        match self.start(shell, folder, cx) {
            Ok(s) => Some(s),
            Err(e) => {
                self.notice = Some(tf!("Kabuk başlatılamadı: {e}", "Could not start the shell: {e}").into());
                None
            }
        }
    }

    /// Klavyenin olduğu paneli böler, yeni panelde aynı kabuk aynı klasörde açılır.
    fn split(&mut self, stacked: bool, cx: &mut Context<Self>) {
        self.menu = false;
        cx.notify();
        let Some(view) = self.focused_view() else { return };
        let (shell, size, folder) = {
            let s = &view.read(cx).session;
            (s.shell.clone(), s.size, s.term.lock().cwd().map(PathBuf::from))
        };
        if (stacked && size.rows < 8) || (!stacked && size.cols < 30) {
            self.notice = Some(t_("Bu panel daha fazla bölünemeyecek kadar küçük.", "This pane is too small to split again.").into());
            return;
        }
        let Some(session) = self.obtain(shell, folder, cx) else { return };
        let pane = self.pane(session, cx);
        let split_id = self.next_id;
        self.next_id += 1;
        let tab = &mut self.tabs[self.active];
        let target = tab.focused().map_or(0, |p| p.id);
        tab.focus = pane.id;
        tab.root = tab.root.take().map(|r| r.insert(target, pane, split_id, stacked));
        self.refocus = true;
    }

    /// Hemen kapatılabilir mi? Çalışan iş varsa önce sorar ve `false` döner.
    fn may_close(&mut self, target: Target, cx: &mut Context<Self>) -> bool {
        if !self.look.borrow().config.confirm_close {
            return true;
        }
        let busy: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| !matches!(target, Target::Tab(id) if t.id != id))
            .flat_map(|t| t.panes())
            .filter(|p| !matches!(target, Target::Pane(id) if p.id != id))
            .filter_map(|p| p.view.read(cx).busy())
            .collect();
        if busy.is_empty() {
            return true;
        }
        self.closing = Some((target, busy));
        self.menu = false;
        self.help = false;
        cx.notify();
        false
    }

    fn request_close(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.may_close(target, cx) {
            self.close_now(target, cx);
        }
    }

    fn close_now(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Pane(id) => self.close_pane(id, cx),
            Target::Tab(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    self.close(i, cx);
                }
            }
            Target::Window => cx.quit(),
        }
    }

    fn answer_close(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some((target, _)) = self.closing.take().filter(|_| yes) {
            self.close_now(target, cx);
        }
        self.refocus = true;
        cx.notify();
    }

    fn close_dialog(&self, t: &'static Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (target, busy) = self.closing.as_ref()?;
        let what = match target {
            Target::Pane(_) => t_("Bu panel", "this pane"),
            Target::Tab(_) => t_("Bu sekme", "this tab"),
            Target::Window => "Tez",
        };
        let code = busy.iter().take(5).map(|c| c.lines().next().unwrap_or("").to_string().into()).collect();
        let dialog = Dialog {
            title: tf!("{what} kapatılsın mı?", "Close {what}?").into(),
            text: t_("Çalışan iş var. Kapatırsan yarıda kesilir.", "Something is still running. Closing will stop it.").into(),
            code,
            yes: t_("Kapat", "Close").into(),
            mono: self.look.borrow().config.font.clone().into(),
        };
        Some(dialog.render(t, cx, |v, yes, cx| v.answer_close(yes, cx)))
    }

    fn close_pane(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(i) = self.tabs.iter().position(|t| t.panes().iter().any(|p| p.id == id)) else { return };
        let tab = &mut self.tabs[i];
        // Kapanan panelin yanındaki, sıradaki panel klavyeyi alır.
        let order: Vec<u64> = tab.panes().iter().map(|p| p.id).collect();
        let at = order.iter().position(|p| *p == id).unwrap_or(0);
        tab.root = tab.root.take().and_then(|r| r.remove(id));
        if tab.root.is_none() {
            self.close(i, cx);
            return;
        }
        if tab.focus == id {
            tab.focus = if at > 0 { order[at - 1] } else { order[1] };
        }
        self.refocus |= i == self.active;
        cx.notify();
    }

    /// Yön tuşuyla panel değiştirir. Tek panel varsa tuş kabuğa kalır.
    fn move_focus(&mut self, dir: Dir, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tabs.get_mut(self.active) else { return false };
        let areas: Vec<_> = tab.panes().iter().map(|p| (p.id, p.view.read(cx).area)).collect();
        if areas.len() < 2 {
            return false;
        }
        if let Some(id) = neighbor(tab.focus, &areas, dir) {
            tab.focus = id;
            self.refocus = true;
            cx.notify();
        }
        true
    }

    /// Fareyle başka panele tıklandıysa onu etkin say.
    fn sync_focus(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return };
        let hit = tab.panes().iter().find(|p| p.view.read(cx).focus.is_focused(window)).map(|p| p.id);
        if let Some(id) = hit {
            tab.focus = id;
        }
    }

    fn new_tab(&mut self, shell: Option<Shell>, cx: &mut Context<Self>) {
        self.menu = false;
        let shell = shell.unwrap_or_else(|| self.default_shell.clone());
        if let Some(s) = self.obtain(shell, None, cx) {
            self.add(s, cx);
        }
        cx.notify();
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.active = i.min(self.tabs.len().saturating_sub(1));
        self.refocus = true;
        cx.notify();
    }

    fn close(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            cx.quit();
            return;
        }
        let next = if i < self.active { self.active - 1 } else { self.active };
        self.select(next, cx);
    }

    fn on_event(&mut self, id: u64, event: Event, cx: &mut Context<Self>) {
        if let Some(spare) = self.spare.as_mut().filter(|s| s.id == id) {
            match event {
                Event::Wakeup => spare.acknowledge(),
                Event::Title(t) => spare.title = Some(t),
                Event::Exit | Event::ChildExit(_) => self.spare = None,
                _ => {}
            }
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.panes().iter().any(|p| p.id == id)) else { return };
        let Some(pane) = self.tabs[i].root.as_mut().and_then(|r| r.find_mut(id)) else { return };
        let view = pane.view.clone();
        match event {
            Event::Wakeup => {
                if i == self.active {
                    view.update(cx, |v, cx| v.wake(cx));
                    if self.show_latency {
                        cx.notify();
                    }
                } else {
                    view.read(cx).session.acknowledge();
                }
            }
            Event::Title(t) => {
                pane.title = clean_title(&t, &view.read(cx).session.shell).into();
                cx.notify();
            }
            Event::ResetTitle => {
                pane.title = view.read(cx).session.shell.label.clone().into();
                cx.notify();
            }
            Event::ClipboardStore(_, text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Event::ColorRequest(index, reply) => {
                let color = self.look.borrow().theme().query(index);
                view.read(cx).session.write(reply(theme::unpack(color)).into_bytes());
            }
            Event::TextAreaSizeRequest(reply) => {
                let s = &view.read(cx).session;
                s.write(reply(s.size.into()).into_bytes());
            }
            Event::Exit => {
                let s = &view.read(cx).session;
                // Hemen ölen kabuk bir hatadır; sebebi görünsün diye sekme açık kalır.
                if s.started.elapsed() < Duration::from_secs(2)
                    && self.tabs.len() == 1
                    && self.tabs[0].panes().len() == 1
                {
                    let name = s.shell.label.clone();
                    self.notice = Some(tf!("{name} açılır açılmaz kapandı.", "{name} closed as soon as it opened.").into());
                    cx.notify();
                } else {
                    self.close_pane(id, cx);
                }
            }
            _ => {}
        }
    }

    fn reload_config(&mut self, cx: &mut Context<Self>) {
        let time = config::modified();
        if time == self.config_time {
            return;
        }
        self.config_time = time;
        match Config::load() {
            (_, Some(e)) => self.notice = Some(tf!("Ayar dosyası okunamadı: {e}", "Could not read the settings file: {e}").into()),
            (cfg, None) => {
                self.notice = None;
                lang::set(&cfg.language);
                self.default_shell = shells::choose(&cfg.shell, &self.shells);
                {
                    let mut look = self.look.borrow_mut();
                    look.theme = theme::by_id(&cfg.theme).unwrap_or(0);
                    look.font_px = cfg.font_size;
                    look.config = cfg;
                }
                self.check_font(cx);
                let tc = term_config(&self.look.borrow().config);
                for p in self.tabs.iter().flat_map(|t| t.panes()) {
                    p.view.read(cx).session.term.lock().set_options(tc.clone());
                }
                self.spare = None;
                self.prepare_spare(cx);
            }
        }
        self.redraw(cx);
    }

    /// "konsol yeni · pencere 120 ms · kabuk 480 ms · tuş 8,3 ms". İlk iki sayı ilk sekmeye aittir.
    fn speed_text(&self, cx: &Context<Self>) -> String {
        let ms = |d: Option<Duration>| d.map_or("…".into(), |d| format!("{} ms", d.as_millis()));
        let mut parts = Vec::new();
        #[cfg(windows)]
        {
            use alacritty_terminal::tty::windows::conpty_bundled;
            parts.push(tf!("konsol {}", "console {}", if conpty_bundled() { t_("yeni", "new") } else { "Windows" }));
        }
        if let Some(p) = self.tabs.iter().flat_map(|t| t.panes()).find(|p| p.id == 1) {
            let l = &p.view.read(cx).latency;
            parts.push(tf!("pencere {}", "window {}", ms(l.window)));
            parts.push(tf!("kabuk {}", "shell {}", ms(l.ready)));
        }
        let key = self.focused_view().and_then(|v| v.read(cx).latency.median());
        parts.push(match key {
            Some(k) if lang::english() => format!("key {k:.1} ms"),
            Some(k) => format!("tuş {k:.1} ms").replace('.', ","),
            None => t_("tuş …", "key …").into(),
        });
        parts.join("  ·  ")
    }

    fn redraw(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = self.tabs.get(self.active) {
            for p in t.panes() {
                p.view.update(cx, |_, cx| cx.notify());
            }
        }
        cx.notify();
    }

    fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        {
            let mut look = self.look.borrow_mut();
            look.font_px = if by == 0. {
                look.config.font_size
            } else {
                (look.font_px + by).clamp(6., 72.)
            };
        }
        self.redraw(cx);
    }

    fn switch_language(&mut self, cx: &mut Context<Self>) {
        let id = if lang::english() { "tr" } else { "en" };
        lang::set(id);
        self.look.borrow_mut().config.language = id.into();
        if let Err(e) = config::save_language(id) {
            self.notice = Some(tf!("Dil kaydedilemedi: {e}", "Could not save the language: {e}").into());
        }
        self.config_time = config::modified();
        self.redraw(cx);
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.menu = false;
        match config::ensure_file() {
            Ok(p) => {
                self.config_time = config::modified();
                cx.open_with_system(&p);
            }
            Err(e) => self.notice = Some(tf!("Ayar dosyası oluşturulamadı: {e}", "Could not create the settings file: {e}").into()),
        }
        cx.notify();
    }

    /// Pencere kısayolları; terminalden önce bakılır.
    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_focus(window, cx);
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if self.closing.is_some() {
            match key {
                "enter" => self.answer_close(true, cx),
                "escape" => self.answer_close(false, cx),
                _ => {}
            }
            cx.stop_propagation();
            return;
        }
        if self.help {
            // Liste açıkken yazılanlar arkadaki kabuğa gitmesin.
            if key == "escape" || (key == "k" && m.control && m.shift) {
                self.help = false;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if key == "escape" && (self.menu || self.notice.is_some()) {
            self.menu = false;
            self.notice = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let dir = match key {
            "left" => Some(Dir::Left),
            "right" => Some(Dir::Right),
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        };
        if let Some(dir) = dir
            && m.alt
            && !m.control
            && !m.platform
        {
            let moved = if m.shift {
                let tab = self.tabs.get_mut(self.active);
                let nudged = tab.is_some_and(|t| t.root.as_mut().is_some_and(|r| r.nudge(t.focus, dir)));
                if nudged {
                    cx.notify();
                }
                nudged
            } else {
                self.move_focus(dir, cx)
            };
            if moved {
                cx.stop_propagation();
            }
            return;
        }
        if !m.control || m.platform || e.prefer_character_input {
            return;
        }
        let count = self.tabs.len().max(1);
        match (key, m.shift, m.alt) {
            ("t", true, false) => self.new_tab(None, cx),
            ("w", true, false) => {
                if let Some(id) = self.tabs.get(self.active).and_then(|t| t.focused()).map(|p| p.id) {
                    self.request_close(Target::Pane(id), cx);
                }
            }
            ("d", true, false) => self.split(false, cx),
            ("e", true, false) => self.split(true, cx),
            ("k", true, false) => {
                self.menu = false;
                self.help = true;
                cx.notify();
            }
            ("l", true, false) => {
                self.show_latency = !self.show_latency;
                cx.notify();
            }
            ("tab", false, false) => self.select((self.active + 1) % count, cx),
            ("tab", true, false) => self.select((self.active + count - 1) % count, cx),
            ("+" | "=", _, false) => self.zoom(1., cx),
            ("-", false, false) => self.zoom(-1., cx),
            ("0", false, false) => self.zoom(0., cx),
            (",", false, false) => self.open_settings(cx),
            (n, false, true) if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() && n != "0" => {
                let i = (n.as_bytes()[0] - b'1') as usize;
                if i < self.tabs.len() {
                    self.select(i, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn icon(name: &'static str, dim: f32, color: u32) -> impl IntoElement {
        svg().path(name).size(px(dim)).flex_none().text_color(hsla(color))
    }

    fn tab(&self, i: usize, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let tab = &self.tabs[i];
        let id = tab.id;
        let active = i == self.active;
        let group = SharedString::from(format!("sekme-{}", tab.id));
        div()
            .id(("sekme", tab.id))
            .group(group.clone())
            .h_full()
            .flex()
            .flex_1()
            .min_w(px(72.))
            .max_w(px(210.))
            .items_center()
            .gap(px(6.))
            .pl(px(12.))
            .pr(px(6.))
            .border_t_2()
            .border_color(if active { hsla(t.accent) } else { gpui::transparent_black() })
            .when(active, |d| d.bg(hsla(t.bg)).text_color(hsla(t.fg)))
            .when(!active, |d| d.text_color(hsla(t.muted)).hover(|s| s.bg(hsla(t.hover))))
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.select(i, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.request_close(Target::Tab(id), cx)))
            .child(div().flex_1().min_w_0().truncate().child(tab.title()))
            .child(
                div()
                    .id(("kapat", tab.id))
                    .size(px(22.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .when(!active, |d| d.invisible().group_hover(group, |s| s.visible()))
                    .hover(|s| s.bg(hsla(t.hover)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.request_close(Target::Tab(id), cx)))
                    .child(Self::icon("close.svg", 14., if active { t.fg } else { t.muted })),
            )
            .into_any_element()
    }

    fn square(id: &'static str, icon: &'static str, width: f32, t: &Theme) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .h_full()
            .w(px(width))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .hover(|s| s.bg(hsla(t.hover)))
            .child(Self::icon(icon, 16., t.muted))
    }

    fn menu_row(id: impl Into<gpui::ElementId>, label: String, hint: &str, t: &Theme) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .h(px(30.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(24.))
            .rounded(px(4.))
            .hover(|s| s.bg(hsla(t.hover)))
            .child(div().flex_1().whitespace_nowrap().child(label))
            .when(!hint.is_empty(), |d| {
                d.child(div().flex_none().text_color(hsla(t.muted)).child(hint.to_string()))
            })
    }

    fn menu(&self, t: &'static Theme, cx: &mut Context<Self>) -> AnyElement {
        let line = || div().h(px(1.)).my(px(5.)).bg(hsla(t.line));
        let mut list = div()
            .id("menu")
            .occlude()
            .w(px(310.))
            .p(px(5.))
            .flex()
            .flex_col()
            .bg(hsla(t.chrome))
            .border_1()
            .border_color(hsla(t.line))
            .rounded(px(7.))
            .shadow_lg()
            .text_color(hsla(t.fg))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = false;
                cx.notify();
            }));
        for (n, (_, shell)) in self.shells.iter().enumerate() {
            let s = shell.clone();
            let hint = if *shell == self.default_shell { "Ctrl+Shift+T" } else { "" };
            list = list.child(
                Self::menu_row(("kabuk", n), shell.label.clone(), hint, t)
                    .on_click(cx.listener(move |this, _, _, cx| this.new_tab(Some(s.clone()), cx))),
            );
        }
        list = list.child(line());
        let current = self.look.borrow().theme;
        for (n, th) in THEMES.iter().enumerate() {
            list = list.child(
                Self::menu_row(("tema", n), t_(th.label.0, th.label.1).into(), "", t)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .rounded(px(3.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(hsla(t.line))
                            .children([th.bg, th.ansi[1], th.ansi[2], th.ansi[3], th.accent].map(|c| {
                                div().w(px(9.)).h(px(12.)).bg(hsla(c))
                            })),
                    )
                    .child(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .when(n == current, |d| d.child(Self::icon("check.svg", 14., t.accent))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.look.borrow_mut().theme = n;
                        if let Err(e) = config::save_theme(THEMES[n].id) {
                            this.notice = Some(tf!("Tema kaydedilemedi: {e}", "Could not save the theme: {e}").into());
                        }
                        this.config_time = config::modified();
                        this.redraw(cx);
                    })),
            );
        }
        list = list
            .child(line())
            .child(
                Self::menu_row("bol-sag", t_("Sağa böl", "Split right").into(), "Ctrl+Shift+D", t)
                    .on_click(cx.listener(|this, _, _, cx| this.split(false, cx))),
            )
            .child(
                Self::menu_row("bol-alt", t_("Alta böl", "Split down").into(), "Ctrl+Shift+E", t)
                    .on_click(cx.listener(|this, _, _, cx| this.split(true, cx))),
            )
            .child(line())
            .child(
                Self::menu_row("gecikme", t_("Hız sayılarını göster", "Show speed numbers").into(), "Ctrl+Shift+L", t).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.show_latency = !this.show_latency;
                        this.menu = false;
                        cx.notify();
                    }),
                ),
            )
            .child(
                Self::menu_row("ayarlar", t_("Ayar dosyasını aç", "Open settings file").into(), "Ctrl+,", t)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings(cx))),
            )
            .child(
                Self::menu_row("dil", "Dil / Language".into(), t_("Türkçe", "English"), t)
                    .on_click(cx.listener(|this, _, _, cx| this.switch_language(cx))),
            )
            .child(
                Self::menu_row("kisayollar", t_("Kısayollar", "Shortcuts").into(), "Ctrl+Shift+K", t).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.menu = false;
                        this.help = true;
                        cx.notify();
                    },
                )),
            );
        deferred(anchored().snap_to_window_with_margin(px(8.)).offset(point(px(0.), px(BAR + 4.))).child(list))
            .with_priority(1)
            .into_any_element()
    }

    /// Panel ağacını çizer.
    fn node(&self, n: &Node<Pane>, tab: &Tab, t: &'static Theme, cx: &mut Context<Self>) -> AnyElement {
        let s = match n {
            Node::Leaf(p) => {
                let dim = p.id != tab.focus && tab.panes().len() > 1;
                return div().size_full().when(dim, |d| d.opacity(0.6)).child(p.view.clone()).into_any_element();
            }
            Node::Split(s) => s,
        };
        let id = s.id;
        let area = s.area.clone();
        let side = |share: f32, child: AnyElement| {
            div().flex_grow(share).flex_shrink(1.).flex_basis(px(0.)).min_w_0().min_h_0().child(child)
        };
        let first = self.node(&s.first, tab, t, cx);
        let second = self.node(&s.second, tab, t, cx);
        let divider = div()
            .id(("ayrac", id))
            .flex()
            .flex_none()
            .bg(hsla(t.line))
            .hover(|d| d.bg(hsla(t.accent)))
            .map(|d| {
                if s.stacked {
                    d.h(px(4.)).w_full().cursor(CursorStyle::ResizeUpDown)
                } else {
                    d.w(px(4.)).h_full().cursor(CursorStyle::ResizeLeftRight)
                }
            })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                this.drag = Some(id);
                cx.stop_propagation();
            }));
        div()
            .relative()
            .size_full()
            .flex()
            .when(s.stacked, |d| d.flex_col())
            .child(canvas(move |b, _, _| area.set(b), |_, _, _, _| {}).absolute().size_full())
            .child(side(s.ratio, first))
            .child(divider)
            .child(side(1. - s.ratio, second))
            .into_any_element()
    }

    fn on_drag(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.drag else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let split = self.tabs.get_mut(self.active).and_then(|t| t.root.as_mut()).and_then(|r| r.split_mut(id));
        if let Some(s) = split {
            let b = s.area.get();
            let share = if s.stacked {
                (e.position.y - b.top()) / b.size.height
            } else {
                (e.position.x - b.left()) / b.size.width
            };
            s.ratio = share.clamp(0.1, 0.9);
            cx.notify();
        }
    }

    fn help(&self, t: &'static Theme, cx: &mut Context<Self>) -> AnyElement {
        let cap = |text: &'static str| {
            div()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(hsla(t.hover))
                .border_1()
                .border_color(hsla(t.line))
                .whitespace_nowrap()
                .child(text)
        };
        let row = |(keys_tr, keys_en, tr, en): &Row| {
            let (keys, what) = (t_(keys_tr, keys_en), t_(tr, en));
            let mut left = div().w(px(250.)).flex_none().flex().flex_wrap().items_center().gap(px(4.));
            for (i, combo) in shortcuts::keys(keys).into_iter().enumerate() {
                if i > 0 {
                    left = left.child(div().text_color(hsla(t.muted)).child("/"));
                }
                left = left.children(combo.into_iter().map(cap));
            }
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .py(px(4.))
                .child(left)
                .child(div().flex_1().min_w_0().child(what))
        };
        let groups = GROUPS.iter().map(|g| {
            div()
                .pb(px(14.))
                .child(
                    div()
                        .pb(px(4.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hsla(t.accent))
                        .child(t_(g.title.0, g.title.1)),
                )
                .children(g.rows.iter().map(row))
        });
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.help = false;
            cx.notify();
        };
        let panel = div()
            .id("kisayol-paneli")
            .occlude()
            .w(px(680.))
            .max_w(relative(0.94))
            .max_h(relative(0.88))
            .flex()
            .flex_col()
            .bg(hsla(t.chrome))
            .border_1()
            .border_color(hsla(t.line))
            .rounded(px(9.))
            .shadow_lg()
            .text_size(px(13.))
            .text_color(hsla(t.fg))
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| close(this, cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl(px(20.))
                    .pr(px(12.))
                    .py(px(10.))
                    .border_b_1()
                    .border_color(hsla(t.line))
                    .child(div().flex_1().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(t_("Kısayollar", "Shortcuts")))
                    .child(
                        div()
                            .id("kisayol-kapat")
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .hover(|s| s.bg(hsla(t.hover)))
                            .child(Self::icon("close.svg", 16., t.fg))
                            .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                    ),
            )
            .child(
                div()
                    .id("kisayol-liste")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(20.))
                    .pt(px(14.))
                    .children(groups),
            );
        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.45))
                .child(panel),
        )
        .with_priority(2)
        .into_any_element()
    }

    fn caption(&self, t: &'static Theme, window: &Window) -> impl IntoElement {
        let max = if window.is_maximized() { "win-restore.svg" } else { "win-max.svg" };
        let button = |id, icon, area| {
            Self::square(id, icon, 46., t).window_control_area(area)
        };
        div()
            .h_full()
            .flex()
            .flex_none()
            .child(button("kucult", "win-min.svg", WindowControlArea::Min))
            .child(button("buyut", max, WindowControlArea::Max))
            .child(
                button("pencere-kapat", "win-close.svg", WindowControlArea::Close)
                    .hover(|s| s.bg(gpui::rgb(0xC42B1C))),
            )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.look.borrow().theme();
        if std::mem::take(&mut self.refocus) {
            if let Some(view) = self.focused_view() {
                let handle = view.read(cx).focus.clone();
                window.focus(&handle, cx);
            }
        } else {
            self.sync_focus(window, cx);
        }
        let title = self.tabs.get(self.active).map(|t| t.title()).unwrap_or_default();
        if title != self.window_title {
            window.set_window_title(&format!("{title} - Tez"));
            self.window_title = title;
        }

        let tabs: Vec<_> = (0..self.tabs.len()).map(|i| self.tab(i, t, cx)).collect();
        let latency = self.show_latency.then(|| self.speed_text(cx));
        let menu = self.menu.then(|| self.menu(t, cx));
        let closing = self.close_dialog(t, cx);
        let help = self.help.then(|| self.help(t, cx));
        let content = self
            .tabs
            .get(self.active)
            .and_then(|tab| tab.root.as_ref().map(|root| self.node(root, tab, t, cx)));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(hsla(t.bg))
            .font_family(if cfg!(windows) { "Segoe UI" } else { "DejaVu Sans" })
            .text_size(px(12.5))
            .relative()
            .capture_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(Self::on_drag))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .children(help)
            .children(closing)
            .child(
                div()
                    .h(px(BAR))
                    .w_full()
                    .flex()
                    .flex_none()
                    .bg(hsla(t.chrome))
                    .child(div().flex().min_w_0().flex_shrink(1.).children(tabs))
                    .child(
                        Self::square("yeni", "plus.svg", 34., t)
                            .on_click(cx.listener(|this, _, _, cx| this.new_tab(None, cx))),
                    )
                    .child(
                        div()
                            .h_full()
                            .flex_none()
                            .children(menu)
                            .child(Self::square("ac", "chevron.svg", 28., t).on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.menu = !this.menu;
                                    cx.notify();
                                },
                            ))),
                    )
                    .child(
                        div()
                            .id("surukle")
                            .h_full()
                            .flex_1()
                            .min_w(px(40.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .px(px(12.))
                            .window_control_area(WindowControlArea::Drag)
                            .text_color(hsla(t.muted))
                            .children(latency),
                    )
                    .when(cfg!(windows), |d| d.child(self.caption(t, window))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(content),
            )
            .children(self.notice.clone().map(|text| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(7.))
                    .bg(hsla(t.chrome))
                    .border_t_1()
                    .border_color(hsla(t.ansi[1]))
                    .text_color(hsla(t.fg))
                    .child(div().flex_1().min_w_0().child(text))
                    .child(
                        div()
                            .id("bildirim-kapat")
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hsla(t.accent))
                            .child(t_("Kapat", "Dismiss"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            })),
                    )
            }))
    }
}
