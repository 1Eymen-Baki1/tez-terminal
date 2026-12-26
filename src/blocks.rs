//! Komut bloklarının ekrana yerleşimi: hangi satırlar görünür, hangisi hangi komuta ait.
//! Blokların kendisi terminal çekirdeğinde tutulur (vendor/alacritty_terminal/src/shell.rs).

use crate::lang::english;
use crate::session::Proxy;
use crate::tf;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::shell::{Block, BlockState};
use alacritty_terminal::term::cell::LineLength;
use alacritty_terminal::term::{Term, TermMode};
use std::collections::HashMap;
use std::time::Duration;

type Tm = Term<Proxy>;

/// Bir bloğun ekranda görünen parçası.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub id: u32,
    pub first: usize,
    pub last: usize,
    /// Komut satırı da görünüyor mu, yoksa yukarıda mı kaldı?
    pub header: bool,
    pub hidden: usize,
    /// İlk satırın sağındaki boş sütunlar.
    pub free: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Ekrandaki her sıranın terminaldeki satırı.
    pub rows: Vec<Line>,
    pub segs: Vec<Seg>,
}

impl Layout {
    pub fn row_of(&self, line: Line) -> Option<usize> {
        self.rows.binary_search(&line).ok()
    }

    pub fn seg_at(&self, row: usize) -> Option<&Seg> {
        self.segs.iter().find(|s| (s.first..=s.last).contains(&row))
    }
}

/// Bir komut çalıştırılmış blok mu? Boş istemler süslenmez.
pub fn is_command(b: &Block) -> bool {
    b.state != BlockState::Prompt
}

struct Folded {
    visible: Vec<i32>,
    hidden: HashMap<u32, usize>,
}

/// Katlanmış blok varsa görünen bütün satırlar, yoksa `None`.
fn folded(term: &Tm) -> Option<Folded> {
    if term.mode().contains(TermMode::ALT_SCREEN) || !term.blocks().iter().any(|b| b.folded) {
        return None;
    }
    let mut out = Folded { visible: Vec::with_capacity(term.total_lines()), hidden: HashMap::new() };
    let mut current = 0;
    // Katlı blokta gösterilecek kalan komut satırı; katlı değilse sınırsız.
    let mut left: Option<usize> = None;
    for l in term.topmost_line().0..=term.bottommost_line().0 {
        let line = Line(l);
        if let Some(id) = term.mark(line) {
            current = id;
            left = term.block(id).filter(|b| b.folded).map(|b| b.input_lines);
        }
        match left.as_mut() {
            Some(0) => *out.hidden.entry(current).or_default() += 1,
            Some(n) => {
                out.visible.push(l);
                *n -= !term.is_wrapped(line) as usize;
            }
            None => out.visible.push(l),
        }
    }
    Some(out)
}

/// Görünen satırlar içinde ekranın en altına gelenin sırası.
fn bottom_index(term: &Tm, visible: &[i32]) -> usize {
    let rows = term.screen_lines();
    let raw = rows as i32 - 1 - term.grid().display_offset() as i32;
    let last = visible.len() - 1;
    visible.partition_point(|l| *l <= raw).saturating_sub(1).clamp((rows - 1).min(last), last)
}

fn set_offset(term: &mut Tm, offset: i32) {
    let old = term.grid().display_offset() as i32;
    if offset != old {
        term.scroll_display(Scroll::Delta(offset - old));
    }
}

/// Görünen satırlara göre kaydırır; artı yukarı, geçmişe doğru.
pub fn scroll(term: &mut Tm, delta: i32) {
    let Some(f) = folded(term) else {
        term.scroll_display(Scroll::Delta(delta));
        return;
    };
    let rows = term.screen_lines();
    let last = f.visible.len() - 1;
    let to = (bottom_index(term, &f.visible) as i32 - delta).clamp((rows - 1).min(last) as i32, last as i32);
    set_offset(term, rows as i32 - 1 - f.visible[to as usize]);
}

/// Satırı ekranın verilen sırasına getirir (geçmişin uçlarında olabildiğince).
pub fn show(term: &mut Tm, line: Line, row: usize) {
    let rows = term.screen_lines();
    let below = rows as i32 - 1 - row as i32;
    let Some(f) = folded(term) else {
        let offset = row as i32 - line.0;
        set_offset(term, offset.clamp(0, term.history_size() as i32));
        return;
    };
    let last = f.visible.len() - 1;
    let at = f.visible.partition_point(|l| *l < line.0) as i32;
    let to = (at + below).clamp((rows - 1).min(last) as i32, last as i32);
    set_offset(term, rows as i32 - 1 - f.visible[to as usize]);
}

/// Bu satırın ait olduğu blok ve başladığı satır.
pub fn owner(term: &Tm, line: Line) -> Option<(u32, Line)> {
    (term.topmost_line().0..=line.0).rev().find_map(|l| term.mark(Line(l)).map(|id| (id, Line(l))))
}

/// Aranan satırı görünür yapar: gerekirse katlı bloğu açar, ortaya kaydırır.
pub fn reveal(term: &mut Tm, line: Line) {
    let row = layout(term).row_of(line);
    if row.is_none()
        && let Some((id, _)) = owner(term, line)
        && let Some(b) = term.block_mut(id)
    {
        b.folded = false;
    }
    // Üst iki satır arama kutusunun altında kalır.
    if layout(term).row_of(line).is_none_or(|r| r < 2) {
        show(term, line, term.screen_lines() / 2);
    }
}

pub fn layout(term: &Tm) -> Layout {
    let n = term.screen_lines();
    let fold = folded(term);
    let rows: Vec<Line> = match &fold {
        Some(f) => {
            let end = bottom_index(term, &f.visible) + 1;
            f.visible[end.saturating_sub(n)..end].iter().map(|l| Line(*l)).collect()
        }
        None => {
            let top = -(term.grid().display_offset() as i32);
            (top..top + n as i32).map(Line).collect()
        }
    };
    let mut segs: Vec<Seg> = Vec::new();
    if !term.mode().contains(TermMode::ALT_SCREEN) && !term.blocks().is_empty() {
        for (row, line) in rows.iter().enumerate() {
            let marked = term.mark(*line);
            let above = if row == 0 && marked.is_none() { owner(term, *line).map(|(id, _)| id) } else { None };
            if let Some(id) = marked.or(above) {
                let used = term.grid()[*line].line_length().0;
                segs.push(Seg {
                    id,
                    first: row,
                    last: row,
                    header: marked.is_some(),
                    hidden: fold.as_ref().and_then(|f| f.hidden.get(&id)).copied().unwrap_or(0),
                    free: term.columns().saturating_sub(used),
                });
            } else if let Some(s) = segs.last_mut() {
                s.last = row;
            }
        }
        // Son blokta istemin altındaki boş satırlar bloktan sayılmaz.
        let cursor = term.grid().cursor.point.line;
        if let Some(s) = segs.last_mut() {
            while s.last > s.first && rows[s.last] > cursor {
                s.last -= 1;
            }
        }
        segs.retain(|s| term.block(s.id).is_some());
    }
    Layout { rows, segs }
}

/// Komutun çıktısı, komut satırı olmadan.
pub fn output(term: &Tm, id: u32) -> Option<String> {
    let bottom = term.bottommost_line();
    let start = term.block_start(id, bottom)?;
    let mut line = start;
    let mut left = term.block(id)?.input_lines;
    while left > 0 && line <= bottom {
        left -= !term.is_wrapped(line) as usize;
        line += 1;
    }
    let end = (line.0..=bottom.0)
        .find(|l| term.mark(Line(*l)).is_some())
        .map_or(term.grid().cursor.point.line, |l| Line(l - 1));
    if line > end {
        return Some(String::new());
    }
    let text = term.bounds_to_string(Point::new(line, Column(0)), Point::new(end, term.last_column()));
    Some(text.trim_matches('\n').trim_end().to_string())
}

/// Katlar ya da açar. Bitmiş ve çıktısı olan blokta çalışır.
pub fn toggle_fold(term: &mut Tm, id: u32) {
    let before = layout(term);
    let Some(b) = term.block_mut(id).filter(|b| b.is_done()) else { return };
    b.folded = !b.folded;
    // Yukarıda okurken katlanırsa komut satırı yerinde kalsın.
    if term.grid().display_offset() > 0
        && let Some(line) = term.block_start(id, term.bottommost_line())
    {
        show(term, line, before.row_of(line).unwrap_or(0));
    }
}

/// `from` bloğundan önceki/sonraki komut; `from` yoksa en son komut.
pub fn step(term: &Tm, from: Option<u32>, older: bool) -> Option<u32> {
    let bottom = term.bottommost_line();
    let mut ids = term.blocks().iter().filter(|b| is_command(b)).map(|b| b.id);
    let found = match from {
        Some(f) if older => ids.filter(|id| *id < f).last(),
        Some(f) => ids.find(|id| *id > f),
        None => ids.last(),
    }?;
    term.block_start(found, bottom).map(|_| found)
}

pub fn duration(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..60 if english() => format!("{:.1} s", d.as_secs_f32()),
        0..60 => format!("{:.1} sn", d.as_secs_f32()).replace('.', ","),
        60..3600 => tf!("{} dk {} sn", "{} m {} s", s / 60, s % 60),
        _ => tf!("{} sa {} dk", "{} h {} m", s / 3600, s / 60 % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Size;
    use alacritty_terminal::shell::Scanner;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    const P: &str = "\x1b]133;A\x07> \x1b]133;B\x07";

    fn command(name: &str, lines: usize, code: i32) -> String {
        let out: String = (1..=lines).map(|i| format!("{name}{i}\r\n")).collect();
        format!("{P}{name}\r\n\x1b]133;C;cmdline_url={name}\x07{out}\x1b]133;D;{code}\x07")
    }

    fn term(text: &str) -> Tm {
        let size = Size { cols: 20, rows: 6, cell_w: 8, cell_h: 18 };
        let mut t = Term::new(Config::default(), &size, Proxy::detached());
        Scanner::default().advance(&mut Processor::<StdSyncHandler>::new(), &mut t, text.as_bytes());
        t
    }

    fn screen(t: &Tm) -> Vec<String> {
        layout(t)
            .rows
            .iter()
            .map(|l| t.bounds_to_string(Point::new(*l, Column(0)), Point::new(*l, t.last_column())).trim().to_string())
            .collect()
    }

    #[test]
    fn cikti_ve_yerlesim() {
        let t = term(&(command("a", 2, 0) + &command("b", 1, 1) + P));
        assert_eq!(output(&t, 1).unwrap(), "a1\na2");
        assert_eq!(output(&t, 2).unwrap(), "b1");
        let l = layout(&t);
        let ids: Vec<_> = l.segs.iter().map(|s| (s.id, s.first, s.last, s.header)).collect();
        assert_eq!(ids, [(1, 0, 2, true), (2, 3, 4, true), (3, 5, 5, true)]);
    }

    #[test]
    fn katlama_satirlari_gizler_ve_kaydirma_atlar() {
        let mut t = term(&(command("a", 3, 0) + &command("b", 50, 0) + &command("c", 2, 0) + P));
        assert_eq!(screen(&t), ["b49", "b50", "> c", "c1", "c2", ">"]);
        toggle_fold(&mut t, 2);
        assert_eq!(screen(&t), ["a3", "> b", "> c", "c1", "c2", ">"]);
        assert_eq!(layout(&t).segs[1].hidden, 50);
        scroll(&mut t, 2);
        assert_eq!(screen(&t), ["a1", "a2", "a3", "> b", "> c", "c1"]);
        scroll(&mut t, 100);
        assert_eq!(screen(&t), ["> a", "a1", "a2", "a3", "> b", "> c"]);
        // Yukarıda okurken açılınca komut satırı yerinde kalır.
        toggle_fold(&mut t, 2);
        assert_eq!(screen(&t), ["> a", "a1", "a2", "a3", "> b", "b1"]);
        scroll(&mut t, -1000);
        assert_eq!(t.grid().display_offset(), 0);
    }

    #[test]
    fn hepsi_katlaninca_ekran_ustten_dolar() {
        let mut t = term(&(command("a", 30, 0) + P));
        toggle_fold(&mut t, 1);
        assert_eq!(screen(&t), ["> a", ">"]);
        scroll(&mut t, 5);
        scroll(&mut t, -5);
        assert_eq!(screen(&t), ["> a", ">"]);
    }

    #[test]
    fn aranan_satir_katliysa_acilir() {
        let mut t = term(&(command("a", 30, 0) + &command("b", 3, 0) + P));
        toggle_fold(&mut t, 1);
        let line = Line(t.topmost_line().0 + 10);
        reveal(&mut t, line);
        assert!(!t.block(1).unwrap().folded);
        assert_eq!(layout(&t).row_of(line), Some(3));
    }

    #[test]
    fn calisan_ve_bos_istem() {
        let mut t = term(&(command("a", 1, 0) + P + "sleep\r\n\x1b]133;C;cmdline_url=sleep\x07x\r\n"));
        toggle_fold(&mut t, 2);
        assert!(!t.block(2).unwrap().folded, "çalışan komut katlanmaz");
        assert_eq!(output(&t, 2).unwrap(), "x");
        assert_eq!((step(&t, None, true), step(&t, Some(2), true), step(&t, Some(1), true)), (Some(2), Some(1), None));
        assert_eq!(duration(Duration::from_millis(3240)), "3.2 s");
        assert_eq!(duration(Duration::from_secs(125)), "2 m 5 s");
    }
}
