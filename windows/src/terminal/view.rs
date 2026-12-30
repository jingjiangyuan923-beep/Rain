//! GPUI terminal grid renderer and keyboard-to-VT input translator.

#![cfg(feature = "ui")]

use crate::core::theme::{colors, font_size, fonts, space};
use crate::terminal::row_runs::{split_row, trim_trailing_blanks};
use crate::terminal::selection::TermSelection;
use crate::terminal::session::{RenderCell, TermCursorShape, TerminalSnapshot};
use gpui::{div, prelude::*, px, rgb, Keystroke, SharedString};

pub use crate::core::editor_geometry::{TERM_PAD_X, TERM_PAD_Y};
pub const TERM_LINE_HEIGHT_PX: f32 = crate::core::editor_geometry::TERM_LINE_HEIGHT;
/// Thickness of the bar and underline cursors.
const CURSOR_THICKNESS_PX: f32 = 2.;

/// Bar, underline, or (while unfocused) hollow cursor drawn over the text grid.
fn cursor_overlay(snapshot: &TerminalSnapshot, focused: bool, advance: f32) -> gpui::Div {
    let wide = snapshot
        .lines
        .get(snapshot.cursor_row)
        .and_then(|row| row.get(snapshot.cursor_col + 1))
        .is_some_and(|cell| cell.wide_spacer);
    let width = advance * if wide { 2. } else { 1. };
    let x = TERM_PAD_X + snapshot.cursor_col as f32 * advance;
    let y = TERM_PAD_Y + snapshot.cursor_row as f32 * TERM_LINE_HEIGHT_PX;
    let color = rgb(colors::TERMINAL_CURSOR);
    let cursor = div().absolute().left(px(x));
    if !focused {
        return cursor
            .top(px(y))
            .w(px(width))
            .h(px(TERM_LINE_HEIGHT_PX))
            .border_1()
            .border_color(color);
    }
    match snapshot.cursor_shape {
        TermCursorShape::Underline => cursor
            .top(px(y + TERM_LINE_HEIGHT_PX - CURSOR_THICKNESS_PX))
            .w(px(width))
            .h(px(CURSOR_THICKNESS_PX))
            .bg(color),
        // A focused block is drawn inline; the bar is the fallback overlay.
        TermCursorShape::Bar | TermCursorShape::Block => cursor
            .top(px(y))
            .w(px(CURSOR_THICKNESS_PX))
            .h(px(TERM_LINE_HEIGHT_PX))
            .bg(color),
    }
}

/// Convert non-printable control & navigation `Keystroke`s into VT100/xterm bytes.
/// Printable ASCII and Chinese IME text is delivered via `EntityInputHandler::replace_text_in_range`.
/// When `app_cursor` (DECCKM) is active, unmodified cursor keys emit SS3 (`\x1bOA..D`) for TUI apps.
pub fn control_keystroke_to_pty_bytes(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let key = keystroke.key.as_str();
    let ctrl = keystroke.modifiers.control;
    let alt = keystroke.modifiers.alt;

    // Ctrl+A..Z control codes
    if ctrl && !alt && key.len() == 1 {
        let b = key.as_bytes()[0].to_ascii_lowercase();
        if b.is_ascii_lowercase() {
            return Some(vec![b - b'a' + 1]);
        }
        if b == b'[' {
            return Some(vec![0x1b]);
        }
        if b == b'\\' {
            return Some(vec![0x1c]);
        }
        if b == b']' {
            return Some(vec![0x1d]);
        }
    }

    // Ctrl+Space -> NUL
    if ctrl && !alt && key == "space" {
        return Some(vec![0x00]);
    }

    // Modified arrow keys (xterm CSI 1;<mod><dir>) for Ctrl+Left/Right word jump, Shift+Arrow, Alt+Arrow
    let modifier_code: Option<u8> = match (keystroke.modifiers.shift, alt, ctrl) {
        (true, false, false) => Some(2),
        (false, true, false) => Some(3),
        (true, true, false) => Some(4),
        (false, false, true) => Some(5),
        (true, false, true) => Some(6),
        (false, true, true) => Some(7),
        (true, true, true) => Some(8),
        (false, false, false) => None,
    };

    if let Some(m) = modifier_code {
        let dir = match key {
            "up" => Some(b'A'),
            "down" => Some(b'B'),
            "right" => Some(b'C'),
            "left" => Some(b'D'),
            "home" => Some(b'H'),
            "end" => Some(b'F'),
            _ => None,
        };
        if let Some(d) = dir {
            return Some(format!("\x1b[1;{m}{}", d as char).into_bytes());
        }
    }

    match key {
        "enter" => {
            if keystroke.modifiers.shift || alt {
                // Multi-line newline in Codex / Claude Code / Readline without submitting.
                Some(b"\x1b\r".to_vec())
            } else {
                Some(vec![b'\r'])
            }
        }
        "backspace" => Some(vec![0x7f]),
        "tab" => {
            if keystroke.modifiers.shift {
                Some(b"\x1b[Z".to_vec())
            } else {
                Some(vec![b'\t'])
            }
        }
        "escape" => Some(vec![0x1b]),
        "up" => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }.to_vec()),
        "down" => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }.to_vec()),
        "right" => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }.to_vec()),
        "left" => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }.to_vec()),
        "home" => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }.to_vec()),
        "end" => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }.to_vec()),
        "pageup" => Some(b"\x1b[5~".to_vec()),
        "pagedown" => Some(b"\x1b[6~".to_vec()),
        "delete" => Some(b"\x1b[3~".to_vec()),
        "insert" => Some(b"\x1b[2~".to_vec()),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(b"\x1b[15~".to_vec()),
        "f6" => Some(b"\x1b[17~".to_vec()),
        "f7" => Some(b"\x1b[18~".to_vec()),
        "f8" => Some(b"\x1b[19~".to_vec()),
        "f9" => Some(b"\x1b[20~".to_vec()),
        "f10" => Some(b"\x1b[21~".to_vec()),
        "f11" => Some(b"\x1b[23~".to_vec()),
        "f12" => Some(b"\x1b[24~".to_vec()),
        _ => {
            if alt && !ctrl {
                if let Some(ref ch) = keystroke.key_char {
                    if !ch.is_empty() {
                        let mut out = vec![0x1b];
                        out.extend_from_slice(ch.as_bytes());
                        return Some(out);
                    }
                }
            }
            None
        }
    }
}

/// Convert any GPUI `Keystroke` (control + printable) into VT100/xterm PTY bytes.
pub fn keystroke_to_pty_bytes(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    if let Some(ctrl_bytes) = control_keystroke_to_pty_bytes(keystroke, app_cursor) {
        return Some(ctrl_bytes);
    }
    if keystroke.key == "space" {
        return Some(vec![b' ']);
    }
    if let Some(ref ch) = keystroke.key_char {
        if !ch.is_empty() && !keystroke.modifiers.control {
            return Some(ch.as_bytes().to_vec());
        }
    }
    None
}

/// Style shared by consecutive cells that render as one text run.
#[derive(Clone, Copy, PartialEq)]
struct RunStyle {
    fg: u32,
    bg: Option<u32>,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

impl RunStyle {
    fn of(cell: &RenderCell) -> Self {
        Self {
            fg: cell.fg,
            bg: cell.bg,
            bold: cell.bold,
            italic: cell.italic,
            underline: cell.underline,
            strikeout: cell.strikeout,
        }
    }

    /// Trailing spaces in this style draw nothing and can be dropped.
    fn is_invisible_blank(self) -> bool {
        self.bg.is_none() && !self.underline && !self.strikeout
    }

    fn element(self, text: String) -> gpui::Div {
        let mut el = div()
            .text_color(rgb(self.fg))
            .child(SharedString::from(text));
        if let Some(bg) = self.bg {
            el = el.bg(rgb(bg));
        }
        if self.bold {
            el = el.font_weight(gpui::FontWeight::BOLD);
        }
        if self.italic {
            el = el.italic();
        }
        if self.underline {
            el = el.underline();
        }
        if self.strikeout {
            el = el.line_through();
        }
        el
    }
}

/// Group consecutive cells on a terminal row with identical style into minimal runs
/// so GPUI renders each row quickly with minimal element allocations.
///
/// `cursor_on` is the blink phase; a steady cursor always passes `true`. A focused block
/// cursor is drawn inline by inverting its cell; bar, underline and the hollow box shown
/// while unfocused are drawn as an overlay. `advance` is the measured column width; every run is
/// pinned to `start_col * advance` so glyphs from fallback fonts cannot shift later columns.
pub fn render_terminal_grid(
    snapshot: &TerminalSnapshot,
    focused: bool,
    cursor_on: bool,
    advance: f32,
    selection: Option<TermSelection>,
) -> gpui::Div {
    let mut grid = div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .px(px(TERM_PAD_X))
        .py(px(TERM_PAD_Y))
        .bg(rgb(colors::CONSOLE))
        .font_family(fonts::MONO_FAMILY)
        .text_size(px(font_size::TERMINAL))
        .overflow_hidden();

    let show_cursor = snapshot.cursor_visible && (cursor_on || !focused);
    let inline_block = show_cursor && focused && snapshot.cursor_shape == TermCursorShape::Block;

    for (row_idx, row_cells) in snapshot.lines.iter().enumerate() {
        let cursor_col =
            (inline_block && row_idx == snapshot.cursor_row).then_some(snapshot.cursor_col);
        let mut runs = split_row(row_cells, |col, cell| {
            let mut style = RunStyle::of(cell);
            if selection.is_some_and(|sel| sel.contains(row_idx, col)) {
                style.bg = Some(colors::TERMINAL_SELECTION);
            }
            if cursor_col == Some(col) {
                style.fg = colors::CONSOLE;
                style.bg = Some(colors::TERMINAL_CURSOR);
            }
            style
        });
        // Trailing blanks that draw nothing are dropped to save shaping work.
        trim_trailing_blanks(&mut runs, |style| style.is_invisible_blank());

        let mut row_div = div()
            .relative()
            .w_full()
            .h(px(TERM_LINE_HEIGHT_PX))
            .flex_shrink_0()
            .overflow_hidden();
        for run in runs {
            let mut el = run
                .style
                .element(run.text)
                .absolute()
                .top_0()
                .left(px(run.start_col as f32 * advance))
                .w(px(run.cols as f32 * advance))
                .h_full()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .overflow_hidden();
            if run.wide {
                el = el.justify_center();
            }
            row_div = row_div.child(el);
        }
        grid = grid.child(row_div);
    }

    if show_cursor && !inline_block {
        grid = grid.child(cursor_overlay(snapshot, focused, advance));
    }

    if snapshot.exited {
        grid = grid.child(
            div()
                .mt(px(space::XS))
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::DIM))
                .child("[进程已退出]"),
        );
    }

    grid
}
