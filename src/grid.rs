//! Hücre ızgarasını çizen katman. Metin düzenleme motorunu her karede
//! çalıştırmak yerine her karakterin glifini bir kez bulup saklar.

use crate::session::Proxy;
use crate::theme::{Theme, hsla, mix};
use crate::blocks::{Layout, is_command};
use alacritty_terminal::grid::Indexed;
use alacritty_terminal::index::{Column, Point as Cell};
use alacritty_terminal::shell::BlockState;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use gpui::{
    Bounds, Font, FontId, FontStyle, FontWeight, GlyphId, Pixels, Point, TextRun,
    Window, fill, font, point, px, size,
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Glyph {
    font: FontId,
    id: GlyphId,
    emoji: bool,
    offset: Point<Pixels>,
}

/// Yazı tipi ölçüleri ve glif önbelleği. Bütün sekmeler aynısını kullanır.
pub struct Glyphs {
    fonts: [Font; 4],
    pub font_size: Pixels,
    pub cell: gpui::Size<Pixels>,
    baseline: Pixels,
    ascii: [Vec<Option<Glyph>>; 4],
    other: HashMap<(u8, String), Vec<Glyph>>,
    key: (String, f32, f32, f32),
}

impl Glyphs {
    pub fn new() -> Self {
        Self {
            fonts: std::array::from_fn(|_| font("JetBrains Mono")),
            font_size: px(14.),
            cell: size(px(8.), px(18.)),
            baseline: px(14.),
            ascii: std::array::from_fn(|_| Vec::new()),
            other: HashMap::new(),
            key: (String::new(), 0., 0., 0.),
        }
    }

    /// Yazı tipi, boyut ya da ekran ölçeği değiştiyse her şeyi yeniden ölçer.
    pub fn update(&mut self, family: &str, font_px: f32, spacing: f32, window: &Window) {
        let scale = window.scale_factor();
        let key = (family.to_string(), font_px, spacing, scale);
        if key == self.key {
            return;
        }
        self.key = key;
        self.font_size = px(font_px);
        self.fonts = std::array::from_fn(|i| {
            let mut f = font(family.to_string());
            f.weight = if i & 1 != 0 { FontWeight::BOLD } else { FontWeight::NORMAL };
            f.style = if i & 2 != 0 { FontStyle::Italic } else { FontStyle::Normal };
            f
        });

        let ts = window.text_system();
        let id = ts.resolve_font(&self.fonts[0]);
        let advance = ts.ch_advance(id, self.font_size).unwrap_or(self.font_size * 0.6);
        let ascent = f32::from(ts.ascent(id, self.font_size));
        // Bazı platformlar alt payı eksi, bazıları artı verir.
        let descent = f32::from(ts.descent(id, self.font_size)).abs();
        // Hücreler ekran pikseline oturunca hem net görünür hem glif önbelleği küçük kalır.
        let snap = |v: f32| (v * scale).round().max(1.) / scale;
        let natural = snap(ascent + descent);
        let height = snap(natural * spacing);
        self.cell = size(px(snap(f32::from(advance))), px(height));
        self.baseline = px(snap((height - natural) / 2. + ascent));
        self.ascii = std::array::from_fn(|_| vec![None; 128]);
        self.other.clear();
    }

    fn shape(&self, text: &str, style: u8, window: &Window) -> Vec<Glyph> {
        let run = TextRun {
            len: text.len(),
            font: self.fonts[style as usize].clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text.to_string().into(), self.font_size, &[run], None);
        line.runs
            .iter()
            .flat_map(|r| {
                r.glyphs.iter().map(|g| Glyph {
                    font: r.font_id,
                    id: g.id,
                    emoji: g.is_emoji,
                    offset: g.position,
                })
            })
            .collect()
    }

    fn paint(&mut self, cell: &DrawCell, origin: Point<Pixels>, window: &mut Window) {
        let base = origin + point(px(0.), self.baseline);
        let color = hsla(cell.fg);
        let draw = |g: &Glyph, window: &mut Window| {
            let at = base + g.offset;
            let _ = if g.emoji {
                window.paint_emoji(at, g.font, g.id, self.font_size)
            } else {
                window.paint_glyph(at, g.font, g.id, self.font_size, color)
            };
        };
        if cell.extra.is_none() && cell.ch.is_ascii() {
            let slot = self.ascii[cell.style as usize][cell.ch as usize];
            let glyph = slot.or_else(|| self.shape(cell.ch.encode_utf8(&mut [0; 4]), cell.style, window).first().copied());
            if let Some(g) = glyph {
                draw(&g, window);
                self.ascii[cell.style as usize][cell.ch as usize] = glyph;
            }
            return;
        }
        let mut text = String::from(cell.ch);
        if let Some(extra) = &cell.extra {
            text.extend(extra.iter());
        }
        let key = (cell.style, text);
        if !self.other.contains_key(&key) {
            let shaped = self.shape(&key.1, cell.style, window);
            self.other.insert(key.clone(), shaped);
        }
        for g in &self.other[&key] {
            draw(g, window);
        }
    }
}

struct DrawCell {
    col: u16,
    row: u16,
    ch: char,
    extra: Option<Box<[char]>>,
    style: u8,
    fg: u32,
}

struct Span {
    row: u16,
    from: u16,
    to: u16,
    color: u32,
}

/// Bir komut bloğunun kenar çizgisi, üst ayracı ve vurgusu.
struct Strip {
    first: usize,
    last: usize,
    color: u32,
    tint: Option<u32>,
    rule: Option<u32>,
}

fn strips(term: &Term<Proxy>, theme: &Theme, layout: &Layout, lit: Option<u32>) -> Vec<Strip> {
    // Üstte bloğu bilinmeyen çıktı varsa o da ayrılır.
    let mut before = layout.segs.first().is_some_and(|s| s.first > 0);
    let mut out = Vec::new();
    for s in &layout.segs {
        let Some(b) = term.block(s.id) else { continue };
        let command = is_command(b);
        // Çizgi, bir komutu üstündekinden ayırır; boş istemlerin arasına konmaz.
        let rule = (s.header && s.first > 0 && (command || before)).then_some(theme.line);
        before = command;
        if !command && rule.is_none() {
            continue;
        }
        out.push(Strip {
            first: s.first,
            last: s.last,
            color: match b.state {
                BlockState::Done(Some(false)) => theme.ansi[1],
                BlockState::Running => theme.accent,
                BlockState::Prompt => theme.bg,
                BlockState::Done(_) => theme.line,
            },
            tint: (command && lit == Some(s.id)).then(|| mix(theme.bg, theme.fg, 0.05)),
            rule,
        });
    }
    out
}

/// Terminal kilidi altında alınan kare. Çizim kilit bırakıldıktan sonra yapılır,
/// böylece ekran boyanırken kabuk çıktısı beklemez.
pub struct Frame {
    cells: Vec<DrawCell>,
    backgrounds: Vec<Span>,
    lines: Vec<(Span, LineKind)>,
    cursor: Option<(CursorShape, u16, u16, u16)>,
    strips: Vec<Strip>,
    pub cursor_cell: (usize, usize),
    pub scroll: (usize, usize),
}

#[derive(Clone, Copy, PartialEq)]
enum LineKind {
    Under,
    Curl,
    Double,
    Strike,
}

fn push_span(list: &mut Vec<Span>, row: u16, col: u16, width: u16, color: u32) {
    if let Some(last) = list.last_mut()
        && last.row == row
        && last.to == col
        && last.color == color
    {
        last.to += width;
        return;
    }
    list.push(Span { row, from: col, to: col + width, color });
}

impl Frame {
    pub fn capture(
        term: &Term<Proxy>,
        theme: &Theme,
        focused: bool,
        found: &[(Match, bool)],
        layout: &Layout,
        lit: Option<u32>,
    ) -> Self {
        let content = term.renderable_content();
        let offset = content.display_offset;
        let mut f = Frame {
            cells: Vec::with_capacity(2048),
            backgrounds: Vec::new(),
            lines: Vec::new(),
            cursor: None,
            cursor_cell: (0, 0),
            strips: strips(term, theme, layout, lit),
            scroll: (offset, alacritty_terminal::grid::Dimensions::history_size(term.grid())),
        };

        let cursor = content.cursor;
        let cursor_at = layout.row_of(cursor.point.line).map(|row| Cell::new(row, cursor.point.column));
        let mut found = found.iter().peekable();
        let block = focused && cursor.shape == CursorShape::Block;

        let cells = layout.rows.iter().enumerate().flat_map(|(row, line)| {
            term.grid()[*line][..].iter().enumerate().map(move |(col, cell)| {
                (row as u16, Indexed { point: Cell::new(*line, Column(col)), cell })
            })
        });
        for (row, cell) in cells {
            let flags = cell.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let col = cell.point.column.0 as u16;
            let width = if flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            let bold = flags.contains(Flags::BOLD);

            let mut fg = theme.resolve(cell.fg, content.colors, bold);
            let mut bg = theme.resolve(cell.bg, content.colors, false);
            let mut solid = cell.bg != Color::Named(NamedColor::Background);
            if flags.contains(Flags::DIM) {
                fg = mix(fg, bg, 0.35);
            }
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
                solid = true;
            }
            while found.next_if(|(m, _)| *m.end() < cell.point).is_some() {}
            if let Some((m, here)) = found.peek()
                && m.contains(&cell.point)
            {
                if *here {
                    (bg, fg) = (theme.ansi[3], theme.bg);
                } else {
                    bg = mix(theme.bg, theme.ansi[3], 0.35);
                }
                solid = true;
            }
            if content.selection.is_some_and(|s| s.contains_cell(&cell, cursor.point, cursor.shape)) {
                bg = theme.selection;
                solid = true;
            }
            if block && cell.point == cursor.point {
                fg = theme.bg;
            }
            if solid {
                push_span(&mut f.backgrounds, row, col, width, bg);
            }
            if flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT) {
                let under = cell.underline_color().map_or(fg, |c| theme.resolve(c, content.colors, false));
                let span = |color| Span { row, from: col, to: col + width, color };
                if flags.contains(Flags::UNDERCURL) {
                    f.lines.push((span(under), LineKind::Curl));
                } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
                    f.lines.push((span(under), LineKind::Double));
                } else if flags.intersects(Flags::ALL_UNDERLINES) {
                    f.lines.push((span(under), LineKind::Under));
                }
                if flags.contains(Flags::STRIKEOUT) {
                    f.lines.push((span(fg), LineKind::Strike));
                }
            }
            if cell.c > ' ' && !flags.contains(Flags::HIDDEN) {
                f.cells.push(DrawCell {
                    col,
                    row,
                    ch: cell.c,
                    extra: cell.zerowidth().filter(|z| !z.is_empty()).map(Into::into),
                    style: bold as u8 | (flags.contains(Flags::ITALIC) as u8) << 1,
                    fg,
                });
            }
        }

        if let Some(at) = cursor_at {
            f.cursor_cell = (at.line, at.column.0);
            if cursor.shape != CursorShape::Hidden {
                let wide = term.grid()[cursor.point].flags.contains(Flags::WIDE_CHAR);
                let shape = if focused { cursor.shape } else { CursorShape::HollowBlock };
                f.cursor = Some((shape, at.line as u16, at.column.0 as u16, 1 + wide as u16));
            }
        }
        f
    }

    pub fn paint(
        &self,
        area: Bounds<Pixels>,
        origin: Point<Pixels>,
        glyphs: &mut Glyphs,
        theme: &Theme,
        window: &mut Window,
    ) {
        let cell = glyphs.cell;
        let at = |row: u16, col: u16| origin + point(cell.width * col as f32, cell.height * row as f32);
        let rect = |row: u16, col: u16, w: Pixels, y: Pixels, h: Pixels| {
            Bounds::new(at(row, col) + point(px(0.), y), size(w, h))
        };
        let thin = px(1.).max(px((f32::from(glyphs.font_size) / 14.).round()));

        for s in &self.strips {
            let top = origin.y + cell.height * s.first as f32;
            let tall = cell.height * (s.last + 1 - s.first) as f32;
            let bar = |x: Pixels, y: Pixels, w: Pixels, h: Pixels| Bounds::new(point(x, y), size(w, h));
            if let Some(c) = s.tint {
                window.paint_quad(fill(bar(area.left(), top, area.size.width, tall), hsla(c)));
            }
            window.paint_quad(fill(bar(area.left(), top + px(1.), px(3.), tall - px(1.)), hsla(s.color)));
            if let Some(c) = s.rule {
                window.paint_quad(fill(bar(area.left(), top, area.size.width, px(1.)), hsla(c)));
            }
        }
        for s in &self.backgrounds {
            let w = cell.width * (s.to - s.from) as f32;
            window.paint_quad(fill(rect(s.row, s.from, w, px(0.), cell.height), hsla(s.color)));
        }
        if let Some((shape, row, col, wide)) = self.cursor {
            let w = cell.width * wide as f32;
            let color = hsla(theme.cursor);
            let mut quad = |x: Pixels, y: Pixels, w: Pixels, h: Pixels| {
                window.paint_quad(fill(Bounds::new(at(row, col) + point(x, y), size(w, h)), color));
            };
            match shape {
                CursorShape::Block => quad(px(0.), px(0.), w, cell.height),
                CursorShape::Beam => quad(px(0.), px(0.), thin * 2., cell.height),
                CursorShape::Underline => quad(px(0.), cell.height - thin * 2., w, thin * 2.),
                CursorShape::HollowBlock => {
                    quad(px(0.), px(0.), w, thin);
                    quad(px(0.), cell.height - thin, w, thin);
                    quad(px(0.), px(0.), thin, cell.height);
                    quad(w - thin, px(0.), thin, cell.height);
                }
                CursorShape::Hidden => {}
            }
        }
        for c in &self.cells {
            match block_rects(c.ch) {
                // Dolu bloklar elle çizilir, yoksa aralarında ince boşluk kalıyor.
                Some((rects, alpha)) => {
                    let o = at(c.row, c.col);
                    let color = hsla(c.fg).opacity(alpha);
                    let sf = window.scale_factor();
                    let snap = |v: Pixels| px((f32::from(v) * sf).round() / sf);
                    for (x0, y0, x1, y1) in rects {
                        let a = o + point(snap(cell.width * x0), snap(cell.height * y0));
                        let b = o + point(snap(cell.width * x1), snap(cell.height * y1));
                        window.paint_quad(fill(Bounds::from_corners(a, b), color));
                    }
                }
                None => glyphs.paint(c, at(c.row, c.col), window),
            }
        }
        for (s, kind) in &self.lines {
            let w = cell.width * (s.to - s.from) as f32;
            let y = glyphs.baseline + thin;
            let color = hsla(s.color);
            match kind {
                LineKind::Under => window.paint_quad(fill(rect(s.row, s.from, w, y, thin), color)),
                LineKind::Double => {
                    window.paint_quad(fill(rect(s.row, s.from, w, y, thin), color));
                    window.paint_quad(fill(rect(s.row, s.from, w, y + thin * 2., thin), color));
                }
                LineKind::Strike => {
                    let y = glyphs.baseline - glyphs.font_size * 0.3;
                    window.paint_quad(fill(rect(s.row, s.from, w, y, thin), color));
                }
                LineKind::Curl => window.paint_underline(
                    at(s.row, s.from) + point(px(0.), y),
                    w,
                    &gpui::UnderlineStyle { thickness: thin, color: Some(color), wavy: true },
                ),
            }
        }
    }
}

type Rect = (f32, f32, f32, f32);

/// U+2580–U+259F blok karakterleri, hücrenin oranı olarak dikdörtgenler ve opaklık.
fn block_rects(c: char) -> Option<(Vec<Rect>, f32)> {
    let u = c as u32;
    if !(0x2580..=0x259F).contains(&u) {
        return None;
    }
    let one = |r: Rect| Some((vec![r], 1.0));
    match u {
        0x2580 => one((0., 0., 1., 0.5)),
        0x2581..=0x2588 => one((0., 1. - (u - 0x2580) as f32 / 8., 1., 1.)),
        0x2589..=0x258F => one((0., 0., (0x2590 - u) as f32 / 8., 1.)),
        0x2590 => one((0.5, 0., 1., 1.)),
        0x2591..=0x2593 => Some((vec![(0., 0., 1., 1.)], (u - 0x2590) as f32 * 0.25)),
        0x2594 => one((0., 0., 1., 0.125)),
        0x2595 => one((0.875, 0., 1., 1.)),
        _ => {
            // Çeyrekler: 1 sol üst, 2 sağ üst, 4 sol alt, 8 sağ alt.
            let mask = [4u8, 8, 1, 13, 9, 7, 11, 2, 6, 14][(u - 0x2596) as usize];
            let quarters = [(0., 0., 0.5, 0.5), (0.5, 0., 1., 0.5), (0., 0.5, 0.5, 1.), (0.5, 0.5, 1., 1.)];
            Some((
                quarters.into_iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1).map(|(_, r)| r).collect(),
                1.0,
            ))
        }
    }
}

pub fn wants_mouse(mode: TermMode) -> bool {
    mode.intersects(TermMode::MOUSE_MODE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blok_karakterler() {
        assert_eq!(block_rects('█').unwrap().0, vec![(0., 0., 1., 1.)]);
        assert_eq!(block_rects('▄').unwrap().0, vec![(0., 0.5, 1., 1.)]);
        assert_eq!(block_rects('▌').unwrap().0, vec![(0., 0., 0.5, 1.)]);
        assert_eq!(block_rects('▚').unwrap().0.len(), 2);
        assert_eq!(block_rects('░').unwrap().1, 0.25);
        assert!(block_rects('a').is_none());
    }
}
