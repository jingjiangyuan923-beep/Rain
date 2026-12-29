//! Keyboard shortcut routing, region-specific input handlers, viewport scrolling,
//! and GPUI `EntityInputHandler` (Win11 TSF / macOS Chinese IME composition).

#![cfg(feature = "ui")]

use crate::core::layout::TerminalMode;
use crate::core::path_util::platform_path_key;
use crate::editor::document::DocumentBody;
use crate::editor::view::LINE_HEIGHT_PX;
use crate::terminal::view::{
    control_keystroke_to_pty_bytes, TERM_CHAR_WIDTH_PX, TERM_LINE_HEIGHT_PX,
};
use crate::ui::state::{FocusRegion, ModalKind, TOP_BAR_H};
use crate::ui::workspace::RioWorkspace;
use gpui::{
    point, px, size, Bounds, ClipboardItem, Context, EntityInputHandler, KeyDownEvent, Pixels,
    Point, UTF16Selection, Window,
};
use std::time::Instant;

impl RioWorkspace {
    pub(super) fn open_quick_open_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_files.is_empty() && self.project_root.is_some() {
            self.refresh_project_files_index();
        }
        self.open_modal(
            ModalKind::QuickOpen {
                input: String::new(),
                selected: 0,
            },
            false,
            window,
            cx,
        );
    }

    pub(super) fn open_goto_line_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.active().is_none() {
            return;
        }
        let initial = self
            .store
            .active()
            .and_then(|d| d.text_buffer())
            .map(|b| b.cursor_line_col().0.to_string())
            .unwrap_or_default();
        self.open_modal(
            ModalKind::GoToLine {
                input: initial,
                error: None,
            },
            true,
            window,
            cx,
        );
    }

    pub(super) fn open_find_bar(&mut self, show_replace: bool) {
        if let Some(doc) = self.store.active_mut() {
            if doc.showing_preview && doc.preview_kind.map(|k| k.is_text_backed()).unwrap_or(false)
            {
                let _ = doc.ensure_text_loaded();
                doc.showing_preview = false;
                self.teardown_webview();
            }
        }
        // Pre-populate search query with current single-line editor selection (VSCode/Rain feel).
        let mut prefilled = false;
        if let Some(sel) = self
            .store
            .active()
            .and_then(|d| d.text_buffer())
            .map(|b| b.selected_text())
            .filter(|s| !s.is_empty() && !s.contains('\n') && s.len() <= 200)
        {
            self.find_bar.query = sel;
            prefilled = true;
        }
        self.find_bar.visible = true;
        self.find_bar.show_replace = show_replace;
        self.find_bar.focus_replace = false;
        self.find_bar_select_all = prefilled || !self.find_bar.query.is_empty();
        self.focus_region = FocusRegion::FindBar;
        self.refresh_find_matches();
        self.sync_preview_for_active_doc();
    }

    pub(super) fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
        let key = ks.key.as_str();

        // Dismiss open floating popup menu on Esc
        if self.popup_menu.is_some() {
            if key == "escape" {
                self.close_popups();
                cx.notify();
                return;
            }
            self.close_popups();
        }

        // Modal input takes absolute priority
        if self.modal.is_some() {
            self.handle_modal_key(event, cx);
            cx.notify();
            return;
        }

        // When Terminal is focused, preserve standard shell Ctrl keys (Ctrl+C/D/P/R/W/A/E/U/K/L/Z)
        // for Linux sh / PowerShell / CMD / vim / AI CLIs while keeping workspace & Ctrl+Shift shortcuts.
        if self.focus_region == FocusRegion::Terminal && primary && !ks.modifiers.alt {
            match (key, ks.modifiers.shift) {
                ("b", false) => {
                    if self.showing_search {
                        self.showing_search = false;
                    } else {
                        let mut l = self.active_sidebar_layout();
                        l.collapsed = !l.collapsed;
                        self.set_active_sidebar_layout(l);
                    }
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("j", false) => {
                    self.terminal_layout.mode = if self.terminal_layout.mode == TerminalMode::Hidden
                    {
                        TerminalMode::Split
                    } else {
                        TerminalMode::Hidden
                    };
                    if self.terminal_layout.mode == TerminalMode::Hidden {
                        self.focus_region = FocusRegion::Editor;
                    }
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("j", true) => {
                    self.terminal_layout.mode =
                        if self.terminal_layout.mode == TerminalMode::Expanded {
                            TerminalMode::Split
                        } else {
                            TerminalMode::Expanded
                        };
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("t", true) | ("t", false) => {
                    self.spawn_terminal(None);
                    self.focus_region = FocusRegion::Terminal;
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("d", true) => {
                    self.toggle_terminal_split();
                    self.focus_region = FocusRegion::Terminal;
                    cx.notify();
                    return;
                }
                ("p", true) => {
                    self.open_quick_open_modal(window, cx);
                    cx.notify();
                    return;
                }
                ("w", true) => {
                    if let Some(&id) = self.console_layout.current() {
                        self.close_terminal(id, false);
                    }
                    cx.notify();
                    return;
                }
                ("`", false) => {
                    self.focus_region = FocusRegion::Editor;
                    cx.notify();
                    return;
                }
                (d, false) if d.len() == 1 && (b'1'..=b'9').contains(&d.as_bytes()[0]) => {
                    let idx = (d.as_bytes()[0] - b'1') as usize;
                    if let Some(&id) = self.console_layout.items().get(idx) {
                        if self.terminal_layout.mode == TerminalMode::Hidden {
                            self.terminal_layout.mode = TerminalMode::Split;
                        }
                        self.console_layout.select(Some(id));
                        self.focus_region = FocusRegion::Terminal;
                        self.sync_preview_for_active_doc();
                        self.sync_terminal_sizes();
                    }
                    cx.notify();
                    return;
                }
                _ => {
                    self.handle_terminal_key(event, cx);
                    cx.notify();
                    return;
                }
            }
        }

        // Global workspace shortcuts (Rain Windows mapping + Quick Open / Go to Line)
        if primary && !ks.modifiers.alt {
            match (key, ks.modifiers.shift) {
                ("p", false) | ("p", true) => {
                    self.open_quick_open_modal(window, cx);
                    cx.notify();
                    return;
                }
                ("g", false) => {
                    self.open_goto_line_modal(window, cx);
                    cx.notify();
                    return;
                }
                ("o", false) => {
                    self.pick_folder_dialog(false, cx);
                    return;
                }
                ("o", true) => {
                    self.pick_file_dialog(cx);
                    return;
                }
                ("n", false) => {
                    self.pick_folder_dialog(true, cx);
                    return;
                }
                ("s", false) => {
                    self.save_active_manual(false);
                    cx.notify();
                    return;
                }
                ("w", false) => {
                    if let Some(id) = self.store.active_id {
                        self.close_doc(id);
                    } else if let Some(&tid) = self.console_layout.current() {
                        self.close_terminal(tid, false);
                    }
                    cx.notify();
                    return;
                }
                ("b", false) => {
                    if self.showing_search {
                        self.showing_search = false;
                    } else {
                        let mut l = self.active_sidebar_layout();
                        l.collapsed = !l.collapsed;
                        self.set_active_sidebar_layout(l);
                    }
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("j", false) => {
                    self.terminal_layout.mode = if self.terminal_layout.mode == TerminalMode::Hidden
                    {
                        TerminalMode::Split
                    } else {
                        TerminalMode::Hidden
                    };
                    if self.terminal_layout.mode != TerminalMode::Hidden {
                        self.focus_region = FocusRegion::Terminal;
                    } else {
                        self.focus_region = FocusRegion::Editor;
                    }
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("j", true) => {
                    self.terminal_layout.mode =
                        if self.terminal_layout.mode == TerminalMode::Expanded {
                            TerminalMode::Split
                        } else {
                            TerminalMode::Expanded
                        };
                    if self.terminal_layout.mode == TerminalMode::Expanded {
                        self.focus_region = FocusRegion::Terminal;
                    }
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("t", false) => {
                    self.spawn_terminal(None);
                    self.focus_region = FocusRegion::Terminal;
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("d", false) | ("d", true) => {
                    self.toggle_terminal_split();
                    self.focus_region = FocusRegion::Terminal;
                    cx.notify();
                    return;
                }
                ("`", false) => {
                    if self.terminal_layout.mode == TerminalMode::Hidden {
                        self.terminal_layout.mode = TerminalMode::Split;
                    }
                    self.focus_region = FocusRegion::Terminal;
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                    cx.notify();
                    return;
                }
                ("f", false) => {
                    self.open_find_bar(false);
                    cx.notify();
                    return;
                }
                ("r", false) | ("h", false) => {
                    self.open_find_bar(true);
                    cx.notify();
                    return;
                }
                ("tab", shift) => {
                    if self.store.documents.len() > 1 {
                        if let Some(active) = self.store.active_id {
                            if let Some(idx) =
                                self.store.documents.iter().position(|d| d.id == active)
                            {
                                let len = self.store.documents.len();
                                let next_idx = if shift {
                                    (idx + len - 1) % len
                                } else {
                                    (idx + 1) % len
                                };
                                let next_id = self.store.documents[next_idx].id;
                                self.trigger_autosave_for(active);
                                self.store.select(next_id);
                                self.focus_region = FocusRegion::Editor;
                                self.sync_preview_for_active_doc();
                            }
                        }
                    }
                    cx.notify();
                    return;
                }
                ("f", true) => {
                    self.open_project_search(false);
                    cx.notify();
                    return;
                }
                ("h", true) => {
                    self.open_project_search(true);
                    cx.notify();
                    return;
                }
                ("v", true) => {
                    self.toggle_preview_mode();
                    cx.notify();
                    return;
                }
                ("q", false) => {
                    let mut to_drop = Vec::new();
                    self.prepare_for_window_close(&mut to_drop);
                    drop(to_drop);
                    cx.quit();
                    return;
                }
                (d, false) if d.len() == 1 && (b'1'..=b'9').contains(&d.as_bytes()[0]) => {
                    let idx = (d.as_bytes()[0] - b'1') as usize;
                    if let Some(&id) = self.console_layout.items().get(idx) {
                        if self.terminal_layout.mode == TerminalMode::Hidden {
                            self.terminal_layout.mode = TerminalMode::Split;
                        }
                        self.console_layout.select(Some(id));
                        self.focus_region = FocusRegion::Terminal;
                        self.sync_preview_for_active_doc();
                        self.sync_terminal_sizes();
                    }
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        // Alt+F / Alt+R for project search/replace (matches macOS Rain ⌥F / ⌥R)
        if ks.modifiers.alt && !primary {
            if key == "f" {
                self.open_project_search(false);
                cx.notify();
                return;
            }
            if key == "r" {
                self.open_project_search(true);
                cx.notify();
                return;
            }
        }

        // F3 / Shift+F3 for next/previous in-file find match
        if key == "f3" {
            self.jump_find_match(!ks.modifiers.shift);
            cx.notify();
            return;
        }

        match self.focus_region {
            FocusRegion::Terminal => self.handle_terminal_key(event, cx),
            FocusRegion::Editor => self.handle_editor_key(event, window, cx),
            FocusRegion::FindBar => self.handle_find_bar_key(event, cx),
            FocusRegion::ProjectSearch => self.handle_project_search_key(event, cx),
            FocusRegion::Explorer => self.handle_explorer_key(event, window, cx),
            FocusRegion::Modal => {}
        }
        cx.notify();
    }

    pub(super) fn open_project_search(&mut self, focus_replace: bool) {
        if let Some(doc) = self.store.active() {
            if let Some(buf) = doc.text_buffer() {
                let sel = buf.selected_text();
                if !sel.is_empty() && !sel.contains('\n') {
                    self.search_svc.query = sel;
                }
            }
        }
        self.showing_search = true;
        self.search_layout.collapsed = false;
        self.search_svc.focus_replace = focus_replace;
        self.focus_region = FocusRegion::ProjectSearch;
        self.trigger_project_search();
        self.sync_preview_for_active_doc();
    }

    fn handle_terminal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform
        } else {
            ks.modifiers.control
        };

        // Ctrl+Shift+C copies visible terminal output
        if primary && ks.modifiers.shift && ks.key == "c" {
            if let Some(&id) = self.console_layout.current() {
                if let Some(term) = self.terminals.get(&id) {
                    let text = term.copy_visible_text();
                    if !text.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        self.marked_copied_path = None;
                        self.show_toast("已复制终端可见输出");
                    }
                }
            }
            return;
        }

        // Ctrl+V or Ctrl+Shift+V paste into terminal (with smart Explorer path escaping)
        if primary && ks.key == "v" {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(text) = item.text() {
                    if let Some(ref marked) = self.marked_copied_path {
                        if marked.to_string_lossy() == text {
                            let paths = vec![marked.clone()];
                            self.insert_paths_into_active_terminal(&paths);
                            return;
                        }
                    }
                    if let Some(&id) = self.console_layout.current() {
                        if let Some(term) = self.terminals.get_mut(&id) {
                            term.paste_text(&text);
                        }
                    }
                }
            }
            return;
        }

        // Shift+PageUp / Shift+PageDown scrolls terminal scrollback history outside alt-screen
        if ks.modifiers.shift
            && !primary
            && !ks.modifiers.alt
            && (ks.key == "pageup" || ks.key == "pagedown")
        {
            if let Some(&id) = self.console_layout.current() {
                let in_alt = self
                    .term_snapshots
                    .get(&id)
                    .map(|s| s.alt_screen)
                    .unwrap_or(false);
                if !in_alt {
                    if let Some(term) = self.terminals.get_mut(&id) {
                        let page = self
                            .term_snapshots
                            .get(&id)
                            .map(|s| s.rows.saturating_sub(2).max(4) as i32)
                            .unwrap_or(12);
                        let delta = if ks.key == "pageup" { page } else { -page };
                        term.scroll_lines(delta);
                        let snap = term.snapshot();
                        self.term_snapshots.insert(id, snap);
                    }
                    return;
                }
            }
        }

        let app_cursor = self
            .console_layout
            .current()
            .and_then(|id| self.term_snapshots.get(id))
            .map(|s| s.app_cursor)
            .unwrap_or(false);
        if let Some(bytes) = control_keystroke_to_pty_bytes(ks, app_cursor) {
            if let Some(&id) = self.console_layout.current() {
                if let Some(term) = self.terminals.get_mut(&id) {
                    term.scroll_to_bottom();
                    term.write_input(&bytes);
                }
            }
        }
    }

    fn handle_editor_key(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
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
                    return;
                }
                "c" => {
                    if let Some(buf) = self.store.active().and_then(|d| d.text_buffer()) {
                        let sel = buf.selected_text();
                        if !sel.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(sel));
                            self.marked_copied_path = None;
                        }
                    }
                    return;
                }
                "x" => {
                    if let Some(doc) = self.store.active_mut() {
                        if let Some(buf) = doc.text_buffer_mut() {
                            let sel = buf.selected_text();
                            if !sel.is_empty() {
                                cx.write_to_clipboard(ClipboardItem::new_string(sel));
                                self.marked_copied_path = None;
                                buf.replace_selection("");
                                doc.persistence.mark_dirty_fast();
                                self.last_edit_at = Some((doc_id, Instant::now()));
                                self.schedule_doc_background_tasks(doc_id);
                            }
                        }
                    }
                    return;
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let normalized = text.replace("\r\n", "\n");
                        self.apply_editor_mutation(doc_id, |buf| buf.replace_selection(&normalized));
                    }
                    return;
                }
                "z" if !shift => {
                    self.apply_editor_mutation(doc_id, |buf| {
                        buf.undo();
                    });
                    return;
                }
                "z" | "y" => {
                    self.apply_editor_mutation(doc_id, |buf| {
                        buf.redo();
                    });
                    return;
                }
                "left" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.move_word_left(shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                    return;
                }
                "right" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.move_word_right(shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                    return;
                }
                "backspace" => {
                    self.apply_editor_mutation(doc_id, |buf| buf.backspace_word());
                    return;
                }
                "delete" => {
                    self.apply_editor_mutation(doc_id, |buf| buf.delete_word());
                    return;
                }
                "home" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        buf.set_cursor(0, shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                    return;
                }
                "end" => {
                    if let Some(buf) = self.store.active_mut().and_then(|d| d.text_buffer_mut()) {
                        let end = buf.len_bytes();
                        buf.set_cursor(end, shift);
                    }
                    self.ensure_cursor_visible(doc_id);
                    return;
                }
                _ => return,
            }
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
                let cur = self.editor_scroll_lines.entry(doc_id).or_insert(0);
                *cur = cur.saturating_sub(page);
            }
            "pagedown" => {
                let page = self.editor_visible_rows().saturating_sub(2).max(8);
                let max_line = self
                    .store
                    .documents
                    .iter()
                    .find(|d| d.id == doc_id)
                    .map(|d| match &d.body {
                        DocumentBody::Text { buffer, .. } => buffer.len_lines().saturating_sub(1),
                        DocumentBody::LargeReadOnly(v) => v.line_count().saturating_sub(1),
                        DocumentBody::FilePreview => 0,
                    })
                    .unwrap_or(0);
                let cur = self.editor_scroll_lines.entry(doc_id).or_insert(0);
                *cur = cur.saturating_add(page).min(max_line);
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

    pub(super) fn apply_editor_mutation<F>(&mut self, doc_id: u64, f: F)
    where
        F: FnOnce(&mut crate::editor::buffer::TextBuffer),
    {
        let mut mutated = false;
        if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) {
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
        let avail_h = (self.window_size.1 - TOP_BAR_H - 27.0).max(0.0);
        let term_h = self.terminal_layout.height(avail_h);
        let find_h = if self.find_bar.visible { 36.0 } else { 0.0 };
        let editor_h = (avail_h - term_h - 34.0 - 28.0 - find_h).max(LINE_HEIGHT_PX * 8.0);
        ((editor_h / LINE_HEIGHT_PX).floor() as usize).max(8)
    }

    pub(super) fn ensure_cursor_visible(&mut self, doc_id: u64) {
        let visible_rows = self.editor_visible_rows();
        let side_w = self
            .active_sidebar_layout()
            .width((self.window_size.0 - 530.0).max(0.0));
        let side_rule = if side_w > 0.0 { 5.0 } else { 0.0 };
        let code_view_w = (self.window_size.0 - side_w - side_rule - 76.0).max(160.0);

        let Some(doc) = self.store.documents.iter().find(|d| d.id == doc_id) else {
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

    /// Place the active cursor comfortably at ~1/3 from the top of the viewport (used on jumps).
    pub(super) fn center_cursor_in_viewport(&mut self, doc_id: u64) {
        let visible_rows = self.editor_visible_rows();
        let Some(doc) = self.store.documents.iter().find(|d| d.id == doc_id) else {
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

    pub(super) fn refresh_find_matches(&mut self) {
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

    pub(super) fn jump_find_match(&mut self, forward: bool) {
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

    fn handle_find_bar_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
        if primary {
            match ks.key.as_str() {
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let clean = text.replace(['\r', '\n'], "");
                        if self.find_bar.focus_replace {
                            if self.find_bar_select_all {
                                self.find_bar.replacement.clear();
                                self.find_bar_select_all = false;
                            }
                            self.find_bar.replacement.push_str(&clean);
                        } else {
                            if self.find_bar_select_all {
                                self.find_bar.query.clear();
                                self.find_bar_select_all = false;
                            }
                            self.find_bar.query.push_str(&clean);
                            self.refresh_find_matches();
                        }
                    }
                    return;
                }
                "a" => {
                    self.find_bar_select_all = true;
                    return;
                }
                "c" => {
                    let s = if self.find_bar.focus_replace {
                        self.find_bar.replacement.clone()
                    } else {
                        self.find_bar.query.clone()
                    };
                    if !s.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                    }
                    return;
                }
                "backspace" => {
                    self.find_bar_select_all = false;
                    if self.find_bar.focus_replace {
                        self.find_bar.replacement.clear();
                    } else {
                        self.find_bar.query.clear();
                        self.refresh_find_matches();
                    }
                    return;
                }
                _ => return,
            }
        }
        match ks.key.as_str() {
            "escape" => {
                self.find_bar.visible = false;
                self.find_bar_select_all = false;
                self.focus_region = FocusRegion::Editor;
                self.sync_preview_for_active_doc();
            }
            "tab" => {
                if self.find_bar.show_replace {
                    self.find_bar.focus_replace = !self.find_bar.focus_replace;
                    self.find_bar_select_all = false;
                }
            }
            "enter" => {
                self.find_bar_select_all = false;
                self.jump_find_match(!ks.modifiers.shift);
            }
            "backspace" | "delete" => {
                let field = if self.find_bar.focus_replace {
                    &mut self.find_bar.replacement
                } else {
                    &mut self.find_bar.query
                };
                if self.find_bar_select_all {
                    field.clear();
                    self.find_bar_select_all = false;
                } else {
                    field.pop();
                }
                if !self.find_bar.focus_replace {
                    self.refresh_find_matches();
                }
            }
            _ => {}
        }
    }

    fn handle_project_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
        if primary {
            match ks.key.as_str() {
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let clean = text.replace(['\r', '\n'], "");
                        if self.search_svc.focus_replace {
                            self.search_svc.replacement.push_str(&clean);
                        } else {
                            self.search_svc.query.push_str(&clean);
                            self.search_svc.schedule_debounced();
                        }
                    }
                    return;
                }
                "backspace" => {
                    if self.search_svc.focus_replace {
                        self.search_svc.replacement.clear();
                    } else {
                        self.search_svc.query.clear();
                        self.trigger_project_search();
                    }
                    return;
                }
                _ => return,
            }
        }
        match ks.key.as_str() {
            "escape" => {
                self.showing_search = false;
                self.focus_region = FocusRegion::Explorer;
                self.sync_preview_for_active_doc();
            }
            "tab" => {
                self.search_svc.focus_replace = !self.search_svc.focus_replace;
            }
            "enter" => {
                self.trigger_project_search();
            }
            "backspace" | "delete" => {
                if self.search_svc.focus_replace {
                    self.search_svc.replacement.pop();
                } else {
                    self.search_svc.query.pop();
                    if self.search_svc.query.is_empty() {
                        self.trigger_project_search();
                    } else {
                        self.search_svc.schedule_debounced();
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_explorer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
        if primary && ks.key == "c" {
            if let Some(ref sel) = self.tree.selected {
                let text = sel.to_string_lossy().into_owned();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.marked_copied_path = Some(sel.clone());
                self.show_toast("已复制路径（在终端中按 Ctrl+V 自动转义粘贴）");
            }
            return;
        }
        let rows = self.tree.flat_rows();
        if rows.is_empty() {
            return;
        }
        let cur_idx = self
            .tree
            .selected
            .as_deref()
            .map(platform_path_key)
            .and_then(|k| rows.iter().position(|r| r.key == k));

        match ks.key.as_str() {
            "down" => {
                let next = cur_idx.map(|i| (i + 1).min(rows.len() - 1)).unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                if next >= self.explorer_scroll + 22 {
                    self.explorer_scroll = next.saturating_sub(21);
                }
            }
            "up" => {
                let next = cur_idx.map(|i| i.saturating_sub(1)).unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                if next < self.explorer_scroll {
                    self.explorer_scroll = next;
                }
            }
            "right" => {
                if let Some(i) = cur_idx {
                    if rows[i].is_folder && !rows[i].expanded {
                        let p = rows[i].path.clone();
                        let (_, git_dirs) = self.tree.toggle_expand(&p);
                        for g in git_dirs {
                            self.git_svc.discover_for(&g, &self.bg_tx);
                        }
                    }
                }
            }
            "left" => {
                if let Some(i) = cur_idx {
                    if rows[i].is_folder && rows[i].expanded {
                        let p = rows[i].path.clone();
                        self.tree.toggle_expand(&p);
                    }
                }
            }
            "enter" => {
                if let Some(i) = cur_idx {
                    let is_folder = rows[i].is_folder;
                    let p = rows[i].path.clone();
                    if is_folder {
                        let (_, git_dirs) = self.tree.toggle_expand(&p);
                        for g in git_dirs {
                            self.git_svc.discover_for(&g, &self.bg_tx);
                        }
                    } else {
                        self.open_file(p, true);
                    }
                }
            }
            "f2" => {
                if let Some(sel) = self.tree.selected.clone() {
                    self.open_rename_entry_modal(sel, window, cx);
                }
            }
            "delete" => {
                if let Some(sel) = self.tree.selected.clone() {
                    self.open_modal(ModalKind::ConfirmDelete { path: sel }, false, window, cx);
                }
            }
            _ => {}
        }
    }

    fn handle_modal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform || ks.modifiers.control
        } else {
            ks.modifiers.control
        };
        if ks.key == "escape" {
            self.modal = None;
            self.modal_select_all = false;
            self.focus_region = if self.store.active().is_none()
                && self.terminal_layout.mode != TerminalMode::Hidden
            {
                FocusRegion::Terminal
            } else {
                FocusRegion::Editor
            };
            self.sync_preview_for_active_doc();
            return;
        }
        if ks.key == "enter" {
            self.submit_modal();
            return;
        }

        // Up/Down list navigation inside Quick Open palette
        if let Some(ModalKind::QuickOpen { input, selected }) = self.modal.as_ref() {
            if !primary && (ks.key == "up" || ks.key == "down") {
                let count = self.quick_open_matches(input).len();
                if count > 0 {
                    let next = if ks.key == "down" {
                        (*selected + 1) % count
                    } else {
                        (*selected + count - 1) % count
                    };
                    if let Some(ModalKind::QuickOpen { selected: sel, .. }) = self.modal.as_mut() {
                        *sel = next;
                    }
                }
                return;
            }
        }

        if let Some(ref mut modal) = self.modal {
            let mut reset_quick_sel = false;
            let target = match modal {
                ModalKind::QuickOpen { input, .. } => {
                    reset_quick_sel = true;
                    Some(input)
                }
                ModalKind::GoToLine { input, .. }
                | ModalKind::Stocks { input, .. }
                | ModalKind::NewEntry { input, .. }
                | ModalKind::RenameEntry { input, .. }
                | ModalKind::RenameTerminal { input, .. } => Some(input),
                _ => None,
            };
            if let Some(buf) = target {
                if primary {
                    match ks.key.as_str() {
                        "a" => {
                            self.modal_select_all = true;
                        }
                        "c" => {
                            cx.write_to_clipboard(ClipboardItem::new_string(buf.clone()));
                        }
                        "x" => {
                            cx.write_to_clipboard(ClipboardItem::new_string(buf.clone()));
                            buf.clear();
                            self.modal_select_all = false;
                        }
                        "v" => {
                            if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                                let clean = text.replace(['\r', '\n'], "");
                                if self.modal_select_all {
                                    buf.clear();
                                    self.modal_select_all = false;
                                }
                                buf.push_str(&clean);
                            }
                        }
                        "backspace" => {
                            buf.clear();
                            self.modal_select_all = false;
                        }
                        _ => {}
                    }
                    if reset_quick_sel {
                        if let ModalKind::QuickOpen { selected, .. } = modal {
                            *selected = 0;
                        }
                    }
                    return;
                }
                match ks.key.as_str() {
                    "backspace" | "delete" => {
                        if self.modal_select_all {
                            buf.clear();
                            self.modal_select_all = false;
                        } else {
                            buf.pop();
                        }
                        if reset_quick_sel {
                            if let ModalKind::QuickOpen { selected, .. } = modal {
                                *selected = 0;
                            }
                        }
                    }
                    "left" | "right" | "home" | "end" => {
                        self.modal_select_all = false;
                    }
                    _ => {}
                }
            }
        }
    }

    /// Commit text delivered by GPUI's `EntityInputHandler` (Win11 TSF / macOS Chinese IME).
    pub(super) fn commit_text_input(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.modal.is_some() {
            if let Some(ref mut modal) = self.modal {
                let mut reset_quick_sel = false;
                let target = match modal {
                    ModalKind::QuickOpen { input, .. } => {
                        reset_quick_sel = true;
                        Some(input)
                    }
                    ModalKind::GoToLine { input, .. }
                    | ModalKind::Stocks { input, .. }
                    | ModalKind::NewEntry { input, .. }
                    | ModalKind::RenameEntry { input, .. }
                    | ModalKind::RenameTerminal { input, .. } => Some(input),
                    _ => None,
                };
                if let Some(buf) = target {
                    if self.modal_select_all {
                        buf.clear();
                        self.modal_select_all = false;
                    }
                    buf.push_str(text);
                }
                if reset_quick_sel {
                    if let ModalKind::QuickOpen { selected, .. } = modal {
                        *selected = 0;
                    }
                }
            }
            return;
        }
        match self.focus_region {
            FocusRegion::Editor => {
                if let Some(doc_id) = self.store.active_id {
                    let s = text.to_string();
                    self.apply_editor_mutation(doc_id, |buf| buf.replace_selection(&s));
                }
            }
            FocusRegion::Terminal => {
                if let Some(&id) = self.console_layout.current() {
                    if let Some(term) = self.terminals.get_mut(&id) {
                        term.scroll_to_bottom();
                        term.write_input(text.as_bytes());
                    }
                }
            }
            FocusRegion::FindBar => {
                if self.find_bar.focus_replace {
                    if self.find_bar_select_all {
                        self.find_bar.replacement.clear();
                        self.find_bar_select_all = false;
                    }
                    self.find_bar.replacement.push_str(text);
                } else {
                    if self.find_bar_select_all {
                        self.find_bar.query.clear();
                        self.find_bar_select_all = false;
                    }
                    self.find_bar.query.push_str(text);
                    self.refresh_find_matches();
                }
            }
            FocusRegion::ProjectSearch => {
                if self.search_svc.focus_replace {
                    self.search_svc.replacement.push_str(text);
                } else {
                    self.search_svc.query.push_str(text);
                    self.search_svc.schedule_debounced();
                }
            }
            FocusRegion::Explorer | FocusRegion::Modal => {}
        }
    }

    /// Screen-space cursor anchor for Win11 TSF / macOS Chinese IME candidate window positioning.
    pub(super) fn ime_anchor_xy(&self) -> (f32, f32) {
        let (win_w, win_h) = self.window_size;
        let side_w = self
            .active_sidebar_layout()
            .width((win_w - 530.0).max(0.0));
        let side_rule = if side_w > 0.0 { 5.0 } else { 0.0 };
        if self.modal.is_some() {
            return ((win_w - 380.0) * 0.5 + 20.0, win_h * 0.5);
        }
        match self.focus_region {
            FocusRegion::Editor => {
                let (line_1, col_1) = self
                    .store
                    .active()
                    .and_then(|d| d.text_buffer())
                    .map(|b| b.cursor_line_col())
                    .unwrap_or((1, 1));
                let scroll = self
                    .store
                    .active_id
                    .and_then(|id| self.editor_scroll_lines.get(&id).copied())
                    .unwrap_or(0);
                let vis_row = line_1.saturating_sub(1).saturating_sub(scroll) as f32;
                let x = (side_w + side_rule + 68.0 + col_1.saturating_sub(1) as f32 * 9.2)
                    .min(win_w - 40.0);
                let y = (TOP_BAR_H + 34.0 + 28.0 + vis_row * LINE_HEIGHT_PX).min(win_h - 60.0);
                (x, y)
            }
            FocusRegion::Terminal => {
                let avail_h = (win_h - TOP_BAR_H - 27.0).max(0.0);
                let term_h = self.terminal_layout.height(avail_h);
                let term_top = (win_h - 27.0 - term_h + 32.0 + 6.0).max(40.0);
                let right_w = (win_w - side_w - side_rule).max(200.0);
                let split_offset = if let Some(split) = self.console_layout.split() {
                    if self.console_layout.current() == Some(&split.right) {
                        self.terminal_split_x(right_w) + 3.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                let (col, row) = self
                    .console_layout
                    .current()
                    .and_then(|id| self.term_snapshots.get(id))
                    .map(|s| (s.cursor_col as f32, s.cursor_row as f32))
                    .unwrap_or((0.0, 0.0));
                let x = (side_w + side_rule + split_offset + 16.0 + col * TERM_CHAR_WIDTH_PX)
                    .min(win_w - 40.0);
                let y = (term_top + row * TERM_LINE_HEIGHT_PX).min(win_h - 36.0);
                (x, y)
            }
            FocusRegion::FindBar => {
                let avail_h = (win_h - TOP_BAR_H - 27.0).max(0.0);
                let term_h = self.terminal_layout.height(avail_h);
                (
                    side_w + side_rule + 24.0,
                    (win_h - 27.0 - term_h - 36.0).max(80.0),
                )
            }
            FocusRegion::ProjectSearch => (20.0, 96.0),
            FocusRegion::Explorer | FocusRegion::Modal => (side_w + side_rule + 24.0, 120.0),
        }
    }
}

impl EntityInputHandler for RioWorkspace {
    fn text_for_range(
        &mut self,
        _range: std::ops::Range<usize>,
        _adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.ime_marked.clone().unwrap_or_default())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self
            .ime_marked
            .as_ref()
            .map(|s| s.encode_utf16().count())
            .unwrap_or(0);
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.ime_marked
            .as_ref()
            .map(|s| 0..s.encode_utf16().count())
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.ime_marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_marked = None;
        self.commit_text_input(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ime_marked = if new_text.is_empty() {
            None
        } else {
            Some(new_text.to_string())
        };
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (x, y) = self.ime_anchor_xy();
        Some(Bounds::new(
            point(px(x), px(y)),
            size(px(2.0), px(LINE_HEIGHT_PX)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
