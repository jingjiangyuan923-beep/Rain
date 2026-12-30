//! UTF-8 Rope text buffer with O(1) snapshots for background Tree-sitter parsing,
//! undo/redo stack, cursor/selection handling, and in-file literal find/replace.

use crate::core::edits::EditDelta;
use crate::core::search::find_literal_ranges;
use ropey::Rope;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::AtomicBool;
use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone)]
struct UndoEntry {
    start_byte: usize,
    removed: String,
    inserted: String,
    prev_cursor: usize,
    next_cursor: usize,
}

#[derive(Debug, Clone)]
pub struct TextBuffer {
    rope: Rope,
    pub cursor: usize,
    pub anchor: usize,
    undo: VecDeque<UndoEntry>,
    redo: Vec<UndoEntry>,
    pub version: u64,
    /// Recent edits with the version each produced, oldest first (see [`Self::edits_since`]).
    edit_log: VecDeque<(u64, EditDelta)>,
}

/// Edits kept for remapping highlights and find matches; older consumers fall back to a rescan.
const EDIT_LOG_CAP: usize = 512;

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new("")
    }
}

impl TextBuffer {
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            cursor: 0,
            anchor: 0,
            undo: VecDeque::new(),
            redo: Vec::new(),
            version: 0,
            edit_log: VecDeque::new(),
        }
    }

    /// Zero-allocation content equality check against a flat `&str` slice.
    pub fn equals_str(&self, other: &str) -> bool {
        if self.rope.len_bytes() != other.len() {
            return false;
        }
        let mut offset = 0usize;
        let other_bytes = other.as_bytes();
        for chunk in self.rope.chunks() {
            let next = offset + chunk.len();
            if &other_bytes[offset..next] != chunk.as_bytes() {
                return false;
            }
            offset = next;
        }
        true
    }

    /// O(1) copy-on-write clone of the underlying rope for lock-free background tasks.
    pub fn snapshot(&self) -> Rope {
        self.rope.clone()
    }

    pub fn to_string_full(&self) -> String {
        self.rope.to_string()
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines().max(1)
    }

    pub fn line_text(&self, line_idx: usize) -> String {
        if line_idx >= self.rope.len_lines() {
            return String::new();
        }
        let s = self.rope.line(line_idx).to_string();
        s.trim_end_matches(&['\r', '\n'][..]).to_string()
    }

    pub fn line_byte_range(&self, line_idx: usize) -> Range<usize> {
        if line_idx >= self.rope.len_lines() {
            let end = self.rope.len_bytes();
            return end..end;
        }
        let start = self.rope.line_to_byte(line_idx);
        let end = if line_idx + 1 < self.rope.len_lines() {
            self.rope.line_to_byte(line_idx + 1)
        } else {
            self.rope.len_bytes()
        };
        start..end
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        let clamped = self.clamp_to_char_boundary(self.cursor);
        let line = self.rope.byte_to_line(clamped);
        let line_start = self.rope.line_to_byte(line);
        let col = self.rope.byte_slice(line_start..clamped).len_chars();
        (line + 1, col + 1)
    }

    pub fn selection_range(&self) -> Range<usize> {
        let a = self.clamp_to_char_boundary(self.anchor);
        let b = self.clamp_to_char_boundary(self.cursor);
        a.min(b)..a.max(b)
    }

    pub fn selected_text(&self) -> String {
        let r = self.selection_range();
        if r.is_empty() {
            String::new()
        } else {
            self.rope.byte_slice(r).to_string()
        }
    }

    pub fn set_cursor(&mut self, byte_pos: usize, extend_selection: bool) {
        let pos = self.clamp_to_char_boundary(byte_pos);
        self.cursor = pos;
        if !extend_selection {
            self.anchor = pos;
        }
    }

    pub fn select_range(&mut self, range: Range<usize>) {
        self.anchor = self.clamp_to_char_boundary(range.start);
        self.cursor = self.clamp_to_char_boundary(range.end);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.rope.len_bytes();
    }

    /// Bump the version for an edit and remember it for [`Self::edits_since`].
    fn record_edit(&mut self, start: usize, removed: usize, inserted: usize) {
        self.version += 1;
        self.edit_log.push_back((
            self.version,
            EditDelta {
                start,
                removed,
                inserted,
            },
        ));
        if self.edit_log.len() > EDIT_LOG_CAP {
            self.edit_log.pop_front();
        }
    }

    /// Edits that turn the text at `version` into the current text, oldest first, or `None`
    /// when the log no longer reaches back that far (or `version` is from another buffer).
    pub fn edits_since(&self, version: u64) -> Option<Vec<EditDelta>> {
        if version == self.version {
            return Some(Vec::new());
        }
        if version > self.version {
            return None;
        }
        let oldest = self.edit_log.front()?.0;
        if oldest > version + 1 {
            return None;
        }
        Some(
            self.edit_log
                .iter()
                .filter(|(v, _)| *v > version)
                .map(|(_, e)| *e)
                .collect(),
        )
    }

    /// Find matches after one edit without a full rescan: shift the old matches, then search
    /// only the text around the edit. `matches` must be the complete result before `edit`.
    pub fn refind_after_edit(
        &self,
        matches: Vec<Range<usize>>,
        edit: EditDelta,
        query: &str,
        case_sensitive: bool,
    ) -> Vec<Range<usize>> {
        if query.is_empty() {
            return Vec::new();
        }
        // Case folding can change byte lengths, so leave generous room on both sides.
        let margin = query.len() * 4 + 4;
        let lo = self.clamp_to_char_boundary(edit.start.saturating_sub(margin));
        let hi = self.clamp_to_char_boundary(edit.start + edit.inserted + margin);
        let mut out: Vec<Range<usize>> = matches
            .into_iter()
            .filter_map(|r| edit.map(r, false))
            .filter(|r| r.start < lo || r.end > hi)
            .collect();
        let window = self.rope.byte_slice(lo..hi).to_string();
        let cancel = AtomicBool::new(false);
        out.extend(
            find_literal_ranges(&window, query, case_sensitive, usize::MAX, &cancel)
                .into_iter()
                .map(|r| r.start + lo..r.end + lo),
        );
        out.sort_by_key(|r| r.start);
        out.dedup_by(|next, prev| next.start < prev.end);
        out
    }

    pub fn clamp_to_char_boundary(&self, pos: usize) -> usize {
        let clamped = pos.min(self.rope.len_bytes());
        let char_idx = self.rope.byte_to_char(clamped);
        self.rope.char_to_byte(char_idx)
    }

    pub fn replace_selection(&mut self, text: &str) {
        let range = self.selection_range();
        self.replace_byte_range(range, text);
    }

    pub fn replace_byte_range(&mut self, range: Range<usize>, inserted: &str) {
        let start = self.clamp_to_char_boundary(range.start);
        let end = self.clamp_to_char_boundary(range.end).max(start);
        if start == end && inserted.is_empty() {
            // Nothing changes: keep the version so the document is not marked dirty.
            return;
        }
        let prev_cursor = self.cursor;
        let removed = self.rope.byte_slice(start..end).to_string();

        let start_char = self.rope.byte_to_char(start);
        let end_char = self.rope.byte_to_char(end);
        if start_char < end_char {
            self.rope.remove(start_char..end_char);
        }
        if !inserted.is_empty() {
            self.rope.insert(start_char, inserted);
        }
        let next_cursor = start + inserted.len();
        self.cursor = next_cursor;
        self.anchor = next_cursor;
        self.record_edit(start, end - start, inserted.len());
        self.redo.clear();

        // Coalesce consecutive single-character word insertions on the same line so Ctrl+Z
        // undoes typed words smoothly instead of one letter at a time.
        let can_coalesce = removed.is_empty()
            && inserted.chars().count() == 1
            && !inserted.contains('\n')
            && !inserted.contains('\r')
            && self
                .undo
                .back()
                .map(|last| {
                    last.removed.is_empty()
                        && !last.inserted.is_empty()
                        && last.inserted.len() < 64
                        && last.start_byte + last.inserted.len() == start
                        && last.next_cursor == prev_cursor
                        && {
                            let prev_ch = last.inserted.chars().last().unwrap_or(' ');
                            let next_ch = inserted.chars().next().unwrap_or(' ');
                            let is_word = |c: char| c.is_alphanumeric() || c == '_';
                            is_word(prev_ch) && is_word(next_ch)
                        }
                })
                .unwrap_or(false);

        if can_coalesce {
            if let Some(last) = self.undo.back_mut() {
                last.inserted.push_str(inserted);
                last.next_cursor = next_cursor;
                return;
            }
        }

        self.undo.push_back(UndoEntry {
            start_byte: start,
            removed,
            inserted: inserted.to_string(),
            prev_cursor,
            next_cursor,
        });
        if self.undo.len() > 2000 {
            self.undo.pop_front();
        }
    }

    pub fn backspace(&mut self) {
        let sel = self.selection_range();
        if !sel.is_empty() {
            self.replace_byte_range(sel, "");
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let cur_char = self.rope.byte_to_char(self.cursor);
        if cur_char > 0 {
            let prev_byte = self.rope.char_to_byte(cur_char - 1);
            self.replace_byte_range(prev_byte..self.cursor, "");
        }
    }

    pub fn delete_forward(&mut self) {
        let sel = self.selection_range();
        if !sel.is_empty() {
            self.replace_byte_range(sel, "");
            return;
        }
        let cur_char = self.rope.byte_to_char(self.cursor);
        if cur_char < self.rope.len_chars() {
            let next_byte = self.rope.char_to_byte(cur_char + 1);
            self.replace_byte_range(self.cursor..next_byte, "");
        }
    }

    fn word_boundary_left_byte(&self, byte_pos: usize) -> usize {
        let mut idx = self
            .rope
            .byte_to_char(self.clamp_to_char_boundary(byte_pos));
        if idx == 0 {
            return 0;
        }
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        // Skip whitespace before the word (stop on newline after stepping past it once).
        let prev = self.rope.char(idx - 1);
        if prev == '\n' {
            return self.rope.char_to_byte(idx - 1);
        }
        while idx > 0 {
            let c = self.rope.char(idx - 1);
            if c == '\n' || !c.is_whitespace() {
                break;
            }
            idx -= 1;
        }
        if idx > 0 {
            let target_word = is_word(self.rope.char(idx - 1));
            while idx > 0 {
                let c = self.rope.char(idx - 1);
                if c == '\n' || c.is_whitespace() || is_word(c) != target_word {
                    break;
                }
                idx -= 1;
            }
        }
        self.rope.char_to_byte(idx)
    }

    fn word_boundary_right_byte(&self, byte_pos: usize) -> usize {
        let total = self.rope.len_chars();
        let mut idx = self
            .rope
            .byte_to_char(self.clamp_to_char_boundary(byte_pos));
        if idx >= total {
            return self.rope.len_bytes();
        }
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let first = self.rope.char(idx);
        if first == '\n' {
            return self.rope.char_to_byte(idx + 1);
        }
        if first.is_whitespace() {
            while idx < total {
                let c = self.rope.char(idx);
                if c == '\n' || !c.is_whitespace() {
                    break;
                }
                idx += 1;
            }
        } else {
            let target_word = is_word(first);
            while idx < total {
                let c = self.rope.char(idx);
                if c == '\n' || c.is_whitespace() || is_word(c) != target_word {
                    break;
                }
                idx += 1;
            }
            while idx < total {
                let c = self.rope.char(idx);
                if c == '\n' || !c.is_whitespace() {
                    break;
                }
                idx += 1;
            }
        }
        self.rope.char_to_byte(idx)
    }

    pub fn move_word_left(&mut self, extend: bool) {
        let next = self.word_boundary_left_byte(self.cursor);
        self.set_cursor(next, extend);
    }

    pub fn move_word_right(&mut self, extend: bool) {
        let next = self.word_boundary_right_byte(self.cursor);
        self.set_cursor(next, extend);
    }

    pub fn backspace_word(&mut self) {
        let sel = self.selection_range();
        if !sel.is_empty() {
            self.replace_byte_range(sel, "");
            return;
        }
        let target = self.word_boundary_left_byte(self.cursor);
        if target < self.cursor {
            self.replace_byte_range(target..self.cursor, "");
        }
    }

    pub fn delete_word(&mut self) {
        let sel = self.selection_range();
        if !sel.is_empty() {
            self.replace_byte_range(sel, "");
            return;
        }
        let target = self.word_boundary_right_byte(self.cursor);
        if target > self.cursor {
            self.replace_byte_range(self.cursor..target, "");
        }
    }

    /// Tab indent: inserts 4 spaces for empty/single-line cursor, or indents all selected lines.
    pub fn indent_selection(&mut self) {
        let sel = self.selection_range();
        let start_line = self.rope.byte_to_line(sel.start);
        let end_line = if sel.is_empty() {
            start_line
        } else {
            let end_adj = if sel.end > sel.start && self.rope.byte(sel.end - 1) == b'\n' {
                sel.end - 1
            } else {
                sel.end
            };
            self.rope.byte_to_line(end_adj)
        };
        if sel.is_empty() || start_line == end_line {
            self.replace_selection("    ");
            return;
        }
        let block_start = self.rope.line_to_byte(start_line);
        let block_end = if end_line + 1 < self.rope.len_lines() {
            self.rope.line_to_byte(end_line + 1)
        } else {
            self.rope.len_bytes()
        };
        let block = self.rope.byte_slice(block_start..block_end).to_string();
        let mut indented = String::with_capacity(block.len() + (end_line - start_line + 1) * 4);
        for part in block.split_inclusive('\n') {
            indented.push_str("    ");
            indented.push_str(part);
        }
        let new_len = indented.len();
        self.replace_byte_range(block_start..block_end, &indented);
        self.anchor = block_start;
        self.cursor = block_start + new_len;
    }

    /// Shift+Tab unindent: removes up to 4 leading spaces or 1 tab from each touched line.
    pub fn unindent_selection(&mut self) {
        let sel = self.selection_range();
        let start_line = self.rope.byte_to_line(sel.start);
        let end_line = if sel.is_empty() {
            start_line
        } else {
            let end_adj = if sel.end > sel.start && self.rope.byte(sel.end - 1) == b'\n' {
                sel.end - 1
            } else {
                sel.end
            };
            self.rope.byte_to_line(end_adj)
        };
        let block_start = self.rope.line_to_byte(start_line);
        let block_end = if end_line + 1 < self.rope.len_lines() {
            self.rope.line_to_byte(end_line + 1)
        } else {
            self.rope.len_bytes()
        };
        let block = self.rope.byte_slice(block_start..block_end).to_string();
        let mut out = String::with_capacity(block.len());
        let mut removed_any = false;
        let mut first_removed = 0usize;
        for (i, part) in block.split_inclusive('\n').enumerate() {
            let strip = if part.starts_with('\t') {
                1
            } else {
                part.bytes().take(4).take_while(|&b| b == b' ').count()
            };
            if strip > 0 {
                removed_any = true;
            }
            if i == 0 {
                first_removed = strip;
            }
            out.push_str(&part[strip..]);
        }
        if !removed_any {
            return;
        }
        let was_empty = sel.is_empty();
        let prev_cursor = self.cursor;
        let new_len = out.len();
        self.replace_byte_range(block_start..block_end, &out);
        if was_empty {
            let target = prev_cursor.saturating_sub(first_removed).max(block_start);
            self.set_cursor(target, false);
        } else {
            self.anchor = block_start;
            self.cursor = block_start + new_len;
        }
    }

    pub fn select_line_at(&mut self, line_1based: usize) {
        let line_idx = line_1based
            .saturating_sub(1)
            .min(self.len_lines().saturating_sub(1));
        let range = self.line_byte_range(line_idx);
        self.anchor = range.start;
        self.cursor = range.end;
    }

    /// Map a horizontal click position (in visual monospace column units, where CJK wide chars = 2)
    /// onto the exact UTF-8 byte offset on `line_idx`.
    pub fn byte_offset_for_visual_col(&self, line_idx: usize, target_visual_col: f32) -> usize {
        let line_idx = line_idx.min(self.len_lines().saturating_sub(1));
        let line_start = self.rope.line_to_byte(line_idx);
        let text = self.line_text(line_idx);
        let mut visual = 0.0f32;
        for (byte_rel, ch) in text.char_indices() {
            let w = if ch == '\t' {
                4.0
            } else {
                UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as f32
            };
            if target_visual_col < visual + w * 0.5 {
                return line_start + byte_rel;
            }
            visual += w;
        }
        line_start + text.len()
    }

    /// Visual column width (CJK = 2, tab = 4, ASCII = 1) from start of cursor's line to cursor.
    pub fn cursor_visual_col(&self) -> usize {
        let clamped = self.clamp_to_char_boundary(self.cursor);
        let line_idx = self.rope.byte_to_line(clamped);
        let line_start = self.rope.line_to_byte(line_idx);
        let prefix = self.rope.byte_slice(line_start..clamped);
        prefix
            .chars()
            .map(|ch| {
                if ch == '\t' {
                    4
                } else {
                    UnicodeWidthChar::width(ch).unwrap_or(1).max(1)
                }
            })
            .sum()
    }

    pub fn move_left(&mut self, extend: bool) {
        let sel = self.selection_range();
        if !extend && !sel.is_empty() {
            self.set_cursor(sel.start, false);
            return;
        }
        let cur_char = self.rope.byte_to_char(self.cursor);
        if cur_char > 0 {
            let next = self.rope.char_to_byte(cur_char - 1);
            self.set_cursor(next, extend);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        let sel = self.selection_range();
        if !extend && !sel.is_empty() {
            self.set_cursor(sel.end, false);
            return;
        }
        let cur_char = self.rope.byte_to_char(self.cursor);
        if cur_char < self.rope.len_chars() {
            let next = self.rope.char_to_byte(cur_char + 1);
            self.set_cursor(next, extend);
        }
    }

    pub fn move_up(&mut self, extend: bool) {
        let (line, col) = self.cursor_line_col();
        if line <= 1 {
            self.set_cursor(0, extend);
            return;
        }
        self.move_to_line_col(line - 1, col, extend);
    }

    pub fn move_down(&mut self, extend: bool) {
        let (line, col) = self.cursor_line_col();
        if line >= self.len_lines() {
            self.set_cursor(self.len_bytes(), extend);
            return;
        }
        self.move_to_line_col(line + 1, col, extend);
    }

    pub fn move_to_line_col(&mut self, line_1based: usize, col_1based: usize, extend: bool) {
        let line_idx = line_1based
            .saturating_sub(1)
            .min(self.len_lines().saturating_sub(1));
        let line_start_char = self.rope.line_to_char(line_idx);
        let line_len_chars = self.line_text(line_idx).chars().count();
        let target_char = line_start_char + col_1based.saturating_sub(1).min(line_len_chars);
        let target_byte = self.rope.char_to_byte(target_char);
        self.set_cursor(target_byte, extend);
    }

    pub fn select_word_at_line_col(&mut self, line_1based: usize, col_1based: usize) {
        let line_idx = line_1based
            .saturating_sub(1)
            .min(self.len_lines().saturating_sub(1));
        let line_start_char = self.rope.line_to_char(line_idx);
        let text = self.line_text(line_idx);
        let chars: Vec<char> = text.chars().collect();
        if chars.is_empty() {
            self.move_to_line_col(line_1based, 1, false);
            return;
        }
        let idx = col_1based
            .saturating_sub(1)
            .min(chars.len().saturating_sub(1));
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let target_is_word = is_word(chars[idx]);
        let mut start = idx;
        while start > 0
            && is_word(chars[start - 1]) == target_is_word
            && !chars[start - 1].is_whitespace()
        {
            start -= 1;
        }
        let mut end = idx + 1;
        while end < chars.len()
            && is_word(chars[end]) == target_is_word
            && !chars[end].is_whitespace()
        {
            end += 1;
        }
        let start_byte = self.rope.char_to_byte(line_start_char + start);
        let end_byte = self.rope.char_to_byte(line_start_char + end);
        self.anchor = start_byte;
        self.cursor = end_byte;
    }

    pub fn move_line_start(&mut self, extend: bool) {
        let (line, _) = self.cursor_line_col();
        let start = self.rope.line_to_byte(line - 1);
        self.set_cursor(start, extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let (line, _) = self.cursor_line_col();
        let start = self.rope.line_to_byte(line - 1);
        let text_len = self.line_text(line - 1).len();
        self.set_cursor(start + text_len, extend);
    }

    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo.pop_back() else {
            return false;
        };
        let start_char = self.rope.byte_to_char(entry.start_byte);
        let end_char = self
            .rope
            .byte_to_char(entry.start_byte + entry.inserted.len());
        if start_char < end_char {
            self.rope.remove(start_char..end_char);
        }
        if !entry.removed.is_empty() {
            self.rope.insert(start_char, &entry.removed);
        }
        self.cursor = entry.prev_cursor.min(self.rope.len_bytes());
        self.anchor = self.cursor;
        self.record_edit(entry.start_byte, entry.inserted.len(), entry.removed.len());
        self.redo.push(entry);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.redo.pop() else {
            return false;
        };
        let start_char = self.rope.byte_to_char(entry.start_byte);
        let end_char = self
            .rope
            .byte_to_char(entry.start_byte + entry.removed.len());
        if start_char < end_char {
            self.rope.remove(start_char..end_char);
        }
        if !entry.inserted.is_empty() {
            self.rope.insert(start_char, &entry.inserted);
        }
        self.cursor = entry.next_cursor.min(self.rope.len_bytes());
        self.anchor = self.cursor;
        self.record_edit(entry.start_byte, entry.removed.len(), entry.inserted.len());
        self.undo.push_back(entry);
        true
    }

    pub fn find_all(&self, query: &str, case_sensitive: bool) -> Vec<Range<usize>> {
        if query.is_empty() {
            return Vec::new();
        }
        let full = self.to_string_full();
        let cancel = AtomicBool::new(false);
        find_literal_ranges(&full, query, case_sensitive, usize::MAX, &cancel)
    }

    pub fn replace_all(&mut self, query: &str, replacement: &str, case_sensitive: bool) -> usize {
        let matches = self.find_all(query, case_sensitive);
        if matches.is_empty() {
            return 0;
        }
        let count = matches.len();
        let mut updated = self.to_string_full();
        for range in matches.into_iter().rev() {
            updated.replace_range(range, replacement);
        }
        self.replace_byte_range(0..self.len_bytes(), &updated);
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rope_edits_chinese_undo_redo_and_find_replace() {
        let mut buf = TextBuffer::new("你好\nworld\nhello");
        assert!(buf.equals_str("你好\nworld\nhello"));
        assert!(!buf.equals_str("你好\nworld"));
        assert_eq!(buf.len_lines(), 3);
        buf.move_down(false);
        buf.move_line_end(false);
        buf.replace_selection(" 中文");
        assert_eq!(buf.line_text(1), "world 中文");
        assert_eq!(buf.cursor_line_col(), (2, 9));

        assert!(buf.undo());
        assert_eq!(buf.line_text(1), "world");
        assert!(buf.redo());
        assert_eq!(buf.line_text(1), "world 中文");

        let n = buf.replace_all("hello", "Rio", false);
        assert_eq!(n, 1);
        assert_eq!(buf.line_text(2), "Rio");

        buf.select_word_at_line_col(2, 3);
        assert_eq!(buf.selected_text(), "world");
    }

    #[test]
    fn word_nav_multiline_indent_and_cjk_visual_col() {
        let mut buf = TextBuffer::new("hello world_123\nsecond line");
        buf.move_word_right(false);
        assert_eq!(buf.cursor, 6); // before "world_123"
        buf.move_word_right(false);
        assert_eq!(buf.cursor, 15); // end of "world_123"
        buf.backspace_word();
        assert_eq!(buf.line_text(0), "hello ");

        let mut indent_buf = TextBuffer::new("a\nb\nc");
        indent_buf.select_range(0..3); // "a\nb"
        indent_buf.indent_selection();
        assert_eq!(indent_buf.to_string_full(), "    a\n    b\nc");
        indent_buf.unindent_selection();
        assert_eq!(indent_buf.to_string_full(), "a\nb\nc");

        // CJK wide char takes 2 visual columns: "中" (0..2), "文" (2..4), "a" (4..5)
        let cjk = TextBuffer::new("中文a");
        assert_eq!(cjk.byte_offset_for_visual_col(0, 0.4), 0);
        assert_eq!(cjk.byte_offset_for_visual_col(0, 2.2), "中".len());
        assert_eq!(cjk.byte_offset_for_visual_col(0, 4.1), "中文".len());
    }

    #[test]
    fn empty_buffer_edits_are_noops() {
        let mut b = TextBuffer::new("");
        assert!(!b.undo());
        assert!(!b.redo());
        b.backspace();
        b.delete_forward();
        b.replace_byte_range(0..0, "");
        assert_eq!(b.version, 0);
        assert_eq!(b.len_bytes(), 0);
        assert_eq!(b.len_lines(), 1);
        assert_eq!(b.cursor_line_col(), (1, 1));
    }

    #[test]
    fn edits_clamp_to_document_edges_and_char_boundaries() {
        let mut b = TextBuffer::new("中文");
        assert_eq!(b.clamp_to_char_boundary(1), 0);
        assert_eq!(b.clamp_to_char_boundary(99), 6);
        b.replace_byte_range(0..0, "a");
        b.replace_byte_range(50..60, "z");
        assert_eq!(b.to_string_full(), "a中文z");
        // 2..5 starts and ends inside multi-byte characters: clamps to the 中 boundaries.
        b.replace_byte_range(2..5, "");
        assert_eq!(b.to_string_full(), "a文z");
        // A reversed range never removes text past its start.
        let (start, end) = (4, 1);
        b.replace_byte_range(start..end, "-");
        assert_eq!(b.to_string_full(), "a文-z");
        assert!(b.undo());
        assert_eq!(b.to_string_full(), "a文z");
    }

    #[test]
    fn edit_log_reports_edits_since_a_version() {
        let mut b = TextBuffer::new("hello");
        b.replace_byte_range(5..5, "!");
        b.replace_byte_range(0..1, "J");
        assert!(b.undo());
        let edits = b.edits_since(0).expect("log covers version 0");
        assert_eq!(edits.len(), 3);
        assert_eq!(
            (edits[0].start, edits[0].removed, edits[0].inserted),
            (5, 0, 1)
        );
        assert_eq!(
            (edits[2].start, edits[2].removed, edits[2].inserted),
            (0, 1, 1)
        );
        assert_eq!(b.edits_since(b.version), Some(Vec::new()));
        assert_eq!(b.edits_since(b.version + 1), None);
        for _ in 0..EDIT_LOG_CAP + 1 {
            b.replace_byte_range(0..0, "x");
        }
        assert_eq!(b.edits_since(0), None);
        assert!(b.edits_since(b.version - 3).is_some_and(|e| e.len() == 3));
    }

    #[test]
    fn incremental_refind_matches_a_full_search() {
        let mut b = TextBuffer::new("let foo = foo_bar(foo);\nfoo\n");
        let mut matches = b.find_all("foo", false);
        let steps: [(Range<usize>, &str); 6] = [
            (0..0, "FOO "),
            (10..13, "bar"),
            (2..2, "fo"),
            (5..9, ""),
            (999..999, "\nfoofoo"),
            (0..3, "中文foo"),
        ];
        for (range, text) in steps {
            let before = b.version;
            b.replace_byte_range(range, text);
            let edits = b.edits_since(before).unwrap();
            assert_eq!(edits.len(), 1);
            matches = b.refind_after_edit(matches, edits[0], "foo", false);
            assert_eq!(
                matches,
                b.find_all("foo", false),
                "after {:?}",
                b.to_string_full()
            );
        }
    }
}
