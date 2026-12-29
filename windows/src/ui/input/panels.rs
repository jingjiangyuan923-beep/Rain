//! Region-specific keyboard handlers for the integrated terminal, in-file find bar,
//! project search sidebar, explorer directory tree, and modal dialogs.

use super::has_primary_modifier;
use crate::core::path_util::platform_path_key;
use crate::terminal::view::control_keystroke_to_pty_bytes;
use crate::ui::state::{FocusRegion, ModalKind};
use crate::ui::workspace::RioWorkspace;
use gpui::{ClipboardItem, Context, KeyDownEvent, Window};

impl RioWorkspace {
    pub(super) fn handle_terminal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = if cfg!(target_os = "macos") {
            ks.modifiers.platform
        } else {
            ks.modifiers.control
        };

        // Ctrl+Shift+C copies visible terminal output.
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

        // Ctrl+V or Ctrl+Shift+V pastes into terminal (with smart Explorer path escaping).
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

        // Shift+PageUp / Shift+PageDown scrolls terminal scrollback history outside alt-screen.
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

    pub(super) fn handle_find_bar_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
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
                }
                "a" => {
                    self.find_bar_select_all = true;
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
                }
                "backspace" => {
                    self.find_bar_select_all = false;
                    if self.find_bar.focus_replace {
                        self.find_bar.replacement.clear();
                    } else {
                        self.find_bar.query.clear();
                        self.refresh_find_matches();
                    }
                }
                _ => {}
            }
            return;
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

    pub(super) fn handle_project_search_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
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
                }
                "backspace" => {
                    if self.search_svc.focus_replace {
                        self.search_svc.replacement.clear();
                    } else {
                        self.search_svc.query.clear();
                        self.trigger_project_search();
                    }
                }
                _ => {}
            }
            return;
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

    pub(super) fn handle_explorer_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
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
        let total = rows.len();
        let cur_idx = self
            .tree
            .selected
            .as_deref()
            .map(platform_path_key)
            .and_then(|k| rows.iter().position(|r| r.key == k));

        match ks.key.as_str() {
            "down" => {
                let next = cur_idx.map(|i| (i + 1).min(total - 1)).unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                self.ensure_explorer_row_visible(next, total);
            }
            "up" => {
                let next = cur_idx.map(|i| i.saturating_sub(1)).unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                self.ensure_explorer_row_visible(next, total);
            }
            "pagedown" => {
                let step = self.explorer_visible_rows().saturating_sub(1).max(1);
                let next = cur_idx
                    .map(|i| i.saturating_add(step).min(total - 1))
                    .unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                self.ensure_explorer_row_visible(next, total);
            }
            "pageup" => {
                let step = self.explorer_visible_rows().saturating_sub(1).max(1);
                let next = cur_idx.map(|i| i.saturating_sub(step)).unwrap_or(0);
                self.tree.selected = Some(rows[next].path.clone());
                self.ensure_explorer_row_visible(next, total);
            }
            "home" => {
                self.tree.selected = Some(rows[0].path.clone());
                self.ensure_explorer_row_visible(0, total);
            }
            "end" => {
                let last = total - 1;
                self.tree.selected = Some(rows[last].path.clone());
                self.ensure_explorer_row_visible(last, total);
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
                    } else if let Some(parent_key) = rows[i].path.parent().map(platform_path_key) {
                        if let Some(p_idx) = rows.iter().position(|r| r.key == parent_key) {
                            self.tree.selected = Some(rows[p_idx].path.clone());
                            self.ensure_explorer_row_visible(p_idx, total);
                        }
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

    pub(super) fn handle_modal_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
        if ks.key == "escape" {
            self.dismiss_modal();
            return;
        }
        if ks.key == "enter" {
            self.submit_modal();
            return;
        }

        // Up/Down/PageUp/PageDown list navigation inside Quick Open palette.
        if let Some(ModalKind::QuickOpen { input, selected }) = self.modal.as_ref() {
            if !primary && matches!(ks.key.as_str(), "up" | "down" | "pageup" | "pagedown") {
                let count = self.quick_open_matches(input).len();
                if count > 0 {
                    let cur = (*selected).min(count - 1);
                    let next = match ks.key.as_str() {
                        "down" => (cur + 1) % count,
                        "up" => (cur + count - 1) % count,
                        "pagedown" => (cur + 9).min(count - 1),
                        "pageup" => cur.saturating_sub(9),
                        _ => cur,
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
}
