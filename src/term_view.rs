use crate::blocks::{self, Layout};
use crate::config::Config;
use crate::dialog::Dialog;
use crate::grid::{Frame, Glyphs, wants_mouse};
use crate::keys;
use crate::lang::t as t_;
use crate::search::Search;
use crate::session::{Session, Size};
use crate::tf;
use crate::theme::{THEMES, Theme, hsla};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point as Cell, Side};
use alacritty_terminal::shell::BlockState;
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use gpui::{
    Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    FocusHandle, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, TextRun, UTF16Selection, Window,
    canvas, div, fill, font, point, prelude::*, px, size, svg,
};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const PAD_X: f32 = 10.;
pub const PAD_Y: f32 = 6.;

/// Bütün sekmelerin paylaştığı görünüm ayarları.
pub struct Look {
    pub config: Config,
    pub theme: usize,
    pub font_px: f32,
    pub glyphs: Glyphs,
}

impl Look {
    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme]
    }
}

pub type SharedLook = Rc<RefCell<Look>>;

/// Tuşa basıldığı andan sonucun çizildiği ana kadar geçen süre.
#[derive(Default)]
pub struct Latency {
    pressed: Option<Instant>,
    echoed: bool,
    samples: Vec<Duration>,
    /// Uygulama başladıktan sonra: ilk çizim ve kabuktan gelen ilk yazı.
    pub window: Option<Duration>,
    pub ready: Option<Duration>,
}

impl Latency {
    fn press(&mut self) {
        if self.pressed.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            self.pressed = Some(Instant::now());
            self.echoed = false;
        }
    }

    fn painted(&mut self) {
        if self.echoed && let Some(t) = self.pressed.take() {
            if self.samples.len() == 50 {
                self.samples.remove(0);
            }
            self.samples.push(t.elapsed());
        }
    }

    /// Son 50 tuşun ortancası, milisaniye.
    pub fn median(&self) -> Option<f32> {
        let mut s = self.samples.clone();
        s.sort();
        s.get(s.len() / 2).map(|d| d.as_secs_f32() * 1000.)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Output,
    Command,
}

/// Blok düğmelerinin açıklaması.
struct Tip(&'static str, &'static Theme);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(5.))
            .bg(hsla(t.chrome))
            .border_1()
            .border_color(hsla(t.line))
            .text_color(hsla(t.fg))
            .text_size(px(12.))
            .child(self.0)
    }
}

const TOOLBAR: f32 = 26.;

pub struct TermView {
    pub session: Session,
    pub focus: FocusHandle,
    pub latency: Latency,
    look: SharedLook,
    pub area: Bounds<Pixels>,
    pub search: Option<Search>,
    layout: Layout,
    /// Farenin üstünde durduğu ve klavyeyle seçilen blok.
    hover: Option<u32>,
    picked: Option<u32>,
    /// Az önce kopyalanan (blok, düğme); düğmede kısa süre onay işareti görünür.
    copied: Option<(u32, Part)>,
    /// Onay bekleyen çok satırlı yapıştırma.
    pending_paste: Option<String>,
    origin: Point<Pixels>,
    selecting: bool,
    /// Fare modundaki programa basılı olduğu bildirilen düğme.
    reported: Option<u8>,
    last_cell: Option<Cell>,
    scroll_rest: f32,
    /// Girdi yöntemi (IME) ya da ölü tuşla yazılmakta olan metin.
    composing: String,
}

impl TermView {
    pub fn new(session: Session, look: SharedLook, cx: &mut Context<Self>) -> Self {
        Self {
            session,
            focus: cx.focus_handle(),
            latency: Latency::default(),
            look,
            area: Bounds::default(),
            search: None,
            layout: Layout::default(),
            hover: None,
            picked: None,
            copied: None,
            pending_paste: None,
            origin: Point::default(),
            selecting: false,
            reported: None,
            last_cell: None,
            scroll_rest: 0.,
            composing: String::new(),
        }
    }

    pub fn wake(&mut self, cx: &mut Context<Self>) {
        self.session.acknowledge();
        self.latency.echoed = self.latency.pressed.is_some();
        cx.notify();
    }

    fn mode(&self) -> TermMode {
        *self.session.term.lock().mode()
    }

    fn input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        self.latency.press();
        self.picked = None;
        {
            let mut term = self.session.term.lock();
            term.selection = None;
            if term.grid().display_offset() != 0 {
                term.scroll_display(Scroll::Bottom);
                cx.notify();
            }
        }
        self.session.write(bytes);
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let text = {
            let mut term = self.session.term.lock();
            let text = term.selection_to_string();
            term.selection = None;
            text
        };
        cx.notify();
        match text.filter(|t| !t.is_empty()) {
            Some(t) => {
                cx.write_to_clipboard(ClipboardItem::new_string(t));
                true
            }
            None => false,
        }
    }

    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) else { return };
        // Sondaki satır sonu, yapıştırılan tek komutu hemen çalıştırırdı.
        let text = text.trim_end_matches(['\r', '\n']).to_string();
        let bracketed = self.mode().contains(TermMode::BRACKETED_PASTE);
        let ask = self.look.borrow().config.confirm_paste;
        if ask && !bracketed && text.contains(['\r', '\n']) {
            self.pending_paste = Some(text);
            cx.notify();
        } else {
            self.input(keys::paste(&text, bracketed), cx);
        }
    }

    fn answer_paste(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some(text) = self.pending_paste.take().filter(|_| yes) {
            self.input(keys::paste(&text, false), cx);
        }
        cx.notify();
    }

    fn paste_dialog(&self, t: &'static Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        const SHOWN: usize = 8;
        let text = self.pending_paste.as_ref()?;
        let count = text.lines().count();
        let mut code: Vec<_> = text.lines().take(SHOWN).map(|l| l.replace('\t', "    ").into()).collect();
        if count > SHOWN {
            code.push(tf!("… ve {} satır daha", "… and {} more lines", count - SHOWN).into());
        }
        let dialog = Dialog {
            title: tf!("{count} satır yapıştırılsın mı?", "Paste {count} lines?").into(),
            text: t_("Kabuk her satırı ayrı bir komut olarak hemen çalıştırabilir.", "The shell may run each line right away as its own command.").into(),
            code,
            yes: t_("Yapıştır", "Paste").into(),
            mono: self.look.borrow().config.font.clone().into(),
        };
        Some(dialog.render(t, cx, |v, yes, cx| v.answer_paste(yes, cx)))
    }

    /// Kapatılırsa yarım kalacak iş: çalışan komut ya da tam ekran program.
    pub fn busy(&self) -> Option<String> {
        let term = self.session.term.lock();
        let running = term.blocks().last().filter(|b| b.state == BlockState::Running).map(|b| b.command.clone());
        running.or_else(|| {
            term.mode().contains(TermMode::ALT_SCREEN).then(|| t_("Tam ekran bir program", "A full-screen program").to_string())
        })
    }

    pub fn scroll(&mut self, scroll: Scroll, cx: &mut Context<Self>) {
        let page = self.session.size.rows as i32 - 1;
        let mut term = self.session.term.lock();
        match scroll {
            Scroll::Delta(d) => blocks::scroll(&mut term, d),
            Scroll::PageUp => blocks::scroll(&mut term, page),
            Scroll::PageDown => blocks::scroll(&mut term, -page),
            edge => term.scroll_display(edge),
        }
        cx.notify();
    }

    /// Klavye kısayollarının uygulanacağı blok: seçili olan, yoksa en son komut.
    fn target(&self) -> Option<u32> {
        self.picked.or_else(|| blocks::step(&self.session.term.lock(), None, true))
    }

    fn pick(&mut self, older: bool, cx: &mut Context<Self>) {
        let mut term = self.session.term.lock();
        if let Some(id) = blocks::step(&term, self.picked, older) {
            self.picked = Some(id);
            let bottom = term.bottommost_line();
            if let Some(line) = term.block_start(id, bottom)
                && blocks::layout(&term).row_of(line).is_none()
            {
                blocks::show(&mut term, line, 1);
            }
        } else if !older {
            // En sondan sonrası: seçimi bırak, güncel isteme dön.
            self.picked = None;
            term.scroll_display(Scroll::Bottom);
        }
        cx.notify();
    }

    fn copy_block(&mut self, id: u32, part: Part, cx: &mut Context<Self>) {
        let text = {
            let term = self.session.term.lock();
            match part {
                Part::Output => blocks::output(&term, id),
                Part::Command => term.block(id).map(|b| b.command.clone()),
            }
        };
        let Some(text) = text else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some((id, part));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1200)).await;
            let _ = this.update(cx, |v, cx| {
                if v.copied == Some((id, part)) {
                    v.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn fold_block(&mut self, id: u32, cx: &mut Context<Self>) {
        blocks::toggle_fold(&mut self.session.term.lock(), id);
        cx.notify();
    }

    /// Komutu yeniden yazar ve çalıştırır. Kabuk meşgulse hiçbir şey yapmaz,
    /// yoksa komut o an çalışan programa yazılırdı.
    fn rerun(&mut self, id: u32, cx: &mut Context<Self>) {
        let command = {
            let term = self.session.term.lock();
            let idle = term.blocks().last().is_some_and(|b| b.state == BlockState::Prompt);
            term.block(id).filter(|_| idle).map(|b| b.command.clone())
        };
        if let Some(command) = command.filter(|c| !c.trim().is_empty()) {
            #[cfg(windows)]
            let rich = alacritty_terminal::tty::windows::conpty_bundled();
            #[cfg(not(windows))]
            let rich = false;
            self.input(keys::rerun(&command, rich), cx);
        }
    }

    fn set_query(&mut self, query: String, cx: &mut Context<Self>) {
        if let Some(s) = self.search.as_mut() {
            s.set_query(query, &mut self.session.term.lock());
            cx.notify();
        }
    }

    fn search_step(&mut self, older: bool, cx: &mut Context<Self>) {
        if let Some(s) = self.search.as_mut() {
            s.typing = true;
            s.step(older, &mut self.session.term.lock());
            cx.notify();
        }
    }

    fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search = None;
        cx.notify();
    }

    /// Arama kutusu açıkken basılan tuşlar. Düz harfler yazı yolundan gelir.
    fn on_search_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_ref() else { return };
        let m = e.keystroke.modifiers;
        let mut query = search.query.clone();
        match e.keystroke.key.as_str() {
            "escape" => self.close_search(cx),
            "enter" => self.search_step(!m.shift, cx),
            "up" => self.search_step(true, cx),
            "down" => self.search_step(false, cx),
            "backspace" => {
                if m.control {
                    query.clear();
                } else {
                    query.pop();
                }
                self.set_query(query, cx);
            }
            "v" if m.control => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    query.push_str(text.lines().next().unwrap_or(""));
                    self.set_query(query, cx);
                }
            }
            _ if m.control || m.alt || e.keystroke.key_char.is_none() => {}
            _ => return,
        }
        cx.stop_propagation();
    }

    fn on_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pending_paste.is_some() {
            match e.keystroke.key.as_str() {
                "enter" => self.answer_paste(true, cx),
                "escape" => self.answer_paste(false, cx),
                _ => {}
            }
            cx.stop_propagation();
            return;
        }
        // AltGr ile yazılan @ # { gibi işaretler Ctrl+Alt sayılmamalı.
        if e.prefer_character_input && e.keystroke.key_char.is_some() {
            return;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if key == "f" && m.control && m.shift && !m.alt {
            // Seçili bir kelime varsa onu ara.
            let picked = self.session.term.lock().selection_to_string();
            let query = picked.filter(|t| !t.is_empty() && !t.contains('\n'));
            let old = self.search.take().map(|s| s.query).unwrap_or_default();
            self.search = Some(Search::open());
            self.set_query(query.unwrap_or(old), cx);
            cx.stop_propagation();
            return;
        }
        if self.search.as_ref().is_some_and(|s| s.typing) {
            self.on_search_key(e, cx);
            return;
        }
        let only = |want: Modifiers| m == want;
        let ctrl = Modifiers { control: true, ..Default::default() };
        let ctrl_shift = Modifiers { shift: true, ..ctrl };
        let shift = Modifiers { shift: true, ..Default::default() };

        let handled = match key {
            "c" if only(ctrl) => self.copy(cx),
            "c" | "insert" if key == "c" && only(ctrl_shift) || key == "insert" && only(ctrl) => {
                self.copy(cx);
                true
            }
            "v" if only(ctrl) || only(ctrl_shift) => {
                self.paste(cx);
                true
            }
            "insert" if only(shift) => {
                self.paste(cx);
                true
            }
            "pageup" if only(shift) => {
                self.scroll(Scroll::PageUp, cx);
                true
            }
            "pagedown" if only(shift) => {
                self.scroll(Scroll::PageDown, cx);
                true
            }
            "up" if only(ctrl_shift) => {
                self.pick(true, cx);
                true
            }
            "down" if only(ctrl_shift) => {
                self.pick(false, cx);
                true
            }
            "o" | "r" | "g" if only(ctrl_shift) => {
                if let Some(id) = self.target() {
                    match key {
                        "o" => self.copy_block(id, Part::Output, cx),
                        "r" => self.rerun(id, cx),
                        _ => self.fold_block(id, cx),
                    }
                }
                true
            }
            "home" if only(ctrl_shift) => {
                self.scroll(Scroll::Top, cx);
                true
            }
            "end" if only(ctrl_shift) => {
                self.scroll(Scroll::Bottom, cx);
                true
            }
            _ => false,
        };
        if !handled {
            #[cfg(windows)]
            let enter = alacritty_terminal::tty::windows::conpty_bundled()
                .then(|| keys::encode_enter(&e.keystroke))
                .flatten();
            #[cfg(not(windows))]
            let enter = None;
            match enter.or_else(|| keys::encode(&e.keystroke, self.mode())) {
                Some(bytes) => self.input(bytes, cx),
                None => return,
            }
        }
        cx.stop_propagation();
    }

    /// Fare konumundaki hücre, hücrenin hangi yarısı olduğu ve ekrandaki satır/sütun.
    fn cell_at(&self, pos: Point<Pixels>) -> (Cell, Side, usize, usize) {
        let cell = self.look.borrow().glyphs.cell;
        let rel = pos - self.origin;
        let (cols, rows) = (self.session.size.cols, self.session.size.rows);
        let x = (rel.x / cell.width).max(0.);
        let row = (rel.y / cell.height).clamp(0., rows as f32 - 1.) as usize;
        let col = (x as usize).min(cols - 1);
        let side = if x >= cols as f32 || x.fract() > 0.5 { Side::Right } else { Side::Left };
        let line = self.layout.rows.get(row).or(self.layout.rows.last()).copied().unwrap_or(Line(row as i32));
        (Cell::new(line, Column(col)), side, row, col)
    }

    fn report_mouse(&self, code: u8, pos: Point<Pixels>, m: &Modifiers, release: bool) {
        let (cell, _, _, col) = self.cell_at(pos);
        let row = cell.line.0.max(0) as usize;
        let code = code + (m.shift as u8) * 4 + (m.alt as u8) * 8 + (m.control as u8) * 16;
        let bytes = if self.mode().contains(TermMode::SGR_MOUSE) {
            let end = if release { 'm' } else { 'M' };
            format!("\x1b[<{code};{};{}{end}", col + 1, row + 1).into_bytes()
        } else if row < 223 && col < 223 {
            let code = if release { 3 } else { code };
            vec![0x1b, b'[', b'M', 32 + code, 33 + col as u8, 33 + row as u8]
        } else {
            return;
        };
        self.session.write(bytes);
    }

    fn on_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if let Some(s) = self.search.as_mut() {
            s.typing = false;
        }
        let code = match e.button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        // Shift basılıysa program fareyi istese bile seçim yapılır.
        if wants_mouse(self.mode()) && !e.modifiers.shift {
            self.reported = Some(code);
            self.report_mouse(code, e.position, &e.modifiers, false);
            return;
        }
        match e.button {
            MouseButton::Left => {
                let (cell, side, ..) = self.cell_at(e.position);
                let kind = match e.click_count {
                    1 if e.modifiers.alt => SelectionType::Block,
                    1 => SelectionType::Simple,
                    2 => SelectionType::Semantic,
                    _ => SelectionType::Lines,
                };
                self.session.term.lock().selection = Some(Selection::new(kind, cell, side));
                self.selecting = true;
                cx.notify();
            }
            // PowerShell penceresindeki gibi: seçim varsa kopyalar, yoksa yapıştırır.
            MouseButton::Right => {
                if !self.copy(cx) {
                    self.paste(cx);
                }
            }
            _ => {}
        }
    }

    fn on_mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            if e.pressed_button != Some(MouseButton::Left) {
                self.selecting = false;
                return;
            }
            let bottom = self.origin.y
                + self.look.borrow().glyphs.cell.height * self.session.size.rows as f32;
            let step = if e.position.y < self.origin.y {
                1
            } else if e.position.y > bottom {
                -1
            } else {
                0
            };
            if step != 0 {
                blocks::scroll(&mut self.session.term.lock(), step);
            }
            let (cell, side, ..) = self.cell_at(e.position);
            if let Some(s) = self.session.term.lock().selection.as_mut() {
                s.update(cell, side);
            }
            cx.notify();
            return;
        }
        let mode = self.mode();
        let hover = if wants_mouse(mode) || e.pressed_button.is_some() { None } else { self.block_under(e.position) };
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
        let dragging = self.reported.is_some() && mode.contains(TermMode::MOUSE_DRAG);
        if (dragging || mode.contains(TermMode::MOUSE_MOTION)) && !e.modifiers.shift {
            let (cell, ..) = self.cell_at(e.position);
            if self.last_cell.replace(cell) != Some(cell) {
                self.report_mouse(32 + self.reported.unwrap_or(3), e.position, &e.modifiers, false);
            }
        }
    }

    fn block_under(&self, pos: Point<Pixels>) -> Option<u32> {
        // Düğmeler satırdan biraz taşar; fare onların üstündeyken blok değişmesin.
        if let Some(s) = self.layout.segs.iter().find(|s| Some(s.id) == self.hover) {
            let top = self.toolbar_top(s.first) + self.area.top();
            let right = self.area.right() - pos.x;
            if pos.y >= top && pos.y <= top + px(TOOLBAR) && right < px(230.) {
                return self.hover;
            }
        }
        let cell = self.look.borrow().glyphs.cell;
        let row = (pos.y - self.origin.y) / cell.height;
        if row < 0. {
            return None;
        }
        self.layout.seg_at(row as usize).map(|s| s.id)
    }

    /// Düğme çubuğunun panelin tepesine uzaklığı.
    fn toolbar_top(&self, row: usize) -> Pixels {
        let h = self.look.borrow().glyphs.cell.height;
        (px(PAD_Y) + h * row as f32 + (h - px(TOOLBAR)) / 2.).max(px(1.))
    }

    fn on_mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        if let Some(code) = self.reported.take() {
            self.report_mouse(code, e.position, &e.modifiers, true);
        }
        let mut term = self.session.term.lock();
        if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
            term.selection = None;
            drop(term);
            cx.notify();
        }
    }

    fn on_wheel(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let cell_h = self.look.borrow().glyphs.cell.height;
        self.scroll_rest += match e.delta {
            ScrollDelta::Lines(l) => l.y,
            ScrollDelta::Pixels(p) => p.y / cell_h,
        };
        let lines = self.scroll_rest.trunc() as i32;
        self.scroll_rest -= lines as f32;
        if lines == 0 {
            return;
        }
        let mode = self.mode();
        if wants_mouse(mode) && !e.modifiers.shift {
            let code = if lines > 0 { 64 } else { 65 };
            for _ in 0..lines.abs() {
                self.report_mouse(code, e.position, &e.modifiers, false);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // less, vim gibi tam ekran programlarda tekerlek ok tuşu olur.
            let key: &[u8] = match (lines > 0, mode.contains(TermMode::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            self.session.write(key.repeat(lines.unsigned_abs() as usize));
        } else {
            self.scroll(Scroll::Delta(lines), cx);
        }
    }

    fn layout(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Frame {
        let theme = {
            let look = &mut *self.look.borrow_mut();
            let family = look.config.font.clone();
            look.glyphs.update(&family, look.font_px, look.config.line_height, window);
            look.theme()
        };
        let cell = self.look.borrow().glyphs.cell;
        self.area = bounds;
        self.origin = bounds.origin + point(px(PAD_X), px(PAD_Y));
        let cols = ((bounds.size.width - px(PAD_X * 2.)) / cell.width) as usize;
        let rows = ((bounds.size.height - px(PAD_Y * 2.)) / cell.height) as usize;
        let sf = window.scale_factor();
        self.session.resize(Size {
            cols: cols.max(2),
            rows: rows.max(1),
            cell_w: (f32::from(cell.width) * sf) as u16,
            cell_h: (f32::from(cell.height) * sf) as u16,
        });
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let term = self.session.term.lock();
        let found = self.search.as_mut().map(|s| s.visible(&term)).unwrap_or_default();
        self.layout = blocks::layout(&term);
        Frame::capture(&term, theme, focused, &found, &self.layout, self.picked.or(self.hover))
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.look.borrow().theme();
        let cell = {
            let look = &mut *self.look.borrow_mut();
            frame.paint(bounds, self.origin, &mut look.glyphs, theme, window);
            look.glyphs.cell
        };

        if !self.composing.is_empty() {
            let (row, col) = frame.cursor_cell;
            let at = self.origin + point(cell.width * col as f32, cell.height * row as f32);
            let look = self.look.borrow();
            let run = TextRun {
                len: self.composing.len(),
                font: font(look.config.font.clone()),
                color: hsla(theme.fg),
                background_color: Some(hsla(theme.hover)),
                underline: Some(gpui::UnderlineStyle {
                    thickness: px(1.),
                    color: Some(hsla(theme.accent)),
                    wavy: false,
                }),
                strikethrough: None,
            };
            let text = self.composing.clone().into();
            let line = window.text_system().shape_line(text, look.glyphs.font_size, &[run], None);
            let _ = line.paint(at, cell.height, gpui::TextAlign::Left, None, window, cx);
        }

        // Geçmişte gezinirken nerede olduğunu gösteren çubuk.
        let (offset, history) = frame.scroll;
        if offset > 0 {
            let rows = self.session.size.rows as f32;
            let total = history as f32 + rows;
            let h = bounds.size.height;
            let thumb = (h * (rows / total)).max(px(24.));
            let top = (h - thumb) * ((history - offset) as f32 / history as f32);
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.right() - px(5.), bounds.top() + top),
                    size(px(4.), thumb),
                ),
                hsla(theme.muted).opacity(0.7),
            ));
        }
        self.latency.painted();
        let now = crate::STARTED.elapsed();
        self.latency.window.get_or_insert(now);
        if frame.cursor_cell != (0, 0) {
            self.latency.ready.get_or_insert(now);
        }
    }
}

impl TermView {
    /// Blokların sağ ucundaki süre, hata ve düğmeler.
    fn block_bars(&self, t: &'static Theme, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let term = self.session.term.lock();
        let layout = blocks::layout(&term);
        let idle = term.blocks().last().is_some_and(|b| b.state == BlockState::Prompt);
        let lit = self.picked.or(self.hover);
        let mut out = Vec::new();
        for s in &layout.segs {
            let Some(b) = term.block(s.id).filter(|b| blocks::is_command(b)) else { continue };
            let id = s.id;
            let lit = lit == Some(id);
            let failed = b.state == BlockState::Done(Some(false));
            let mut notes: Vec<(String, u32)> = Vec::new();
            if s.hidden > 0 {
                notes.push((tf!("{} satır gizli", "{} lines hidden", s.hidden), t.accent));
            }
            if failed {
                notes.push((t_("hata", "failed").into(), t.ansi[1]));
            }
            if let Some(d) = b.took.filter(|d| d.as_millis() >= if lit { 100 } else { 1000 }) {
                notes.push((blocks::duration(d), t.muted));
            }
            let width: usize = notes.iter().map(|(n, _)| n.chars().count() + 3).sum();
            // Uzun komutun üstünü örtme; fare gelince yine görünür.
            if !lit && (notes.is_empty() || !s.header || s.free < width) {
                continue;
            }
            let copied = self.copied.filter(|(c, _)| *c == id).map(|(_, p)| p);
            let button = |key: &'static str, icon: &'static str, tip: &'static str| {
                div()
                    .id((key, id as u64))
                    .size(px(22.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .hover(|s| s.bg(hsla(t.hover)))
                    .child(svg().path(icon).size(px(15.)).text_color(hsla(t.fg)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip, t)).into())
            };
            let icon = |part, plain| if copied == Some(part) { "check.svg" } else { plain };
            let bar = div()
                .id(("blok", id as u64))
                .absolute()
                .top(self.toolbar_top(s.first))
                .right(px(10.))
                .h(px(TOOLBAR))
                .flex()
                .items_center()
                .gap(px(2.))
                .px(px(if lit { 4. } else { 0. }))
                .cursor(CursorStyle::Arrow)
                .when(lit, |d| {
                    d.bg(hsla(t.chrome)).border_1().border_color(hsla(t.line)).rounded(px(6.))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(notes.into_iter().map(|(text, color)| {
                    div().px(px(5.)).whitespace_nowrap().text_size(px(12.)).text_color(hsla(color)).child(text)
                }))
                .when(s.hidden > 0, |d| d.on_click(cx.listener(move |v, _, _, cx| v.fold_block(id, cx))))
                .when(lit, |d| {
                    d.child(
                        button("cikti", icon(Part::Output, "copy.svg"), t_("Çıktıyı kopyala", "Copy output")).on_click(cx.listener(
                            move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.copy_block(id, Part::Output, cx);
                            },
                        )),
                    )
                    .child(
                        button("komut", icon(Part::Command, "command.svg"), t_("Komutu kopyala", "Copy command")).on_click(cx.listener(
                            move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.copy_block(id, Part::Command, cx);
                            },
                        )),
                    )
                    .when(idle, |d| {
                        d.child(button("tekrar", "rerun.svg", t_("Tekrar çalıştır", "Run again")).on_click(cx.listener(
                            move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.rerun(id, cx);
                            },
                        )))
                    })
                    .when(b.is_done(), |d| {
                        let (i, tip) = if b.folded { ("chevron.svg", t_("Çıktıyı aç", "Unfold output")) } else { ("up.svg", t_("Çıktıyı katla", "Fold output")) };
                        d.child(button("katla", i, tip).on_click(cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.fold_block(id, cx);
                        })))
                    })
                });
            out.push(bar.into_any_element());
        }
        out
    }

    fn search_bar(&self, t: &'static Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let s = self.search.as_ref()?;
        let button = |id: &'static str, icon: &'static str| {
            div()
                .id(id)
                .size(px(24.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .hover(|s| s.bg(hsla(t.hover)))
                .child(svg().path(icon).size(px(14.)).text_color(hsla(t.fg)))
        };
        let empty = s.query.is_empty();
        Some(
            div()
                .id("arama")
                .occlude()
                .absolute()
                .top(px(8.))
                .right(px(14.))
                .w(px(330.))
                .max_w(gpui::relative(0.9))
                .h(px(36.))
                .pl(px(10.))
                .pr(px(5.))
                .flex()
                .items_center()
                .gap(px(4.))
                .bg(hsla(t.chrome))
                .border_1()
                .border_color(hsla(if s.typing { t.accent } else { t.line }))
                .rounded(px(7.))
                .shadow_md()
                .cursor(CursorStyle::Arrow)
                .text_color(hsla(t.fg))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        if let Some(s) = this.search.as_mut() {
                            s.typing = true;
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .overflow_hidden()
                        // Uzun metinde yazılan uç görünsün.
                        .when(!empty, |d| d.child(div().flex_none().whitespace_nowrap().child(s.query.clone())))
                        .when(s.typing, |d| d.child(div().flex_none().w(px(1.5)).h(px(16.)).bg(hsla(t.cursor))))
                        .when(empty, |d| {
                            d.child(div().pl(px(3.)).text_color(hsla(t.muted)).child(t_("Geçmişte ara", "Search scrollback")))
                        }),
                )
                .child(div().flex_none().px(px(4.)).text_color(hsla(t.muted)).child(s.status()))
                .child(button("ara-yukari", "up.svg").on_click(cx.listener(|v, _, _, cx| v.search_step(true, cx))))
                .child(button("ara-asagi", "chevron.svg").on_click(cx.listener(|v, _, _, cx| v.search_step(false, cx))))
                .child(button("ara-kapat", "close.svg").on_click(cx.listener(|v, _, _, cx| v.close_search(cx)))),
        )
    }
}

impl Render for TermView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let paint_view = view.clone();
        let theme = self.look.borrow().theme();
        div()
            .id("terminal")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hsla(theme.bg))
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_wheel))
            .child(
                canvas(
                    move |bounds, window, cx| view.update(cx, |v, _| v.layout(bounds, window)),
                    move |bounds, frame, window, cx| {
                        let focus = paint_view.read(cx).focus.clone();
                        let handler = ElementInputHandler::new(bounds, paint_view.clone());
                        window.handle_input(&focus, handler, cx);
                        paint_view.update(cx, |v, cx| v.paint(bounds, frame, window, cx));
                    },
                )
                .size_full(),
            )
            .on_hover(cx.listener(|v, inside: &bool, _, cx| {
                if !inside && v.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .children(self.block_bars(theme, cx))
            .children(self.search_bar(theme, cx))
            .children(self.paste_dialog(theme, cx))
    }
}

/// Düz yazı, ölü tuşlar, emoji paneli ve IME buradan gelir.
impl EntityInputHandler for TermView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        if let Some(s) = self.search.as_ref().filter(|s| s.typing) {
            let query = s.query.clone() + text;
            self.set_query(query, cx);
        } else if !text.is_empty() {
            self.input(text.as_bytes().to_vec(), cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.to_string();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let cell = self.look.borrow().glyphs.cell;
        let term = self.session.term.lock();
        let p = term.grid().cursor.point;
        let row = self.layout.row_of(p.line).unwrap_or(0);
        Some(Bounds::new(
            self.origin + point(cell.width * p.column.0 as f32, cell.height * row as f32),
            cell,
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
