//! Geçmişte arama. En yeni çıktıdan başlar, yukarı doğru gider.

use crate::blocks;
use crate::lang::t;
use crate::session::Proxy;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Direction, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::search::{Match, RegexIter, RegexSearch};
use std::collections::VecDeque;

/// Tek harf aramak bile belleği doldurmasın.
const LIMIT: usize = 50_000;

#[derive(Default)]
pub struct Search {
    pub query: String,
    /// Klavye arama kutusunda mı, kabukta mı?
    pub typing: bool,
    regex: Option<RegexSearch>,
    matches: VecDeque<Match>,
    /// `matches` içinde sondan kaçıncı; 0 en yenisi.
    current: usize,
    /// Eşleşmeler bulunduğundaki geçmiş uzunluğu. Yeni çıktı satırları yukarı iter.
    history: usize,
}

/// Arama metni düz yazıdır, içindeki . * ( gibi işaretler özel sayılmaz.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if r"\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn shift(m: &Match, lines: usize) -> Match {
    let up = |p: &Point| Point::new(p.line - lines, p.column);
    up(m.start())..=up(m.end())
}

impl Search {
    pub fn open() -> Self {
        Self { typing: true, ..Default::default() }
    }

    pub fn set_query(&mut self, query: String, term: &mut Term<Proxy>) {
        self.regex = (!query.is_empty()).then(|| RegexSearch::new(&escape(&query)).ok()).flatten();
        self.query = query;
        self.collect(term);
        // Ekranda görünen en alttaki eşleşmeden başla.
        let bottom = term.screen_lines() as i32 - 1 - term.grid().display_offset() as i32;
        self.current = self.matches.iter().rev().position(|m| m.start().line.0 <= bottom).unwrap_or(0);
        self.reveal(term);
    }

    fn collect(&mut self, term: &Term<Proxy>) {
        self.matches.clear();
        self.history = term.history_size();
        let Some(regex) = self.regex.as_mut() else { return };
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        for m in RegexIter::new(start, end, Direction::Right, term, regex) {
            if self.matches.len() == LIMIT {
                self.matches.pop_front();
            }
            self.matches.push_back(m);
        }
    }

    /// `older` ise yukarıdaki, değilse aşağıdaki eşleşmeye gider. Uçta başa sarar.
    pub fn step(&mut self, older: bool, term: &mut Term<Proxy>) {
        let before = self.current_match(term);
        self.collect(term);
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        // Arada yeni çıktı geldiyse bulunduğumuz eşleşmeyi yeniden bul.
        if let Some(b) = before
            && let Some(i) = self.matches.iter().rev().position(|m| *m == b)
        {
            self.current = i;
        }
        self.current = if older { self.current + 1 } else { self.current + count - 1 } % count;
        self.reveal(term);
    }

    fn reveal(&self, term: &mut Term<Proxy>) {
        let Some(m) = self.current_match(term) else { return };
        blocks::reveal(term, m.start().line);
    }

    fn current_match(&self, term: &Term<Proxy>) -> Option<Match> {
        let m = self.matches.iter().rev().nth(self.current)?;
        let moved = term.history_size().saturating_sub(self.history);
        Some(shift(m, moved)).filter(|m| m.start().line >= term.topmost_line())
    }

    /// "3/27" ya da "Yok".
    pub fn status(&self) -> String {
        match (self.query.is_empty(), self.matches.len()) {
            (true, _) => String::new(),
            (_, 0) => t("Yok", "None").into(),
            (_, n) => format!("{}/{}{}", self.current + 1, n, if n == LIMIT { "+" } else { "" }),
        }
    }

    /// Ekrandaki satırlarda boyanacak eşleşmeler; `true` olan üzerinde durduğumuz.
    pub fn visible(&mut self, term: &Term<Proxy>) -> Vec<(Match, bool)> {
        let current = self.current_match(term);
        let Some(regex) = self.regex.as_mut() else { return Vec::new() };
        let top = Line(-(term.grid().display_offset() as i32));
        let start = Point::new(top, Column(0));
        let end = Point::new(top + term.screen_lines() - 1, term.last_column());
        RegexIter::new(start, end, Direction::Right, term, regex)
            .map(|m| {
                let here = current.as_ref() == Some(&m);
                (m, here)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Size;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    fn term(text: &str) -> Term<Proxy> {
        let size = Size { cols: 20, rows: 4, cell_w: 8, cell_h: 18 };
        let mut t = Term::new(Config::default(), &size, Proxy::detached());
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut t, text.as_bytes());
        t
    }

    #[test]
    fn en_yeniden_baslar_yukari_gider() {
        let mut t = term("hata 1\r\nx\r\nhata 2\r\nx\r\nx\r\nx\r\nHATA 3\r\nx");
        let mut s = Search::open();
        s.set_query("hata".into(), &mut t);
        assert_eq!(s.status(), "1/3");
        s.step(true, &mut t);
        assert_eq!(s.status(), "2/3");
        assert!(t.grid().display_offset() > 0, "geçmişe kaymalı");
        s.step(false, &mut t);
        s.step(false, &mut t);
        assert_eq!(s.status(), "3/3", "uçta başa sarar");
        assert_eq!(s.visible(&t).iter().filter(|(_, here)| *here).count(), 1);
    }

    #[test]
    fn ozel_isaretler_ve_bulunamayan() {
        let mut t = term("a.b (c) [d]\r\naxb");
        let mut s = Search::open();
        s.set_query("a.b (".into(), &mut t);
        assert_eq!(s.status(), "1/1");
        s.set_query("yokki".into(), &mut t);
        assert_eq!(s.status(), "None");
        s.step(true, &mut t);
    }

    #[test]
    fn yeni_cikti_gelince_ayni_yerde_kalir() {
        let mut t = term("hedef\r\n1\r\n2\r\n3\r\nhedef");
        let mut s = Search::open();
        s.set_query("hedef".into(), &mut t);
        s.step(true, &mut t);
        assert_eq!(s.status(), "2/2");
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new().advance(&mut t, b"\r\n4\r\n5\r\nhedef");
        s.step(false, &mut t);
        assert_eq!(s.status(), "2/3");
    }
}
