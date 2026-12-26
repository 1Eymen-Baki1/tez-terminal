#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod blocks;
mod config;
mod dialog;
mod grid;
mod keys;
mod lang;
mod panes;
mod search;
mod session;
mod shells;
mod shortcuts;
mod term_view;
mod theme;
mod workspace;

use futures::channel::mpsc;
use gpui::{
    AppContext, AssetSource, Bounds, SharedString, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Instant;

/// Açılış süresini ölçmek için.
pub static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

struct Icons;

macro_rules! icons {
    ($($name:literal),*) => {
        impl AssetSource for Icons {
            fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
                Ok(match path {
                    $(concat!($name, ".svg") => Some(Cow::Borrowed(
                        include_bytes!(concat!("../assets/icons/", $name, ".svg")).as_slice(),
                    )),)*
                    _ => None,
                })
            }
            fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
                Ok(Vec::new())
            }
        }
    };
}
icons!("plus", "chevron", "up", "copy", "command", "rerun", "close", "check", "win-min", "win-max", "win-restore", "win-close");

/// Pencere açılamadan ölürsek sessizce kaybolma, sebebini göster.
/// Aynı metin ayar klasöründeki error.txt dosyasına da yazılır.
fn fatal(message: &str) {
    static SHOWN: std::sync::Once = std::sync::Once::new();
    if SHOWN.is_completed() {
        return;
    }
    SHOWN.call_once(|| {});
    eprintln!("{message}");
    let log = config::folder().join("error.txt");
    if let Some(dir) = log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(log, message);
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            MessageBoxW(std::ptr::null_mut(), wide(message).as_ptr(), wide("Tez").as_ptr(), MB_OK | MB_ICONERROR);
        }
    }
}

fn main() {
    let main_thread = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == main_thread {
            fatal(&tf!("Tez beklenmedik bir hatayla durdu.\n\n{info}", "Tez stopped because of an unexpected error.\n\n{info}"));
        } else {
            eprintln!("{info}");
        }
    }));

    let _ = *STARTED;
    let (config, config_error) = config::Config::load();
    lang::set(&config.language);
    let shells = shells::detect();
    let channel = mpsc::unbounded();

    // Kabuk, pencereden önce başlar: ekran kartı ve yazı tipleri hazırlanırken
    // PowerShell de açılmış olur. Boyut, %100 ölçekte açılan pencereninkiyle aynıdır.
    let first = std::thread::spawn({
        let (shell, config, tx) = (shells::choose(&config.shell, &shells), config.clone(), channel.0.clone());
        move || {
            let size = session::Size { cols: 126, rows: 33, cell_w: 8, cell_h: 18 };
            session::Session::spawn(1, shell, &config, size, None, tx)
        }
    });

    gpui_platform::application().with_assets(Icons).run(move |cx| {
        let fonts: Vec<Cow<'static, [u8]>> = vec![
            Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-Italic.ttf")),
            Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMono-BoldItalic.ttf")),
        ];
        let _ = cx.text_system().add_fonts(fonts);

        let look = Rc::new(RefCell::new(term_view::Look {
            theme: theme::by_id(&config.theme).unwrap_or(0),
            font_px: config.font_size,
            config,
            glyphs: grid::Glyphs::new(),
        }));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1030.), px(660.)), cx))),
            titlebar: Some(TitlebarOptions {
                title: Some("Tez".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_min_size: Some(size(px(360.), px(200.))),
            app_id: Some("tez".into()),
            ..Default::default()
        };
        let window = cx.open_window(options, move |window, cx| {
            let first = first.join().unwrap_or_else(|_| Err(anyhow::anyhow!(lang::t("konsol oluşturulamadı", "could not create the console"))));
            cx.new(|cx| workspace::Workspace::new(first, look, shells, channel, config_error, window, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = window.await {
                fatal(&tf!("Tez penceresi açılamadı.\n\n{e:#}", "Tez could not open its window.\n\n{e:#}"));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
