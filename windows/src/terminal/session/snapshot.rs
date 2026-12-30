//! Terminal viewport snapshot extraction, plain-text copy, OSC title filtering,
//! and ANSI 16 / 256 / 24-bit color resolution.

use super::RioTermListener;
use crate::core::theme::colors;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{
    Color as AnsiColor, CursorShape as VteCursorShape, NamedColor,
};

#[derive(Debug, Clone)]
pub struct RenderCell {
    pub ch: char,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    /// Any underline style (single, double, curly, dotted, dashed) renders as one underline.
    pub underline: bool,
    pub strikeout: bool,
    pub wide_spacer: bool,
}

/// Cursor shape requested by the shell (DECSCUSR) or the default style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermCursorShape {
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone)]
pub struct TerminalSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_visible: bool,
    pub cursor_shape: TermCursorShape,
    pub cursor_blinking: bool,
    pub display_offset: usize,
    pub alt_screen: bool,
    pub mouse_mode: bool,
    /// The app also wants drag (button-held motion) reports.
    pub mouse_drag: bool,
    /// Reports use the SGR encoding (`CSI < b;x;y M/m`).
    pub mouse_sgr: bool,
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
                fg: colors::TERMINAL_FG,
                bg: None,
                bold: false,
                italic: false,
                underline: false,
                strikeout: false,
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
            let actual_bg = bg.unwrap_or(colors::CONSOLE);
            bg = Some(fg);
            fg = actual_bg;
        }
        let effective_bg = bg.unwrap_or(colors::CONSOLE);
        if flags.contains(CellFlags::DIM) {
            fg = dim_color(fg, effective_bg);
        }
        if flags.contains(CellFlags::HIDDEN) {
            fg = effective_bg;
        }
        lines[line_idx as usize][col_idx] = RenderCell {
            ch: cell.c,
            fg,
            bg,
            bold: flags.contains(CellFlags::BOLD),
            italic: flags.contains(CellFlags::ITALIC),
            underline: flags.intersects(CellFlags::ALL_UNDERLINES),
            strikeout: flags.contains(CellFlags::STRIKEOUT),
            wide_spacer: flags.contains(CellFlags::WIDE_CHAR_SPACER),
        };
    }

    let cursor_row_i32 = cursor.point.line.0 + display_offset as i32;
    let style = term.cursor_style();
    let (cursor_shape, shape_visible) = match style.shape {
        VteCursorShape::Beam => (TermCursorShape::Bar, true),
        VteCursorShape::Underline => (TermCursorShape::Underline, true),
        VteCursorShape::Block | VteCursorShape::HollowBlock => (TermCursorShape::Block, true),
        VteCursorShape::Hidden => (TermCursorShape::Block, false),
    };
    let cursor_visible = shape_visible
        && mode.contains(TermMode::SHOW_CURSOR)
        && cursor_row_i32 >= 0
        && (cursor_row_i32 as usize) < rows;

    TerminalSnapshot {
        cols,
        rows,
        cursor_col: cursor.point.column.0.min(cols.saturating_sub(1)),
        cursor_row: cursor_row_i32.clamp(0, rows.saturating_sub(1) as i32) as usize,
        cursor_visible,
        cursor_shape,
        cursor_blinking: style.blinking,
        display_offset,
        alt_screen: mode.contains(TermMode::ALT_SCREEN),
        mouse_mode: mode.intersects(
            TermMode::MOUSE_REPORT_CLICK
                | TermMode::MOUSE_DRAG
                | TermMode::MOUSE_MOTION
                | TermMode::SGR_MOUSE,
        ),
        mouse_drag: mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION),
        mouse_sgr: mode.contains(TermMode::SGR_MOUSE),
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

/// SGR 2 (faint): two thirds of the way from the background to the foreground.
fn dim_color(fg: u32, bg: u32) -> u32 {
    let mix = |shift: u32| {
        let (f, b) = ((fg >> shift) & 0xff, (bg >> shift) & 0xff);
        ((f * 2 + b) / 3) << shift
    };
    mix(16) | mix(8) | mix(0)
}

pub fn resolve_ansi_color(color: AnsiColor, is_fg: bool) -> u32 {
    match color {
        AnsiColor::Spec(rgb) => ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | (rgb.b as u32),
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::BrightForeground => colors::TERMINAL_FG,
            NamedColor::Background => colors::CONSOLE,
            NamedColor::Black => colors::ANSI16[0],
            NamedColor::Red => colors::ANSI16[1],
            NamedColor::Green => colors::ANSI16[2],
            NamedColor::Yellow => colors::ANSI16[3],
            NamedColor::Blue => colors::ANSI16[4],
            NamedColor::Magenta => colors::ANSI16[5],
            NamedColor::Cyan => colors::ANSI16[6],
            NamedColor::White => colors::ANSI16[7],
            NamedColor::BrightBlack => colors::ANSI16[8],
            NamedColor::BrightRed => colors::ANSI16[9],
            NamedColor::BrightGreen => colors::ANSI16[10],
            NamedColor::BrightYellow => colors::ANSI16[11],
            NamedColor::BrightBlue => colors::ANSI16[12],
            NamedColor::BrightMagenta => colors::ANSI16[13],
            NamedColor::BrightCyan => colors::ANSI16[14],
            NamedColor::BrightWhite => colors::ANSI16[15],
            NamedColor::DimForeground => colors::MUTED,
            _ => {
                if is_fg {
                    colors::TERMINAL_FG
                } else {
                    colors::CONSOLE
                }
            }
        },
        AnsiColor::Indexed(idx) => indexed_256_color(idx),
    }
}

fn indexed_256_color(idx: u8) -> u32 {
    if idx < 16 {
        return colors::ANSI16[idx as usize];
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
            colors::TERMINAL_FG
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

#[cfg(test)]
mod palette_tests {
    use super::*;

    fn luminance(rgb: u32) -> f64 {
        let ch = |s: u32| {
            let c = ((rgb >> s) & 0xff) as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn named_and_indexed_ansi_colors_share_one_palette() {
        for i in 0..16u8 {
            assert_eq!(
                resolve_ansi_color(AnsiColor::Indexed(i), true),
                colors::ANSI16[i as usize]
            );
        }
        assert_eq!(
            resolve_ansi_color(AnsiColor::Named(NamedColor::BrightBlack), true),
            colors::ANSI16[8]
        );
    }

    #[test]
    fn dim_moves_foreground_toward_background() {
        assert_eq!(dim_color(0xffffff, 0x000000), 0xaaaaaa);
        assert_eq!(dim_color(0x123456, 0x123456), 0x123456);
    }

    #[test]
    fn bright_black_is_readable_on_console() {
        assert!(contrast(colors::ANSI16[8], colors::CONSOLE) >= 4.5);
    }
}
