//! Single source of editor, terminal and window-chrome geometry for Rio.
//!
//! Rendering, hit testing, scroll clamping, IME anchoring and PTY sizing all read these
//! helpers, so the drawn layout and the math that maps pointer positions onto it cannot drift.

use crate::core::theme::metrics;

/// Fixed chrome sizes in logical pixels.
pub mod chrome {
    /// Title bar / menu row height.
    pub const TOP_BAR_H: f32 = 36.0;
    /// Editor tab strip height.
    pub const TAB_STRIP_H: f32 = 34.0;
    /// Breadcrumb row height below the tab strip.
    pub const BREADCRUMB_H: f32 = 28.0;
    /// Preview mode bar height (source / preview toggles).
    pub const PREVIEW_BAR_H: f32 = 36.0;
    /// In-file find bar height.
    pub const FIND_BAR_H: f32 = 36.0;
    /// Bottom status bar height.
    pub const STATUS_BAR_H: f32 = 27.0;
    /// Thickness of the draggable splitters between panes.
    pub const SPLITTER_W: f32 = 5.0;
    /// Horizontal space reserved for the editor column when sizing the sidebar.
    pub const MIN_EDITOR_W: f32 = 530.0;
}

use chrome::*;

/// Height of one editor row.
pub const EDITOR_LINE_HEIGHT: f32 = 22.0;
/// Advance of the code font until the text system has measured it.
pub const FALLBACK_CODE_ADVANCE: f32 = 8.6;
/// Advance of one gutter digit until measured.
pub const FALLBACK_GUTTER_DIGIT: f32 = 8.5;
/// Advance of the terminal font until measured.
pub const FALLBACK_TERMINAL_ADVANCE: f32 = 8.6;
/// The editor never reports fewer rows than this, even in a squeezed window.
pub const MIN_EDITOR_ROWS: usize = 8;
/// Rows rendered past the last full row so a partially visible row never leaves a gap.
pub const OVERSCAN_ROWS: usize = 2;
/// Narrowest code area used for horizontal scroll-follow.
pub const MIN_CODE_VIEW_W: f32 = 160.0;

const GUTTER_MIN_DIGITS: usize = 3;
const GUTTER_PADDING: f32 = 24.0;
const GUTTER_MIN_W: f32 = 48.0;

/// Terminal grid padding inside each pane.
pub const TERM_PAD_X: f32 = 10.0;
pub const TERM_PAD_Y: f32 = 6.0;
/// Height of one terminal row.
pub const TERM_LINE_HEIGHT: f32 = metrics::TERMINAL_LINE_HEIGHT;
/// Smallest PTY size ever requested.
pub const MIN_TERM_COLS: u16 = 10;
pub const MIN_TERM_ROWS: u16 = 4;

/// Measured glyph advances. Every column computation uses these instead of literals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphMetrics {
    pub code_advance: f32,
    pub gutter_digit: f32,
    pub terminal_advance: f32,
}

impl Default for GlyphMetrics {
    fn default() -> Self {
        Self {
            code_advance: FALLBACK_CODE_ADVANCE,
            gutter_digit: FALLBACK_GUTTER_DIGIT,
            terminal_advance: FALLBACK_TERMINAL_ADVANCE,
        }
    }
}

impl GlyphMetrics {
    /// Build from measured advances, replacing missing or nonsensical values with fallbacks.
    pub fn measured(code: Option<f32>, gutter: Option<f32>, terminal: Option<f32>) -> Self {
        let pick = |v: Option<f32>, fallback: f32| match v {
            Some(v) if v.is_finite() && v > 0.5 => v,
            _ => fallback,
        };
        Self {
            code_advance: pick(code, FALLBACK_CODE_ADVANCE),
            gutter_digit: pick(gutter, FALLBACK_GUTTER_DIGIT),
            terminal_advance: pick(terminal, FALLBACK_TERMINAL_ADVANCE),
        }
    }
}

fn digit_count(mut n: usize) -> usize {
    let mut digits = 1;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    digits
}

/// Line-number gutter width; grows with the digit count so huge files never overflow it.
pub fn gutter_width(total_lines: usize, digit_w: f32) -> f32 {
    let digits = digit_count(total_lines.max(1)).max(GUTTER_MIN_DIGITS);
    (digits as f32 * digit_w + GUTTER_PADDING).max(GUTTER_MIN_W)
}

/// Horizontal space taken by the sidebar and its splitter (zero when the sidebar is hidden).
pub fn sidebar_extent(side_w: f32) -> f32 {
    if side_w > 0.0 {
        side_w + SPLITTER_W
    } else {
        0.0
    }
}

/// Height of the right column between the top bar and the status bar.
pub fn right_column_height(window_h: f32) -> f32 {
    (window_h - TOP_BAR_H - STATUS_BAR_H).max(0.0)
}

/// Height of the code viewport below the tab strip, breadcrumb and optional find bar.
pub fn editor_body_height(column_h: f32, term_h: f32, find_visible: bool) -> f32 {
    let find_h = if find_visible { FIND_BAR_H } else { 0.0 };
    (column_h - term_h - TAB_STRIP_H - BREADCRUMB_H - find_h).max(0.0)
}

/// Row counts for one editor viewport height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorRows {
    /// Rows that fit completely; used for scroll-follow and paging.
    pub full: usize,
    /// Rows to render, including the partial row and overscan.
    pub render: usize,
}

pub fn editor_rows(body_h: f32) -> EditorRows {
    let body_h = body_h.max(0.0);
    let full = ((body_h / EDITOR_LINE_HEIGHT).floor() as usize).max(MIN_EDITOR_ROWS);
    let partial = ((body_h / EDITOR_LINE_HEIGHT).ceil() as usize).max(full);
    EditorRows {
        full,
        render: partial + OVERSCAN_ROWS,
    }
}

/// Window x of visual column 0 of the code text (before horizontal scroll).
pub fn code_origin_x(side_w: f32, gutter_w: f32) -> f32 {
    sidebar_extent(side_w) + gutter_w
}

/// Visible width of the code text area.
pub fn code_view_width(window_w: f32, side_w: f32, gutter_w: f32) -> f32 {
    (window_w - code_origin_x(side_w, gutter_w)).max(MIN_CODE_VIEW_W)
}

/// Fractional visual column under a pointer at window x.
pub fn pointer_visual_col(x: f32, origin_x: f32, scroll_x: f32, advance: f32) -> f32 {
    if advance <= 0.0 {
        return 0.0;
    }
    (x - origin_x + scroll_x).max(0.0) / advance
}

/// Offset of a visual column from the start of the code text.
pub fn visual_col_x(col: usize, advance: f32) -> f32 {
    col as f32 * advance
}

/// First visible line after scrolling just enough to reveal `line` (0-based).
pub fn reveal_line(line: usize, scroll: usize, full_rows: usize) -> usize {
    let full_rows = full_rows.max(1);
    if line < scroll {
        line
    } else if line >= scroll + full_rows {
        line.saturating_sub(full_rows.saturating_sub(2))
    } else {
        scroll
    }
}

/// Horizontal scroll offset after revealing a caret at `cursor_x` inside a view `view_w` wide.
pub fn reveal_x(cursor_x: f32, scroll_x: f32, view_w: f32) -> f32 {
    if cursor_x < scroll_x + 16.0 {
        (cursor_x - 32.0).max(0.0)
    } else if cursor_x > scroll_x + view_w - 24.0 {
        (cursor_x - view_w + 48.0).max(0.0)
    } else {
        scroll_x
    }
}

/// Window y of the first code row: below the top bar, tab strip, breadcrumb and (for previewable
/// documents) the preview mode bar. The find bar sits below the code, so it never shifts this.
pub fn code_body_top(preview_bar: bool) -> f32 {
    TOP_BAR_H + TAB_STRIP_H + BREADCRUMB_H + if preview_bar { PREVIEW_BAR_H } else { 0.0 }
}

/// Most rows a single drag-autoscroll step may move.
pub const MAX_DRAG_SCROLL_ROWS: isize = 8;

/// Rows to scroll while drag-selecting with the pointer at window y; zero inside `top..bottom`.
/// Speed grows by one row per line height the pointer is past the edge.
pub fn drag_autoscroll_rows(y: f32, top: f32, bottom: f32) -> isize {
    let past = if y < top {
        -(top - y)
    } else if y >= bottom {
        y - bottom
    } else {
        return 0;
    };
    let steps = (1 + (past.abs() / EDITOR_LINE_HEIGHT) as isize).min(MAX_DRAG_SCROLL_ROWS);
    if past < 0.0 {
        -steps
    } else {
        steps
    }
}

/// 0-based document line under window y, clamped to the visible rows and the document.
pub fn pointer_line(y: f32, top: f32, bottom: f32, scroll: usize, total_lines: usize) -> usize {
    let last_y = (bottom - 1.0).max(top);
    let row = ((y.clamp(top, last_y) - top) / EDITOR_LINE_HEIGHT) as usize;
    (scroll + row).min(total_lines.saturating_sub(1))
}

/// PTY `(cols, rows)` for a terminal pane of the given logical size.
pub fn terminal_grid_size(pane_w: f32, pane_h: f32, advance: f32) -> (u16, u16) {
    let advance = if advance > 0.0 {
        advance
    } else {
        FALLBACK_TERMINAL_ADVANCE
    };
    let cols = ((pane_w - 2.0 * TERM_PAD_X) / advance)
        .floor()
        .max(MIN_TERM_COLS as f32);
    let rows = ((pane_h - 2.0 * TERM_PAD_Y) / TERM_LINE_HEIGHT)
        .floor()
        .max(MIN_TERM_ROWS as f32);
    (
        cols.min(u16::MAX as f32) as u16,
        rows.min(u16::MAX as f32) as u16,
    )
}

/// Pane-local top-left of a terminal cell.
pub fn terminal_cell_origin(col: usize, row: usize, advance: f32) -> (f32, f32) {
    (
        TERM_PAD_X + col as f32 * advance,
        TERM_PAD_Y + row as f32 * TERM_LINE_HEIGHT,
    )
}

/// Terminal `(col, row)` under a pane-local point.
pub fn terminal_cell_at(x: f32, y: f32, advance: f32) -> (usize, usize) {
    let advance = if advance > 0.0 {
        advance
    } else {
        FALLBACK_TERMINAL_ADVANCE
    };
    (
        ((x - TERM_PAD_X).max(0.0) / advance) as usize,
        ((y - TERM_PAD_Y).max(0.0) / TERM_LINE_HEIGHT) as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gutter_grows_with_digit_count() {
        assert_eq!(gutter_width(1, 8.5), 49.5);
        assert_eq!(gutter_width(999, 8.5), 49.5);
        assert_eq!(gutter_width(1_000, 8.5), 58.0);
        assert_eq!(gutter_width(1_234_567, 8.0), 80.0);
        assert_eq!(gutter_width(10, 1.0), GUTTER_MIN_W);
    }

    #[test]
    fn sidebar_extent_includes_splitter_only_when_shown() {
        assert_eq!(sidebar_extent(0.0), 0.0);
        assert_eq!(sidebar_extent(240.0), 245.0);
    }

    #[test]
    fn editor_rows_share_one_formula() {
        let body = editor_body_height(right_column_height(820.0), 0.0, false);
        assert_eq!(body, 820.0 - 36.0 - 27.0 - 34.0 - 28.0);
        let rows = editor_rows(body);
        assert_eq!(rows.full, 31);
        assert_eq!(rows.render, 32 + OVERSCAN_ROWS);
        assert!(rows.render >= rows.full);
    }

    #[test]
    fn editor_rows_respect_minimum_and_exact_fit() {
        assert_eq!(editor_rows(0.0).full, MIN_EDITOR_ROWS);
        assert_eq!(editor_rows(-50.0).render, MIN_EDITOR_ROWS + OVERSCAN_ROWS);
        let exact = editor_rows(EDITOR_LINE_HEIGHT * 20.0);
        assert_eq!(exact.full, 20);
        assert_eq!(exact.render, 20 + OVERSCAN_ROWS);
    }

    #[test]
    fn find_bar_and_terminal_shrink_body() {
        let col = right_column_height(820.0);
        assert_eq!(
            editor_body_height(col, 200.0, true),
            col - 200.0 - TAB_STRIP_H - BREADCRUMB_H - FIND_BAR_H
        );
        assert_eq!(editor_body_height(10.0, 500.0, true), 0.0);
    }

    #[test]
    fn pointer_and_caret_columns_round_trip() {
        let origin = code_origin_x(240.0, 49.5);
        assert_eq!(origin, 294.5);
        let x = origin + visual_col_x(7, 9.0) - 18.0;
        assert_eq!(pointer_visual_col(x, origin, 18.0, 9.0), 7.0);
        assert_eq!(pointer_visual_col(0.0, origin, 0.0, 9.0), 0.0);
        assert_eq!(pointer_visual_col(500.0, origin, 0.0, 0.0), 0.0);
    }

    #[test]
    fn code_view_width_has_floor() {
        assert_eq!(code_view_width(1280.0, 240.0, 49.5), 1280.0 - 294.5);
        assert_eq!(code_view_width(200.0, 240.0, 49.5), MIN_CODE_VIEW_W);
    }

    #[test]
    fn reveal_line_scrolls_minimally() {
        assert_eq!(reveal_line(5, 10, 20), 5);
        assert_eq!(reveal_line(15, 10, 20), 10);
        assert_eq!(reveal_line(30, 10, 20), 12);
        assert_eq!(reveal_line(0, 0, 0), 0);
    }

    #[test]
    fn reveal_x_keeps_caret_in_view() {
        assert_eq!(reveal_x(100.0, 0.0, 500.0), 0.0);
        assert_eq!(reveal_x(10.0, 50.0, 500.0), 0.0);
        assert_eq!(reveal_x(700.0, 0.0, 500.0), 248.0);
    }

    #[test]
    fn terminal_grid_and_hit_test_agree() {
        let (cols, rows) = terminal_grid_size(
            2.0 * TERM_PAD_X + 80.0 * 9.0,
            2.0 * TERM_PAD_Y + 24.0 * TERM_LINE_HEIGHT,
            9.0,
        );
        assert_eq!((cols, rows), (80, 24));
        assert_eq!(
            terminal_grid_size(0.0, 0.0, 9.0),
            (MIN_TERM_COLS, MIN_TERM_ROWS)
        );
        let (x, y) = terminal_cell_origin(12, 3, 9.0);
        assert_eq!(terminal_cell_at(x + 1.0, y + 1.0, 9.0), (12, 3));
        assert_eq!(terminal_cell_at(0.0, 0.0, 9.0), (0, 0));
    }

    #[test]
    fn code_body_top_accounts_for_preview_bar() {
        assert_eq!(code_body_top(false), TOP_BAR_H + TAB_STRIP_H + BREADCRUMB_H);
        assert_eq!(code_body_top(true), code_body_top(false) + PREVIEW_BAR_H);
    }

    #[test]
    fn drag_autoscroll_speeds_up_past_the_edges() {
        let (top, bottom) = (100.0, 500.0);
        assert_eq!(drag_autoscroll_rows(300.0, top, bottom), 0);
        assert_eq!(drag_autoscroll_rows(99.0, top, bottom), -1);
        assert_eq!(drag_autoscroll_rows(500.0, top, bottom), 1);
        assert_eq!(
            drag_autoscroll_rows(500.0 + EDITOR_LINE_HEIGHT * 2.5, top, bottom),
            3
        );
        assert_eq!(
            drag_autoscroll_rows(-10_000.0, top, bottom),
            -MAX_DRAG_SCROLL_ROWS
        );
    }

    #[test]
    fn pointer_line_clamps_to_viewport_and_document() {
        let (top, bottom) = (100.0, 100.0 + EDITOR_LINE_HEIGHT * 10.0);
        assert_eq!(pointer_line(100.0, top, bottom, 0, 50), 0);
        assert_eq!(
            pointer_line(100.0 + EDITOR_LINE_HEIGHT * 3.5, top, bottom, 20, 50),
            23
        );
        assert_eq!(pointer_line(0.0, top, bottom, 20, 50), 20);
        assert_eq!(pointer_line(10_000.0, top, bottom, 20, 50), 29);
        assert_eq!(pointer_line(10_000.0, top, bottom, 45, 50), 49);
        assert_eq!(pointer_line(10_000.0, top, bottom, 0, 0), 0);
    }

    #[test]
    fn measured_metrics_fall_back_on_bad_values() {
        let m = GlyphMetrics::measured(Some(9.03), None, Some(f32::NAN));
        assert_eq!(m.code_advance, 9.03);
        assert_eq!(m.gutter_digit, FALLBACK_GUTTER_DIGIT);
        assert_eq!(m.terminal_advance, FALLBACK_TERMINAL_ADVANCE);
        assert_eq!(
            GlyphMetrics::measured(Some(0.0), Some(-1.0), None),
            GlyphMetrics::default()
        );
    }
}
