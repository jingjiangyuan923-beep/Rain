//! GPUI terminal grid renderer and keyboard-to-VT input translator.

#![cfg(feature = "ui")]

use crate::core::theme::{colors, font_size, fonts};
use crate::terminal::session::TerminalSnapshot;
use gpui::{div, prelude::*, px, rgb, Keystroke, SharedString};

pub const TERM_PAD_X: f32 = 10.;
pub const TERM_PAD_Y: f32 = 6.;
pub const TERM_LINE_HEIGHT_PX: f32 = 19.5;
pub const TERM_CHAR_WIDTH_PX: f32 = 8.6;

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

/// Group consecutive cells on a terminal row with identical style into minimal runs
/// so GPUI renders each row quickly with minimal element allocations.
pub fn render_terminal_grid(snapshot: &TerminalSnapshot, focused: bool) -> gpui::Div {
    let mut grid = div()
        .flex()
        .flex_col()
        .size_full()
        .px(px(TERM_PAD_X))
        .py(px(TERM_PAD_Y))
        .bg(rgb(colors::CONSOLE))
        .font_family(fonts::MONO_FAMILY)
        .text_size(px(font_size::TERMINAL))
        .overflow_hidden();

    for (row_idx, row_cells) in snapshot.lines.iter().enumerate() {
        let mut row_div = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(TERM_LINE_HEIGHT_PX))
            .overflow_hidden()
            .whitespace_nowrap();

        let mut run_text = String::new();
        let mut run_fg = colors::FG;
        let mut run_bg: Option<u32> = None;
        let mut run_bold = false;
        let mut run_underline = false;

        let flush_run = |row_div: gpui::Div,
                         text: &mut String,
                         fg: u32,
                         bg: Option<u32>,
                         bold: bool,
                         underline: bool|
         -> gpui::Div {
            if text.is_empty() {
                return row_div;
            }
            let s = std::mem::take(text);
            let mut el = div().text_color(rgb(fg)).child(SharedString::from(s));
            if let Some(bg_rgb) = bg {
                el = el.bg(rgb(bg_rgb));
            }
            if bold {
                el = el.font_weight(gpui::FontWeight::BOLD);
            }
            if underline {
                el = el.underline();
            }
            row_div.child(el)
        };

        for (col_idx, cell) in row_cells.iter().enumerate() {
            if cell.wide_spacer {
                continue;
            }
            let is_cursor = focused
                && snapshot.cursor_visible
                && row_idx == snapshot.cursor_row
                && col_idx == snapshot.cursor_col;

            let (fg, bg) = if is_cursor {
                (colors::BG, Some(colors::FG))
            } else {
                (cell.fg, cell.bg)
            };

            if !run_text.is_empty()
                && (fg != run_fg
                    || bg != run_bg
                    || cell.bold != run_bold
                    || cell.underline != run_underline)
            {
                row_div = flush_run(
                    row_div,
                    &mut run_text,
                    run_fg,
                    run_bg,
                    run_bold,
                    run_underline,
                );
            }
            if run_text.is_empty() {
                run_fg = fg;
                run_bg = bg;
                run_bold = cell.bold;
                run_underline = cell.underline;
            }
            run_text.push(cell.ch);
        }

        // Trim trailing default-colored whitespace runs to save shaping work while preserving cursor.
        if run_bg.is_none() {
            let trimmed_len = run_text.trim_end_matches(' ').len();
            run_text.truncate(trimmed_len);
        }
        row_div = flush_run(
            row_div,
            &mut run_text,
            run_fg,
            run_bg,
            run_bold,
            run_underline,
        );
        grid = grid.child(row_div);
    }

    if snapshot.exited {
        grid = grid.child(
            div()
                .mt(px(4.0))
                .text_size(px(font_size::STATUS))
                .text_color(rgb(colors::DIM))
                .child("[进程已退出]"),
        );
    }

    grid
}
