//! Terminal viewport snapshot extraction, plain-text copy, OSC title filtering,
//! and ANSI 16 / 256 / 24-bit color resolution.

use super::RioTermListener;
use crate::core::theme::colors;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor};

#[derive(Debug, Clone)]
pub struct RenderCell {
    pub ch: char,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub underline: bool,
    pub wide_spacer: bool,
}

#[derive(Debug, Clone)]
pub struct TerminalSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_visible: bool,
    pub display_offset: usize,
    pub alt_screen: bool,
    pub mouse_mode: bool,
    pub app_cursor: bool,
    pub lines: Vec<Vec<RenderCell>>,
    pub title: Option<String>,
    pub exited: bool,
}

/// Filter out noisy raw Windows executable path titles (e.g. `C:\...\busybox.exe`,
/// `Windows PowerShell`, `Command Prompt`) so tab titles stay concise.
pub(super) fn clean_osc_title(osc_title: &str) -> Option<&str> {
    let trimmed = osc_title.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_raw_shell_exe = lower.ends_with(".exe")
        || lower.ends_with(".exe -i")
        || (lower.contains(":\\") && lower.contains("busybox"))
        || lower == "windows powershell"
        || lower == "command prompt";
    (!is_raw_shell_exe).then_some(trimmed)
}

pub(super) fn extract_snapshot(
    term: &Term<RioTermListener>,
    title: Option<String>,
    exited: bool,
) -> TerminalSnapshot {
    let content = term.renderable_content();
    let cols = term.columns();
    let rows = term.screen_lines();
    let display_offset = content.display_offset;
    let mode = content.mode;
    let cursor = content.cursor;

    let mut lines = vec![
        vec![
            RenderCell {
                ch: ' ',
                fg: colors::FG,
                bg: None,
                bold: false,
                underline: false,
                wide_spacer: false,
            };
            cols
        ];
        rows
    ];

    for indexed in content.display_iter {
        let line_idx = indexed.point.line.0 + display_offset as i32;
        let col_idx = indexed.point.column.0;
        if line_idx < 0 || line_idx >= rows as i32 || col_idx >= cols {
            continue;
        }
        let cell = indexed.cell;
        let flags = cell.flags;
        let mut fg = resolve_ansi_color(cell.fg, true);
        let mut bg = match cell.bg {
            AnsiColor::Named(NamedColor::Background) => None,
            other => Some(resolve_ansi_color(other, false)),
        };
        if flags.contains(CellFlags::INVERSE) {
            let actual_bg = bg.unwrap_or(colors::BG);
            bg = Some(fg);
            fg = actual_bg;
        }
        lines[line_idx as usize][col_idx] = RenderCell {
            ch: cell.c,
            fg,
            bg,
            bold: flags.contains(CellFlags::BOLD),
            underline: flags.contains(CellFlags::UNDERLINE),
            wide_spacer: flags.contains(CellFlags::WIDE_CHAR_SPACER),
        };
    }

    let cursor_row_i32 = cursor.point.line.0 + display_offset as i32;
    let cursor_visible = mode.contains(TermMode::SHOW_CURSOR)
        && cursor_row_i32 >= 0
        && (cursor_row_i32 as usize) < rows;

    TerminalSnapshot {
        cols,
        rows,
        cursor_col: cursor.point.column.0.min(cols.saturating_sub(1)),
        cursor_row: cursor_row_i32.clamp(0, rows.saturating_sub(1) as i32) as usize,
        cursor_visible,
        display_offset,
        alt_screen: mode.contains(TermMode::ALT_SCREEN),
        mouse_mode: mode.intersects(
            TermMode::MOUSE_REPORT_CLICK
                | TermMode::MOUSE_DRAG
                | TermMode::MOUSE_MOTION
                | TermMode::SGR_MOUSE,
        ),
        app_cursor: mode.contains(TermMode::APP_CURSOR),
        lines,
        title,
        exited,
    }
}

pub(super) fn copy_grid_lines(
    term: &Term<RioTermListener>,
    start_row: usize,
    end_row: usize,
) -> String {
    let grid = term.grid();
    let rows = term.screen_lines();
    let cols = term.columns();
    if rows == 0 || cols == 0 || start_row >= rows {
        return String::new();
    }
    let end_row = end_row.min(rows - 1);
    if start_row > end_row {
        return String::new();
    }
    let offset = grid.display_offset() as i32;
    let mut out = Vec::with_capacity(end_row - start_row + 1);
    for r in start_row..=end_row {
        let line = Line(r as i32 - offset);
        let mut s = String::new();
        for c in 0..cols {
            let cell = &grid[line][Column(c)];
            if !cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
                s.push(cell.c);
            }
        }
        out.push(s.trim_end().to_string());
    }
    out.join("\n")
}

pub fn resolve_ansi_color(color: AnsiColor, is_fg: bool) -> u32 {
    match color {
        AnsiColor::Spec(rgb) => ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | (rgb.b as u32),
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::BrightForeground => colors::FG,
            NamedColor::Background => colors::BG,
            NamedColor::Black => 0x242830,
            NamedColor::Red => 0xf08088,
            NamedColor::Green => 0x87ce91,
            NamedColor::Yellow => 0xe9bd78,
            NamedColor::Blue => 0x79baff,
            NamedColor::Magenta => 0xc79af4,
            NamedColor::Cyan => 0x70d0d9,
            NamedColor::White => 0xdce0e5,
            NamedColor::BrightBlack => 0x5c6675,
            NamedColor::BrightRed => 0xff949b,
            NamedColor::BrightGreen => 0x9ee0a7,
            NamedColor::BrightYellow => 0xf4cf8e,
            NamedColor::BrightBlue => 0x97cbff,
            NamedColor::BrightMagenta => 0xd9b3ff,
            NamedColor::BrightCyan => 0x8be4ec,
            NamedColor::BrightWhite => 0xf4f6f9,
            NamedColor::DimForeground => colors::MUTED,
            _ => {
                if is_fg {
                    colors::FG
                } else {
                    colors::BG
                }
            }
        },
        AnsiColor::Indexed(idx) => indexed_256_color(idx),
    }
}

fn indexed_256_color(idx: u8) -> u32 {
    const ANSI16: [u32; 16] = [
        0x242830, 0xf08088, 0x87ce91, 0xe9bd78, 0x79baff, 0xc79af4, 0x70d0d9, 0xdce0e5, 0x5c6675,
        0xff949b, 0x9ee0a7, 0xf4cf8e, 0x97cbff, 0xd9b3ff, 0x8be4ec, 0xf4f6f9,
    ];
    if idx < 16 {
        return ANSI16[idx as usize];
    }
    if idx >= 232 {
        let g = (8 + (idx - 232) as u32 * 10) & 0xff;
        return (g << 16) | (g << 8) | g;
    }
    let n = idx - 16;
    let r = n / 36;
    let g = (n % 36) / 6;
    let b = n % 6;
    let map = |v: u8| -> u32 {
        if v == 0 {
            0
        } else {
            55 + v as u32 * 40
        }
    };
    (map(r) << 16) | (map(g) << 8) | map(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::Rgb;

    #[test]
    fn resolves_truecolor_indexed_and_named_ansi_colors() {
        assert_eq!(
            resolve_ansi_color(
                AnsiColor::Spec(Rgb {
                    r: 0x12,
                    g: 0x34,
                    b: 0x56
                }),
                true
            ),
            0x123456
        );
        assert_eq!(
            resolve_ansi_color(AnsiColor::Named(NamedColor::Foreground), true),
            colors::FG
        );
        assert_eq!(resolve_ansi_color(AnsiColor::Indexed(1), true), 0xf08088);
        assert_eq!(resolve_ansi_color(AnsiColor::Indexed(16), true), 0x000000);
        assert_eq!(resolve_ansi_color(AnsiColor::Indexed(231), true), 0xffffff);
        assert_eq!(resolve_ansi_color(AnsiColor::Indexed(232), true), 0x080808);
    }

    #[test]
    fn filters_raw_shell_executable_osc_titles() {
        assert_eq!(
            clean_osc_title("  nvim src/main.rs  "),
            Some("nvim src/main.rs")
        );
        assert_eq!(clean_osc_title("C:\\Windows\\System32\\cmd.exe"), None);
        assert_eq!(clean_osc_title("C:\\Rio\\tools\\busybox.exe sh -i"), None);
        assert_eq!(clean_osc_title("Windows PowerShell"), None);
        assert_eq!(clean_osc_title("Command Prompt"), None);
        assert_eq!(clean_osc_title(""), None);
    }
}
