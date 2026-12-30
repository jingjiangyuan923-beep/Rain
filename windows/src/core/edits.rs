//! Byte-offset edit deltas and range remapping, shared by in-file find matches and syntax
//! highlight spans so both follow edits without a full rescan or reparse.

use std::ops::Range;

/// One text replacement in byte offsets of the text before the edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditDelta {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
}

impl EditDelta {
    /// Map `range` from the text before this edit to the text after it.
    ///
    /// Ranges the edit cuts into are dropped. With `grow`, a range that contains the edit, or
    /// ends exactly where text is inserted, stretches over the new text instead, so typed
    /// characters keep the color of the token they extend until the next parse.
    pub fn map(self, range: Range<usize>, grow: bool) -> Option<Range<usize>> {
        let old_end = self.start + self.removed;
        if range.end <= self.start {
            if grow && self.removed == 0 && range.end == self.start && !range.is_empty() {
                return Some(range.start..range.end + self.inserted);
            }
            return Some(range);
        }
        if range.start >= old_end {
            let shift = |p: usize| p - self.removed + self.inserted;
            return Some(shift(range.start)..shift(range.end));
        }
        if grow && range.start <= self.start && old_end <= range.end {
            let end = range.end - self.removed + self.inserted;
            return (range.start < end).then_some(range.start..end);
        }
        None
    }
}

/// Map every item's range through `edits` (oldest first), dropping items an edit cuts into.
pub fn remap<T>(
    items: &mut Vec<T>,
    edits: &[EditDelta],
    grow: bool,
    mut range_of: impl FnMut(&mut T) -> &mut Range<usize>,
) {
    for edit in edits {
        items.retain_mut(|item| {
            let range = range_of(item);
            match edit.map(range.clone(), grow) {
                Some(next) => {
                    *range = next;
                    true
                }
                None => false,
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn edit(start: usize, removed: usize, inserted: usize) -> EditDelta {
        EditDelta {
            start,
            removed,
            inserted,
        }
    }

    #[test]
    fn ranges_before_and_after_the_edit_keep_or_shift() {
        let e = edit(10, 2, 5);
        assert_eq!(e.map(0..4, false), Some(0..4));
        assert_eq!(e.map(4..10, false), Some(4..10));
        assert_eq!(e.map(12..15, false), Some(15..18));
        assert_eq!(edit(3, 0, 2).map(3..5, false), Some(5..7));
    }

    #[test]
    fn overlapped_ranges_drop_unless_growing_around_the_edit() {
        assert_eq!(edit(5, 3, 0).map(4..6, false), None);
        assert_eq!(edit(5, 1, 1).map(2..9, false), None);
        assert_eq!(edit(5, 1, 1).map(2..9, true), Some(2..9));
        assert_eq!(edit(5, 3, 0).map(4..6, true), None);
        assert_eq!(edit(2, 4, 0).map(2..6, true), None);
    }

    #[test]
    fn typing_at_a_token_end_extends_its_color() {
        assert_eq!(edit(6, 0, 1).map(2..6, true), Some(2..7));
        assert_eq!(edit(6, 0, 1).map(2..6, false), Some(2..6));
        assert_eq!(edit(6, 1, 1).map(2..6, true), Some(2..6));
    }

    #[test]
    fn remap_applies_edits_in_order() {
        let mut spans = vec![0..3, 4..8, 10..12];
        remap(&mut spans, &[edit(0, 0, 2), edit(7, 2, 0)], false, |r| r);
        assert_eq!(spans, vec![2..5, 10..12]);
    }
}
