//! Tez: command blocks from shell integration (OSC 133 and OSC 9;9).
//!
//! The shell announces where a prompt (A), its input (B), the output (C) and the end of a command
//! (D) are. The line a prompt starts on gets a mark in its first cell, so the mark moves with the
//! text through scrolling and reflow and disappears when the text is cleared. Everything else
//! about the block is kept next to the grid, looked up by the id in the mark.

use std::time::{Duration, Instant};

use crate::event::EventListener;
use crate::grid::Dimensions;
use crate::index::{Column, Line, Point};
use crate::term::cell::Flags;
use crate::term::{Term, TermMode};
use crate::vte::ansi::{Processor, Timeout};

/// Oldest blocks are forgotten beyond this; their text stays.
const MAX_BLOCKS: usize = 5_000;

/// Longer OSC payloads are dropped.
const MAX_OSC: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockState {
    /// Waiting for a command.
    Prompt,
    Running,
    /// Finished; `None` when the shell doesn't tell whether it succeeded.
    Done(Option<bool>),
}

#[derive(Clone, Debug)]
pub struct Block {
    pub id: u32,
    pub command: String,
    pub state: BlockState,
    /// Prompt and command length, in lines before wrapping.
    pub input_lines: usize,
    pub took: Option<Duration>,
    pub folded: bool,
    started: Option<Instant>,
    /// Where the command text starts: unwrapped lines below the mark, and column.
    input: (usize, usize),
}

impl Block {
    pub fn is_done(&self) -> bool {
        matches!(self.state, BlockState::Done(_))
    }
}

#[derive(Default)]
pub struct Blocks {
    list: Vec<Block>,
    next: u32,
    pub cwd: Option<String>,
}

fn percent_decode(text: &[u8]) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%'
            && let (Some(h), Some(l)) = (
                text.get(i + 1).copied().and_then(hex),
                text.get(i + 2).copied().and_then(hex),
            )
        {
            out.push(h << 4 | l);
            i += 3;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl<T: EventListener> Term<T> {
    pub fn blocks(&self) -> &[Block] {
        &self.blocks.list
    }

    pub fn cwd(&self) -> Option<&str> {
        self.blocks.cwd.as_deref()
    }

    pub fn block(&self, id: u32) -> Option<&Block> {
        let i = self.blocks.list.binary_search_by_key(&id, |b| b.id).ok()?;
        self.blocks.list.get(i)
    }

    pub fn block_mut(&mut self, id: u32) -> Option<&mut Block> {
        let i = self.blocks.list.binary_search_by_key(&id, |b| b.id).ok()?;
        self.blocks.list.get_mut(i)
    }

    /// Id of the block starting on this line.
    #[inline]
    pub fn mark(&self, line: Line) -> Option<u32> {
        self.grid()[line][Column(0)].mark()
    }

    /// Whether the line continues on the next one.
    #[inline]
    pub fn is_wrapped(&self, line: Line) -> bool {
        self.grid()[line][self.last_column()].flags.contains(Flags::WRAPLINE)
    }

    /// First line of a block, looking up from `from`.
    pub fn block_start(&self, id: u32, from: Line) -> Option<Line> {
        (self.topmost_line().0..=from.0).rev().map(Line).find(|l| self.mark(*l) == Some(id))
    }

    fn unwrapped_lines(&self, from: Line, to: Line) -> usize {
        (from.0..to.0).filter(|l| !self.is_wrapped(Line(*l))).count()
    }

    /// Handle the content of an OSC sequence, without its introducer and terminator.
    fn shell_osc(&mut self, osc: &[u8]) {
        if let Some(path) = osc.strip_prefix(b"9;9;") {
            let path = String::from_utf8_lossy(path);
            self.blocks.cwd = Some(path.trim_matches('"').to_owned());
            return;
        }
        if self.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let Some(osc) = osc.strip_prefix(b"133;") else { return };
        let (kind, args) = match osc {
            [kind] => (*kind, &[][..]),
            [kind, b';', args @ ..] => (*kind, args),
            _ => return,
        };
        let cursor = self.grid().cursor.point;
        let start = self.blocks.list.last().and_then(|b| self.block_start(b.id, cursor.line));
        let above = start.map_or(0, |s| self.unwrapped_lines(s, cursor.line));
        match kind {
            b'A' => {
                match self.blocks.list.last_mut() {
                    // Enter on an empty line, or the prompt was drawn again.
                    Some(b) if b.state == BlockState::Prompt => {
                        self.blocks.list.pop();
                    },
                    Some(b) if b.state == BlockState::Running => {
                        b.state = BlockState::Done(None);
                        b.took = b.started.map(|s| s.elapsed());
                    },
                    _ => (),
                }
                if self.blocks.list.len() == MAX_BLOCKS {
                    self.blocks.list.remove(0);
                }
                self.blocks.next += 1;
                let id = self.blocks.next;
                self.grid_mut()[cursor.line][Column(0)].set_mark(id);
                self.blocks.list.push(Block {
                    id,
                    command: String::new(),
                    state: BlockState::Prompt,
                    input_lines: 1,
                    took: None,
                    folded: false,
                    started: None,
                    input: (0, 0),
                });
            },
            b'B' => {
                if let Some(b) = self.blocks.list.last_mut() {
                    b.input = (above, cursor.column.0);
                }
            },
            b'C' => {
                if let Some(b) = self.blocks.list.last_mut()
                    && b.state == BlockState::Prompt
                {
                    if let Some(text) = args.strip_prefix(b"cmdline_url=") {
                        b.command = percent_decode(text);
                    }
                    b.state = BlockState::Running;
                    b.started = Some(Instant::now());
                    b.input_lines = above.max(1);
                }
            },
            b'D' => {
                let ok = std::str::from_utf8(args).ok().and_then(|a| a.parse::<i64>().ok()).map(|c| c == 0);
                // Shells without a hook before running (cmd.exe): read the command off the screen.
                let typed = self.blocks.list.last().filter(|b| b.state == BlockState::Prompt).and_then(|b| {
                    let mut line = start?;
                    let mut skip = b.input.0;
                    while skip > 0 && line < cursor.line {
                        skip -= !self.is_wrapped(line) as usize;
                        line += 1;
                    }
                    let mut end = line;
                    while end < cursor.line && self.is_wrapped(end) {
                        end += 1;
                    }
                    let from = Point::new(line, Column(b.input.1.min(self.last_column().0)));
                    let text = self.bounds_to_string(from, Point::new(end, self.last_column()));
                    Some(text.trim().to_owned()).filter(|t| !t.is_empty() && line < cursor.line)
                });
                if let Some(b) = self.blocks.list.last_mut() {
                    if b.state == BlockState::Running {
                        b.state = BlockState::Done(ok);
                        b.took = b.started.map(|s| s.elapsed());
                    } else if let Some(command) = typed {
                        b.command = command;
                        b.input_lines = b.input.0 + 1;
                        b.state = BlockState::Done(ok);
                    }
                }
            },
            _ => (),
        }
    }
}

#[derive(Default)]
enum Scan {
    #[default]
    Ground,
    Escape,
    Osc,
    OscEscape,
}

/// Watches the output for shell integration sequences next to the actual parser.
#[derive(Default)]
pub struct Scanner {
    state: Scan,
    osc: Vec<u8>,
}

impl Scanner {
    /// Parse `bytes` into the terminal, stopping at each sequence to record where it happened.
    pub fn advance<T: EventListener, H: Timeout>(
        &mut self,
        parser: &mut Processor<H>,
        term: &mut Term<T>,
        bytes: &[u8],
    ) {
        let mut parsed = 0;
        let mut i = 0;
        while i < bytes.len() {
            match self.state {
                Scan::Ground => match memchr::memchr(0x1b, &bytes[i..]) {
                    Some(at) => {
                        i += at;
                        self.state = Scan::Escape;
                    },
                    None => break,
                },
                Scan::Escape => {
                    self.state = match bytes[i] {
                        b']' => {
                            self.osc.clear();
                            Scan::Osc
                        },
                        0x1b => Scan::Escape,
                        _ => Scan::Ground,
                    }
                },
                Scan::Osc => match memchr::memchr3(0x1b, 0x07, 0x18, &bytes[i..]) {
                    Some(at) => {
                        self.collect(&bytes[i..i + at]);
                        i += at;
                        match bytes[i] {
                            0x1b => self.state = Scan::OscEscape,
                            0x07 => {
                                parser.advance(term, &bytes[parsed..=i]);
                                parsed = i + 1;
                                self.finish(term);
                            },
                            _ => self.state = Scan::Ground,
                        }
                    },
                    None => {
                        self.collect(&bytes[i..]);
                        break;
                    },
                },
                Scan::OscEscape => {
                    if bytes[i] == b'\\' {
                        parser.advance(term, &bytes[parsed..=i]);
                        parsed = i + 1;
                        self.finish(term);
                    } else {
                        // The escape started something else; look at this byte again.
                        self.state = Scan::Escape;
                        continue;
                    }
                },
            }
            i += 1;
        }
        if parsed < bytes.len() {
            parser.advance(term, &bytes[parsed..]);
        }
    }

    fn collect(&mut self, part: &[u8]) {
        if self.osc.len() + part.len() <= MAX_OSC {
            self.osc.extend_from_slice(part);
        } else {
            self.osc.clear();
            self.osc.push(0);
        }
    }

    fn finish<T: EventListener>(&mut self, term: &mut Term<T>) {
        self.state = Scan::Ground;
        if self.osc.starts_with(b"133;") || self.osc.starts_with(b"9;9;") {
            term.shell_osc(&self.osc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::VoidListener;
    use crate::term::Config;
    use crate::term::test::TermSize;
    use crate::vte::ansi::StdSyncHandler;

    struct Rig(Term<VoidListener>, Processor<StdSyncHandler>, Scanner);

    impl Rig {
        fn new(cols: usize, rows: usize) -> Self {
            let term = Term::new(Config::default(), &TermSize::new(cols, rows), VoidListener);
            Self(term, Processor::new(), Scanner::default())
        }

        fn feed(&mut self, text: &str) {
            self.2.advance(&mut self.1, &mut self.0, text.as_bytes());
        }
    }

    const PROMPT: &str = "\x1b]133;A\x1b\\\x1b]9;9;C:\\proje\x1b\\PS> \x1b]133;B\x1b\\";

    #[test]
    fn powershell_flow() {
        let mut r = Rig::new(20, 5);
        r.feed(PROMPT);
        r.feed("dir\r\n\x1b]133;C;cmdline_url=dir%20%C3%A7\x1b\\bir\r\niki\r\n\x1b]133;D;1\x1b\\");
        r.feed(PROMPT);
        let b = &r.0.blocks()[0];
        assert_eq!((b.command.as_str(), b.state, b.input_lines), ("dir ç", BlockState::Done(Some(false)), 1));
        assert!(b.took.is_some());
        assert_eq!(r.0.blocks()[1].state, BlockState::Prompt);
        assert_eq!(r.0.cwd(), Some("C:\\proje"));
        assert_eq!((r.0.mark(Line(0)), r.0.mark(Line(3))), (Some(1), Some(2)));
        // Scrolling into history and rewriting the prompt keep the mark; clearing drops it.
        r.feed("\r\n\r\n\r\n\r\n");
        assert_eq!(r.0.block_start(1, Line(4)), Some(Line(-3)));
        r.feed("\x1b[1;1Hyeni");
        assert_eq!(r.0.mark(Line(0)), Some(2));
        r.feed("\x1b[1;1H\x1b[2K");
        assert_eq!(r.0.mark(Line(0)), None);
    }

    #[test]
    fn sequences_split_anywhere() {
        let text = format!("{PROMPT}a\r\n\x1b]133;C;cmdline_url=a\x07x\r\n\x1b]133;D;0\x1b\\{PROMPT}");
        let mut r = Rig::new(20, 6);
        for b in text.as_bytes() {
            r.2.advance(&mut r.1, &mut r.0, &[*b]);
        }
        assert_eq!(r.0.blocks().len(), 2);
        assert_eq!(r.0.blocks()[0].state, BlockState::Done(Some(true)));
        assert_eq!(r.0.mark(Line(2)), Some(2));
    }

    #[test]
    fn cmd_flow_reads_command_from_screen() {
        let p = "\x1b]133;D\x1b\\\x1b]133;A\x1b\\C:\\>\x1b]133;B\x1b\\";
        let mut r = Rig::new(20, 8);
        r.feed(p);
        r.feed("\r\n");
        r.feed(p);
        r.feed("dir /b\r\nx\r\n\r\n");
        r.feed(p);
        assert_eq!(r.0.blocks().len(), 2);
        let b = &r.0.blocks()[0];
        assert_eq!((b.command.as_str(), b.state), ("dir /b", BlockState::Done(None)));
    }

    #[test]
    fn wrapped_command_and_reflow() {
        let mut r = Rig::new(10, 8);
        r.feed(PROMPT);
        r.feed("0123456789abc\r\n\x1b]133;C;cmdline_url=x\x1b\\son\r\n\x1b]133;D;0\x1b\\");
        r.feed(PROMPT);
        assert_eq!(r.0.blocks()[0].input_lines, 1);
        r.0.resize(TermSize::new(40, 8));
        let last = r.0.grid().cursor.point.line;
        let first = r.0.block_start(1, last).unwrap();
        assert_eq!(r.0.block_start(2, last).unwrap().0 - first.0, 2);
    }
}
