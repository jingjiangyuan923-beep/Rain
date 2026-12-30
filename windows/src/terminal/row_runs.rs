//! Splits a terminal row into fixed-width runs so every glyph lands on its grid column.
//!
//! Free text layout uses each font's natural advance; CJK glyphs that fall back to another font
//! are rarely exactly two columns wide, which shifts everything after them. The renderer gives
//! each run a box of `cols * advance` and draws every wide character in its own 2-column box.

use crate::terminal::session::RenderCell;

#[derive(Debug, Clone, PartialEq)]
pub struct CellRun<S> {
    pub style: S,
    pub start_col: usize,
    /// Grid columns covered by this run.
    pub cols: usize,
    pub text: String,
    /// A single double-width character occupying two columns.
    pub wide: bool,
}

/// Group consecutive narrow cells of equal style; each wide character becomes its own run.
/// `style_of` receives the column index so the caller can invert the cursor cell.
pub fn split_row<S: PartialEq + Copy>(
    cells: &[RenderCell],
    mut style_of: impl FnMut(usize, &RenderCell) -> S,
) -> Vec<CellRun<S>> {
    let mut runs: Vec<CellRun<S>> = Vec::new();
    for (col, cell) in cells.iter().enumerate() {
        if cell.wide_spacer {
            continue;
        }
        let style = style_of(col, cell);
        let wide = cells.get(col + 1).is_some_and(|next| next.wide_spacer);
        if !wide {
            if let Some(last) = runs.last_mut() {
                if !last.wide && last.style == style && last.start_col + last.cols == col {
                    last.text.push(cell.ch);
                    last.cols += 1;
                    continue;
                }
            }
        }
        runs.push(CellRun {
            style,
            start_col: col,
            cols: if wide { 2 } else { 1 },
            text: cell.ch.to_string(),
            wide,
        });
    }
    runs
}

/// Drop trailing spaces that draw nothing, saving shaping work. Wide runs are kept.
pub fn trim_trailing_blanks<S>(runs: &mut Vec<CellRun<S>>, invisible: impl Fn(&S) -> bool) {
    while let Some(last) = runs.last_mut() {
        if last.wide || !invisible(&last.style) {
            return;
        }
        let trimmed = last.text.trim_end_matches(' ');
        let kept = trimmed.chars().count();
        if kept == 0 {
            runs.pop();
            continue;
        }
        let byte_len = trimmed.len();
        last.text.truncate(byte_len);
        last.cols = kept;
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(ch: char, fg: u32) -> RenderCell {
        RenderCell {
            ch,
            fg,
            bg: None,
            bold: false,
            italic: false,
            underline: false,
            strikeout: false,
            wide_spacer: false,
        }
    }

    fn spacer() -> RenderCell {
        RenderCell {
            ch: ' ',
            wide_spacer: true,
            ..cell(' ', 0)
        }
    }

    fn row(text: &str) -> Vec<RenderCell> {
        let mut cells = Vec::new();
        for ch in text.chars() {
            if ch == '_' {
                cells.push(spacer());
            } else {
                cells.push(cell(ch, 1));
            }
        }
        cells
    }

    #[test]
    fn merges_narrow_cells_of_equal_style() {
        let runs = split_row(&row("ls -la"), |_, c| c.fg);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "ls -la");
        assert_eq!((runs[0].start_col, runs[0].cols), (0, 6));
    }

    #[test]
    fn wide_chars_get_their_own_two_column_runs() {
        let runs = split_row(&row("a中_文_b"), |_, c| c.fg);
        let spans: Vec<_> = runs
            .iter()
            .map(|r| (r.text.as_str(), r.start_col, r.cols, r.wide))
            .collect();
        assert_eq!(
            spans,
            vec![
                ("a", 0, 1, false),
                ("中", 1, 2, true),
                ("文", 3, 2, true),
                ("b", 5, 1, false)
            ]
        );
        let total: usize = runs.iter().map(|r| r.cols).sum();
        assert_eq!(total, 6);
    }

    #[test]
    fn style_changes_split_runs_and_cursor_can_be_inverted() {
        let runs = split_row(&row("abcd"), |col, _| col == 2);
        let texts: Vec<_> = runs
            .iter()
            .map(|r| (r.text.as_str(), r.start_col))
            .collect();
        assert_eq!(texts, vec![("ab", 0), ("c", 2), ("d", 3)]);
    }

    #[test]
    fn trims_only_invisible_trailing_blanks() {
        let mut runs = split_row(&row("ok   "), |_, _| 0u8);
        trim_trailing_blanks(&mut runs, |_| true);
        assert_eq!((runs[0].text.as_str(), runs[0].cols), ("ok", 2));

        let mut blank = split_row(&row("    "), |_, _| 0u8);
        trim_trailing_blanks(&mut blank, |_| true);
        assert!(blank.is_empty());

        let mut kept = split_row(&row("ok  "), |_, _| 0u8);
        trim_trailing_blanks(&mut kept, |_| false);
        assert_eq!(kept[0].cols, 4);
    }

    #[test]
    fn trailing_wide_char_is_never_trimmed() {
        let mut runs = split_row(&row("x中_"), |_, c| c.ch == ' ');
        trim_trailing_blanks(&mut runs, |s| *s);
        assert_eq!(runs.last().map(|r| r.wide), Some(true));
    }
}
