# Changes made for Tez

Based on alacritty_terminal 0.26.0 (Apache-2.0). Tests and recordings were left out.

- `src/shell.rs` (new): command blocks from OSC 133 and OSC 9;9.
- `src/term/cell.rs`, `src/term/mod.rs`: a cell can carry the id of the block starting there.
- `src/event_loop.rs`: output goes through the scanner in `shell.rs`.
- `src/tty/windows/`: larger output pipe, fallback when the bundled conpty.dll fails,
  and errors instead of panics.
