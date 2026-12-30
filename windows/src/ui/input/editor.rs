//! Code editor keyboard editing, cursor navigation, viewport scrolling, and in-file find navigation.

use super::has_primary_modifier;
use crate::core::editor_geometry;
use crate::core::scroll::clamp_scroll_offset;
use crate::editor::buffer::TextBuffer;
use crate::editor::document::DocumentBody;
use crate::ui::workspace::RioWorkspace;
use gpui::{ClipboardItem, Context, KeyDownEvent, Window};
use std::time::{Duration, Instant};

/// Documents larger than this debounce find-bar typing by [`FIND_DEBOUNCE`].
const FIND_DEBOUNCE_MIN_BYTES: usize = 512 * 1024;
const FIND_DEBOUNCE: Duration = Duration::from_millis(120);

impl RioWorkspace {
    pub(super) fn handle_editor_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
        let key = ks.key.as_str();
        let shift = ks.modifiers.shift;

        let Some(doc_id) = self.store.active_id else {
            return;
        };

        if primary {
            match key {
                "a" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.select_all();
                    }
                }
                "c" => {
                    if let Some(buf) = self.store.active().and_then(|d| d.text_buffer()) {
                        let sel = buf.selected_text();
                        if !sel.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(sel));
                            self.marked_copied_path = None;
                        }
                    }
                }
                "x" => {
                    if let Some(sel) = self
                        .store
                        .active()
                        .and_then(|d| d.text_buffer())
                        .map(|b| b.selected_text())
                        .filter(|s| !s.is_empty())
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(sel));
                        self.marked_copied_path = None;
                        self.apply_editor_mutation(doc_id, |buf| buf.replace_selection(""));
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let normalized = text.replace("\r\n", "\n");
                        self.apply_editor_mutation(doc_id, |buf| {
                            buf.replace_selection(&normalized)
                        });
                    }
                }
                "z" if !shift => {
                    self.apply_editor_mutation(doc_id, |buf| {
                        buf.undo();
                    });
                }
                "z" | "y" => {
                    self.apply_editor_mutation(doc_id, |buf| {
                        buf.redo();
                    });
                }
                "left" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.move_word_left(shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                }
                "right" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.move_word_right(shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                }
                "backspace" => {
                    self.apply_editor_mutation(doc_id, |buf| buf.backspace_word());
                }
                "delete" => {
                    self.apply_editor_mutation(doc_id, |buf| buf.delete_word());
                }
                "home" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.set_cursor(0, shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                }
                "end" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        let end = buf.len_bytes();
                        buf.set_cursor(end, shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                }
                _ => {}
            }
            return;
        }

        match key {
            "left" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_left(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "right" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_right(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "up" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_up(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "down" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_down(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "home" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_line_start(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "end" => {
                if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                    buf.move_line_end(shift);
                }
                self.ensure_cursor_visible(doc_id);
            }
            "pageup" => {
                let page = self.editor_visible_rows().saturating_sub(2).max(8);
                let mut moved_cursor = false;
                if let Some(buf) = self.store.get_mut(doc_id).and_then(|d| d.text_buffer_mut()) {
                    let (line, col) = buf.cursor_line_col();
                    buf.move_to_line_col(line.saturating_sub(page).max(1), col, shift);
                    moved_cursor = true;
                }
                let cur = self.editor_scroll_lines.entry(doc_id).or_insert(0);
                *cur = cur.saturating_sub(page);
                if moved_cursor {
                    self.ensure_cursor_visible(doc_id);
                }
            }
            "pagedown" => {
                let page = self.editor_visible_rows().saturating_sub(2).max(8);
                let mut moved_cursor = false;
                let max_line = self
                    .store
                    .get_mut(doc_id)
                    .map(|d| match &mut d.body {
                        DocumentBody::Text { buffer, .. } => {
                            let total = buffer.len_lines();
                            let (line, col) = buffer.cursor_line_col();
                            buffer.move_to_line_col(
                                line.saturating_add(page).min(total),
                                col,
                                shift,
                            );
                            moved_cursor = true;
                            total.saturating_sub(1)
                        }
                        DocumentBody::LargeReadOnly(v) => v.line_count().saturating_sub(1),
                        DocumentBody::FilePreview => 0,
                    })
                    .unwrap_or(0);
                let cur = self.editor_scroll_lines.entry(doc_id).or_insert(0);
                *cur = cur.saturating_add(page).min(max_line);
                if moved_cursor {
                    self.ensure_cursor_visible(doc_id);
                }
            }
            "backspace" => {
                self.apply_editor_mutation(doc_id, |buf| buf.backspace());
            }
            "delete" => {
                self.apply_editor_mutation(doc_id, |buf| buf.delete_forward());
            }
            "enter" => {
                self.apply_editor_mutation(doc_id, |buf| {
                    let (line, _) = buf.cursor_line_col();
                    let cur_text = buf.line_text(line.saturating_sub(1));
                    let indent: String = cur_text
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();
                    let mut ins = String::from("\n");
                    ins.push_str(&indent);
                    buf.replace_selection(&ins);
                });
            }
            "tab" => {
                if shift {
                    self.apply_editor_mutation(doc_id, |buf| buf.unindent_selection());
                } else {
                    self.apply_editor_mutation(doc_id, |buf| buf.indent_selection());
                }
            }
            "escape" => {
                self.find_bar.visible = false;
                self.sync_preview_for_active_doc();
            }
            _ => {}
        }
    }

    pub(in crate::ui) fn apply_editor_mutation<F>(&mut self, doc_id: u64, f: F)
    where
        F: FnOnce(&mut TextBuffer),
    {
        let mut mutated = false;
        if let Some(doc) = self.store.get_mut(doc_id) {
            if let Some(buf) = doc.text_buffer_mut() {
                let before = buf.version;
                f(buf);
                if buf.version != before {
                    doc.persistence.mark_dirty_fast();
                    self.last_edit_at = Some((doc_id, Instant::now()));
                    mutated = true;
                }
            }
        }
        self.ensure_cursor_visible(doc_id);
        if mutated {
            self.sync_find_matches();
            self.schedule_doc_background_tasks(doc_id);
        }
    }

    fn editor_visible_rows(&self) -> usize {
        self.editor_rows().full
    }

    /// Ends an editor drag-select (mouse-up, or a move without the left button held).
    pub(in crate::ui) fn end_editor_drag_select(&mut self) {
        self.editor_selecting_doc = None;
        self.editor_drag_pointer = None;
    }

    /// Extends the drag selection to the pointer at window `(x, y)`. With `autoscroll`, first
    /// scrolls when the pointer is past the top or bottom edge and does nothing otherwise.
    /// Returns `true` when the view changed.
    pub(in crate::ui) fn drag_select_to(&mut self, x: f32, y: f32, autoscroll: bool) -> bool {
        let Some(doc_id) = self.editor_selecting_doc else {
            return false;
        };
        let Some(doc) = self.store.get(doc_id) else {
            self.end_editor_drag_select();
            return false;
        };
        let Some(total) = doc.text_buffer().map(|b| b.len_lines()) else {
            self.end_editor_drag_select();
            return false;
        };
        let top = editor_geometry::code_body_top(doc.preview_kind.is_some());
        let bottom = top + self.editor_body_h();
        let mut scroll = self.editor_scroll_lines.get(&doc_id).copied().unwrap_or(0);
        if autoscroll {
            let delta = editor_geometry::drag_autoscroll_rows(y, top, bottom);
            if delta == 0 {
                return false;
            }
            scroll = clamp_scroll_offset(scroll, delta, total, 1);
            self.editor_scroll_lines.insert(doc_id, scroll);
        }
        let line = editor_geometry::pointer_line(y, top, bottom, scroll, total);
        let origin = editor_geometry::code_origin_x(self.sidebar_width(), self.doc_gutter_w(total));
        let scroll_x = self.editor_scroll_x.get(&doc_id).copied().unwrap_or(0.0);
        let col =
            editor_geometry::pointer_visual_col(x, origin, scroll_x, self.glyphs.code_advance);
        if let Some(buf) = self.store.get_mut(doc_id).and_then(|d| d.text_buffer_mut()) {
            let offset = buf.byte_offset_for_visual_col(line, col);
            buf.set_cursor(offset, true);
        }
        self.ensure_cursor_visible(doc_id);
        true
    }

    pub(in crate::ui) fn ensure_cursor_visible(&mut self, doc_id: u64) {
        let visible_rows = self.editor_visible_rows();
        let side_w = self.sidebar_width();
        let glyphs = self.glyphs;
        let Some(doc) = self.store.get(doc_id) else {
            return;
        };
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        let gutter_w = editor_geometry::gutter_width(buf.len_lines(), glyphs.gutter_digit);
        let code_view_w = editor_geometry::code_view_width(self.window_size.0, side_w, gutter_w);
        let (line_1, _) = buf.cursor_line_col();
        let scroll = self.editor_scroll_lines.entry(doc_id).or_insert(0);
        *scroll = editor_geometry::reveal_line(line_1.saturating_sub(1), *scroll, visible_rows);

        let cursor_x = editor_geometry::visual_col_x(buf.cursor_visual_col(), glyphs.code_advance);
        let scroll_x = self.editor_scroll_x.entry(doc_id).or_insert(0.0);
        *scroll_x = editor_geometry::reveal_x(cursor_x, *scroll_x, code_view_w);
    }

    /// Places the active cursor comfortably at ~1/3 from the top of the viewport (used on jumps).
    pub(in crate::ui) fn center_cursor_in_viewport(&mut self, doc_id: u64) {
        let visible_rows = self.editor_visible_rows();
        let Some(doc) = self.store.get(doc_id) else {
            return;
        };
        if let Some(buf) = doc.text_buffer() {
            let (line_1, _) = buf.cursor_line_col();
            let line_0 = line_1.saturating_sub(1);
            let target_top = line_0.saturating_sub(visible_rows / 3);
            self.editor_scroll_lines.insert(doc_id, target_top);
        }
        self.ensure_cursor_visible(doc_id);
    }

    pub(in crate::ui) fn refresh_find_matches(&mut self) {
        self.find_refresh_due = None;
        self.find_bar.reset_matches();
        self.find_bar_just_searched = true;
        let query = self.find_bar.query.clone();
        let cs = self.find_bar.case_sensitive;
        if let Some(doc) = self.store.active() {
            if let Some(buf) = doc.text_buffer() {
                self.find_bar.match_ranges = buf.find_all(&query, cs);
                self.find_bar.matches_for = Some((doc.id, buf.version));
            }
        }
    }

    /// Re-run the search for a changed query: immediately on small documents, debounced on
    /// large ones so typing in the find bar never scans a big file per keystroke.
    pub(in crate::ui) fn request_find_refresh(&mut self) {
        let large = self
            .store
            .active()
            .and_then(|d| d.text_buffer())
            .is_some_and(|b| b.len_bytes() > FIND_DEBOUNCE_MIN_BYTES);
        if large {
            self.find_refresh_due = Some(Instant::now() + FIND_DEBOUNCE);
        } else {
            self.refresh_find_matches();
        }
    }

    /// Bring find matches up to the active buffer after edits from any code path: a single
    /// edit is applied incrementally, anything else falls back to a full search.
    pub(in crate::ui) fn sync_find_matches(&mut self) {
        if !self.find_bar.visible
            || self.find_bar.query.is_empty()
            || self.find_refresh_due.is_some()
        {
            return;
        }
        let Some(doc) = self.store.active() else {
            return;
        };
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        let current = (doc.id, buf.version);
        let Some((doc_id, version)) = self.find_bar.matches_for else {
            return self.refresh_find_matches();
        };
        if (doc_id, version) == current {
            return;
        }
        let edits = (doc_id == current.0)
            .then(|| buf.edits_since(version))
            .flatten();
        match edits.as_deref() {
            Some([edit]) => {
                let old = std::mem::take(&mut self.find_bar.match_ranges);
                let query = self.find_bar.query.clone();
                let next = buf.refind_after_edit(old, *edit, &query, self.find_bar.case_sensitive);
                self.find_bar.active_match =
                    self.find_bar.active_match.min(next.len().saturating_sub(1));
                self.find_bar.match_ranges = next;
                self.find_bar.matches_for = Some(current);
            }
            Some([]) => self.find_bar.matches_for = Some(current),
            _ => self.refresh_find_matches(),
        }
    }

    pub(in crate::ui) fn jump_find_match(&mut self, forward: bool) {
        let n = self.find_bar.match_ranges.len();
        if n == 0 {
            return;
        }
        if self.find_bar_just_searched {
            self.find_bar_just_searched = false;
            self.find_bar.active_match = if forward { 0 } else { n - 1 };
        } else {
            let cur = self.find_bar.active_match.min(n - 1);
            self.find_bar.active_match = if forward {
                (cur + 1) % n
            } else {
                (cur + n - 1) % n
            };
        }
        let Some(range) = self
            .find_bar
            .match_ranges
            .get(self.find_bar.active_match)
            .cloned()
        else {
            return;
        };
        if let Some(doc_id) = self.store.active_id {
            if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                buf.select_range(range);
            }
            self.center_cursor_in_viewport(doc_id);
        }
    }
}
