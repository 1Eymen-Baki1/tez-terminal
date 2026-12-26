<p align="center"><img src="docs/logo.svg" width="120" alt="Tez logo"></p>

<h1 align="center">Tez</h1>

<p align="center">A fast terminal for Windows. Your own PowerShell, in a much better window.</p>

<p align="center">English · <a href="README.tr.md">Türkçe</a></p>

<p align="center">
  <a href="https://github.com/1Eymen-Baki1/tez-terminal/actions/workflows/build.yml"><img src="https://github.com/1Eymen-Baki1/tez-terminal/actions/workflows/build.yml/badge.svg" alt="Build"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-35BDB7" alt="Windows 10, 11">
  <img src="https://img.shields.io/badge/License-MIT-F0654A" alt="License: MIT">
</p>

![Tez with command blocks and split panes](docs/en/screenshot.png)

Tez runs the real PowerShell, CMD or WSL on your computer. Your commands, profile and modules stay the same; Tez takes over the window, the drawing and the interface. It is written in Rust with [GPUI](https://github.com/zed-industries/gpui) and draws on the graphics card. The name means "quick" in Turkish.

> Early version. It is fit for daily use, but expect rough edges. Please [report](../../issues) what you find.

## Features

- **Command blocks.** Each command and its output form a block: copy the output, fold it, or run the command again. A failed block turns red, and slow ones show how long they took. Built for PowerShell. CMD support is experimental and has no failure or timing marks.
- **Split panes.** A new pane opens in the same folder.
- **Scrollback search.** Finds text inside folded output too.
- **Safe paste.** Tez shows multi-line text and asks before it can run. It also asks before closing something that is still running.
- **Four themes** and one plain-text settings file.
- **English and Turkish interface.** Follows Windows, and you can switch in the menu.

![Folding output, splitting a pane and searching in Tez](docs/demo.gif)

![Themes: İznik, Night, Classic PowerShell, Day](docs/en/themes.png)

<sub>Images were taken with the Linux build used for testing.</sub>

## Speed

Measured on one Windows computer against the classic PowerShell window. Each test ran 6 times; the first run was dropped and the median is shown.

| Test | PowerShell | Tez |
|---|---|---|
| 20,000 lines of plain text | 426 ms | **168 ms** |
| 20,000 lines of colored text | 1374 ms | **266 ms** |
| 5,000 lines written one by one | 161 ms | **114 ms** |

This is how fast output gets on the screen. The time a command spends on its own work is the same in both. To measure your own computer, paste [`tools/compare.ps1`](tools/compare.ps1) into both windows.

## Install

1. Download `Tez-windows-x64.zip` from the [latest release](../../releases/latest) and extract it to a folder.
2. Open `tez.exe`. Keep `conpty.dll` and `OpenConsole.exe` next to it; they are Microsoft's faster console layer.

Requires 64-bit Windows 10 version 1809 or later. Tez is not signed yet, so Windows may warn you the first time. You can also build it yourself, as described below.

## Shortcuts

The same list is inside Tez: `Ctrl+Shift+K`.

**Tabs**

| Keys | Action |
|---|---|
| Ctrl+Shift+T | Open a new tab |
| Ctrl+Shift+W | Close the pane; closes the tab if it is the last one |
| Ctrl+Tab | Go to the next tab |
| Ctrl+Shift+Tab | Go to the previous tab |
| Ctrl+Alt+1 … 9 | Go to the tab with that number |

**Panes**

| Keys | Action |
|---|---|
| Ctrl+Shift+D | Open a pane to the right |
| Ctrl+Shift+E | Open a pane below |
| Alt+Arrows | Move to the pane in that direction |
| Alt+Shift+Arrows | Move the divider to resize the pane |

**Command blocks**

| Keys | Action |
|---|---|
| Ctrl+Shift+Up / Ctrl+Shift+Down | Go to the previous / next command and select it |
| Ctrl+Shift+O | Copy the output of the selected (or last) command |
| Ctrl+Shift+R | Run the selected (or last) command again |
| Ctrl+Shift+G | Fold or unfold the output of the selected (or last) command |
| Hover | Show the block's buttons and duration |

**Copy, paste, type**

| Keys | Action |
|---|---|
| Ctrl+C | Copy the selection; with no selection, stop the running command |
| Ctrl+V | Paste |
| Shift+Enter | New line without running the command (PowerShell) |
| Right-click | Copy if something is selected, otherwise paste |
| Double-click / Triple-click | Select the word / line |
| Alt+Drag | Select a rectangular block |
| Shift+Drag | Select text even in programs that use the mouse |

**Search and scrollback**

| Keys | Action |
|---|---|
| Ctrl+Shift+F | Search earlier output |
| Enter | In search, go to the previous (older) result |
| Shift+Enter | In search, go to the newer result |
| Esc | Close the search box |
| Shift+PageUp / Shift+PageDown | Scroll one screen up / down |
| Ctrl+Shift+Home / Ctrl+Shift+End | Go to the start / end of the scrollback |

**Appearance and settings**

| Keys | Action |
|---|---|
| Ctrl++ / Ctrl+- | Make the text larger / smaller |
| Ctrl+0 | Reset the text to the size in settings |
| Ctrl+, | Open the settings file |
| Ctrl+Shift+K | Open or close this list |
| Ctrl+Shift+L | Show startup and key speed in the title bar |

## Settings

`Ctrl+,` opens `%APPDATA%\Tez\settings.toml`, where every setting is explained. Changes apply when you return to Tez.

For command blocks, Tez loads the small script in [`assets/powershell.ps1`](assets/powershell.ps1) when it starts PowerShell. It does not touch your profile file. Set `command_blocks = false` to turn it off.

Tez collects no data and does not connect to the internet. If it crashes, it writes the reason to `%APPDATA%\Tez\error.txt`.

## Build from source

Install [Rust](https://rustup.rs); it will also ask for the Visual Studio C++ tools and the Windows SDK. Then:

```powershell
rustup update stable
cargo build --release
```

The result is in `target\release`.

| File | What it does |
|---|---|
| `src/session.rs` | Shell session (ConPTY) |
| `src/grid.rs` | Draws the character grid, caches glyphs |
| `src/term_view.rs` | Keyboard, mouse, selection, block buttons |
| `src/workspace.rs` | Tabs, panes, menu |
| `src/blocks.rs`, `vendor/alacritty_terminal/src/shell.rs` | Command blocks |
| `src/lang.rs` | Interface language |
| `src/theme.rs` | Themes; add an entry to the list to make a new one |

Code comments are in Turkish for now.

## Not there yet

Command blocks in WSL and Git Bash, clickable links, restoring tabs after closing, and font ligatures (such as `=>`).

## License

[MIT](LICENSE). Licenses of the libraries used are in [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt). The terminal core is a modified copy of `alacritty_terminal` from [Alacritty](https://github.com/alacritty/alacritty) (Apache-2.0).
