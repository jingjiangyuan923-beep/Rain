//! Terminal text selection in viewport cell coordinates and the text it copies.

use crate::terminal::session::RenderCell;

/// A cell position in the visible viewport. Ordering is reading order (row, then column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GridPoint {
    pub row: usize,
    pub col: usize,
}

/// A drag selection from `anchor` (mouse-down cell) to `head` (current cell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSelection {
    pub anchor: GridPoint,
    pub head: GridPoint,
}

impl TermSelection {
    pub fn at(point: GridPoint) -> Self {
        Self {
            anchor: point,
            head: point,
        }
    }

    /// A click without a drag selects nothing.
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// `(start, end)` in reading order.
    pub fn bounds(&self) -> (GridPoint, GridPoint) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    /// Whether a cell is selected; both end cells count once the selection is non-empty.
    pub fn contains(&self, row: usize, col: usize) -> bool {
        if self.is_empty() {
            return false;
        }
        let (start, end) = self.bounds();
        let p = GridPoint { row, col };
        start <= p && p <= end
    }

    /// Selected text, one line per row, with wide-character spacers skipped and trailing
    /// blanks trimmed from every line.
    pub fn text(&self, lines: &[Vec<RenderCell>]) -> String {
        if self.is_empty() || lines.is_empty() {
            return String::new();
        }
        let (start, end) = self.bounds();
        let last_row = end.row.min(lines.len() - 1);
        let mut out = Vec::new();
        for (row, cells) in lines.iter().enumerate().take(last_row + 1).skip(start.row) {
            let mut from = if row == start.row { start.col } else { 0 };
            // Starting on the right half of a wide character still copies that character.
            if from > 0 && cells.get(from).is_some_and(|c| c.wide_spacer) {
                from -= 1;
            }
            let to = if row == end.row {
                (end.col + 1).min(cells.len())
            } else {
                cells.len()
            };
            let line: String = cells
                .iter()
                .take(to)
                .skip(from)
                .filter(|c| !c.wide_spacer)
                .map(|c| c.ch)
                .collect();
            out.push(line.trim_end_matches(' ').to_string());
        }
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> Vec<RenderCell> {
        text.chars()
            .map(|ch| RenderCell {
                ch: if ch == '_' { ' ' } else { ch },
                fg: 0,
                bg: None,
                bold: false,
                italic: false,
                underline: false,
                strikeout: false,
                wide_spacer: ch == '_',
            })
            .collect()
    }

    fn p(row: usize, col: usize) -> GridPoint {
        GridPoint { row, col }
    }

    #[test]
    fn click_without_drag_selects_nothing() {
        let sel = TermSelection::at(p(1, 3));
        assert!(sel.is_empty());
        assert!(!sel.contains(1, 3));
        assert_eq!(sel.text(&[row("abc")]), "");
    }

    #[test]
    fn backwards_drag_is_normalized() {
        let sel = TermSelection {
            anchor: p(2, 1),
            head: p(0, 4),
        };
        assert_eq!(sel.bounds(), (p(0, 4), p(2, 1)));
        assert!(sel.contains(1, 0));
        assert!(sel.contains(0, 4) && sel.contains(2, 1));
        assert!(!sel.contains(0, 3) && !sel.contains(2, 2));
    }

    #[test]
    fn text_spans_rows_and_trims_trailing_blanks() {
        let lines = [row("$ echo hi   "), row("hi          "), row("$ ls")];
        let sel = TermSelection {
            anchor: p(0, 2),
            head: p(2, 1),
        };
        assert_eq!(sel.text(&lines), "echo hi\nhi\n$");
    }

    #[test]
    fn wide_characters_copy_once() {
        let lines = [row("a中_文_b")];
        let whole = TermSelection {
            anchor: p(0, 0),
            head: p(0, 5),
        };
        assert_eq!(whole.text(&lines), "a中文b");
        let from_spacer = TermSelection {
            anchor: p(0, 2),
            head: p(0, 4),
        };
        assert_eq!(from_spacer.text(&lines), "中文");
    }

    #[test]
    fn rows_past_the_snapshot_are_ignored() {
        let sel = TermSelection {
            anchor: p(0, 0),
            head: p(9, 9),
        };
        assert_eq!(sel.text(&[row("only")]), "only");
    }
}
