//! Code editor keyboard editing, cursor navigation, viewport scrolling, and in-file find navigation.

use super::has_primary_modifier;
use crate::editor::buffer::TextBuffer;
use crate::editor::document::DocumentBody;
use crate::editor::view::LINE_HEIGHT_PX;
use crate::ui::state::TOP_BAR_H;
use crate::ui::workspace::geometry::{
    BREADCRUMB_H, FIND_BAR_H, MIN_EDITOR_W, SPLITTER_W, STATUS_BAR_H, TAB_STRIP_H,
};
use crate::ui::workspace::RioWorkspace;
use gpui::{ClipboardItem, Context, KeyDownEvent, Window};
use std::time::Instant;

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
            if self.find_bar.visible && !self.find_bar.query.is_empty() {
                self.refresh_find_matches();
            }
            self.schedule_doc_background_tasks(doc_id);
        }
    }

    fn editor_visible_rows(&self) -> usize {
        let avail_h = (self.window_size.1 - TOP_BAR_H - STATUS_BAR_H).max(0.0);
        let term_h = self.terminal_layout.height(avail_h);
        let find_h = if self.find_bar.visible {
            FIND_BAR_H
        } else {
            0.0
        };
        let editor_h =
            (avail_h - term_h - TAB_STRIP_H - BREADCRUMB_H - find_h).max(LINE_HEIGHT_PX * 8.0);
        ((editor_h / LINE_HEIGHT_PX).floor() as usize).max(8)
    }

    pub(in crate::ui) fn ensure_cursor_visible(&mut self, doc_id: u64) {
        let visible_rows = self.editor_visible_rows();
        let side_w = self
            .active_sidebar_layout()
            .width((self.window_size.0 - MIN_EDITOR_W).max(0.0));
        let side_rule = if side_w > 0.0 { SPLITTER_W } else { 0.0 };
        let code_view_w = (self.window_size.0 - side_w - side_rule - 76.0).max(160.0);

        let Some(doc) = self.store.get(doc_id) else {
            return;
        };
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        let (line_1, _) = buf.cursor_line_col();
        let line_0 = line_1.saturating_sub(1);
        let scroll = self.editor_scroll_lines.entry(doc_id).or_insert(0);
        if line_0 < *scroll {
            *scroll = line_0;
        } else if line_0 >= *scroll + visible_rows {
            *scroll = line_0.saturating_sub(visible_rows.saturating_sub(2));
        }

        let cursor_x = buf.cursor_visual_col() as f32 * 8.6;
        let scroll_x = self.editor_scroll_x.entry(doc_id).or_insert(0.0);
        if cursor_x < *scroll_x + 16.0 {
            *scroll_x = (cursor_x - 32.0).max(0.0);
        } else if cursor_x > *scroll_x + code_view_w - 24.0 {
            *scroll_x = (cursor_x - code_view_w + 48.0).max(0.0);
        }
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
        self.find_bar.reset_matches();
        self.find_bar_just_searched = true;
        let query = self.find_bar.query.clone();
        let cs = self.find_bar.case_sensitive;
        if let Some(doc) = self.store.active() {
            if let Some(buf) = doc.text_buffer() {
                self.find_bar.match_ranges = buf.find_all(&query, cs);
            }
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
