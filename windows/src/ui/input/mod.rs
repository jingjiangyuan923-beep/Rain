//! Workspace keyboard dispatcher routing GPUI key events through [`crate::core::keymap`]
//! and delegating region-local keys to [`editor`], [`panels`], and [`ime`].

#![cfg(feature = "ui")]

mod editor;
mod ime;
mod panels;

use crate::core::keymap::{self, Command, KeyChord, KeyContext};
use crate::core::layout::TerminalMode;
use crate::ui::state::{FocusRegion, ModalKind};
use crate::ui::workspace::RioWorkspace;
use gpui::{Context, KeyDownEvent, Modifiers, Window};

pub(super) fn has_primary_modifier(mods: &Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        mods.platform || mods.control
    } else {
        mods.control
    }
}

impl RioWorkspace {
    pub(in crate::ui) fn open_quick_open_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(in crate::ui) fn open_goto_line_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(in crate::ui) fn toggle_sidebar(&mut self) {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            self.terminal_layout.mode = TerminalMode::Split;
            self.showing_search = false;
            self.files_layout.collapsed = false;
        } else if self.showing_search {
            self.showing_search = false;
            self.files_layout.collapsed = false;
            self.focus_region = FocusRegion::Explorer;
        } else {
            self.files_layout.collapsed = !self.files_layout.collapsed;
            if self.files_layout.collapsed && self.focus_region == FocusRegion::Explorer {
                self.focus_region = FocusRegion::Editor;
            }
        }
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    pub(in crate::ui) fn toggle_terminal_panel(&mut self) {
        if self.terminal_layout.mode == TerminalMode::Hidden
            && self.console_layout.current().is_none()
        {
            // Showing the panel always brings at least one session.
            self.focus_region = FocusRegion::Terminal;
            self.spawn_terminal(None);
            self.sync_preview_for_active_doc();
            return;
        }
        if self.terminal_layout.mode == TerminalMode::Hidden {
            self.terminal_layout.mode = TerminalMode::Split;
            self.focus_region = FocusRegion::Terminal;
        } else {
            self.terminal_layout.mode = TerminalMode::Hidden;
            self.focus_region = FocusRegion::Editor;
        }
        self.sync_preview_for_active_doc();
        self.sync_terminal_sizes();
    }

    pub(in crate::ui) fn open_find_bar(&mut self, show_replace: bool) {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            self.terminal_layout.mode = TerminalMode::Split;
            self.sync_preview_for_active_doc();
            self.sync_terminal_sizes();
        }
        let mut switched_from_preview = None;
        if let Some(doc) = self.store.active_mut() {
            if doc.showing_preview
                && doc
                    .preview_kind
                    .map(|k| k.is_text_backed())
                    .unwrap_or(false)
            {
                let _ = doc.ensure_text_loaded();
                doc.showing_preview = false;
                switched_from_preview = Some(doc.id);
            }
        }
        if let Some(id) = switched_from_preview {
            self.teardown_webview();
            self.schedule_doc_background_tasks(id);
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

    pub(in crate::ui) fn open_project_search(&mut self, focus_replace: bool) {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            self.terminal_layout.mode = TerminalMode::Split;
        }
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
        self.sync_terminal_sizes();
    }

    pub(in crate::ui) fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let primary = has_primary_modifier(&ks.modifiers);
        let key = ks.key.as_str();

        // Dismiss open floating popup menu on Esc (or before handling other keys).
        if self.popup_menu.is_some() {
            self.close_popups();
            if key == "escape" {
                cx.notify();
                return;
            }
        }

        // Modal input takes absolute priority.
        if self.modal.is_some() {
            self.handle_modal_key(event, cx);
            cx.notify();
            return;
        }

        let context = if self.focus_region == FocusRegion::Terminal {
            KeyContext::Terminal
        } else {
            KeyContext::Workspace
        };
        let chord = KeyChord {
            key,
            primary,
            shift: ks.modifiers.shift,
            alt: ks.modifiers.alt,
        };
        if let Some(cmd) = keymap::resolve(chord, context) {
            self.execute_command(cmd, window, cx);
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

    fn execute_command(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            Command::QuickOpen => self.open_quick_open_modal(window, cx),
            Command::GoToLine => self.open_goto_line_modal(window, cx),
            Command::OpenFolder => {
                self.pick_folder_dialog(false, cx);
                return;
            }
            Command::OpenProjectInNewWindow => {
                self.pick_folder_dialog(true, cx);
                return;
            }
            Command::OpenFile => {
                self.pick_file_dialog(cx);
                return;
            }
            Command::Save => self.save_active_manual(false),
            Command::CloseTab => {
                if let Some(id) = self.store.active_id {
                    self.close_doc(id);
                } else if let Some(&tid) = self.console_layout.current() {
                    self.close_terminal(tid, false);
                }
            }
            Command::ToggleSidebar => self.toggle_sidebar(),
            Command::ToggleTerminalPanel => self.toggle_terminal_panel(),
            Command::ToggleTerminalMaximized => self.toggle_maximized(),
            Command::SplitTerminal(axis) => self.split_terminal(axis),
            Command::OpenSidePreview => self.pick_side_preview(cx),
            Command::CloseSidePreview => self.close_side_preview(),
            Command::ReloadSidePreview => self.reload_side_preview(cx),
            Command::ToggleSideSource => self.toggle_side_source(),
            Command::ZoomTerminal => self.zoom_terminal(),
            Command::FocusPane(direction) => {
                self.console_layout.focus(direction, self.pane_bounds());
                self.sync_terminal_sizes();
            }
            Command::NewTerminal => self.spawn_terminal(None),
            Command::CloseTerminal => {
                if let Some(&id) = self.console_layout.current() {
                    self.close_terminal(id, false);
                }
            }
            Command::ToggleTerminalFocus => {
                if self.focus_region == FocusRegion::Terminal {
                    self.focus_region = FocusRegion::Editor;
                    if self.terminal_layout.mode == TerminalMode::Expanded {
                        self.terminal_layout.mode = TerminalMode::Split;
                        self.sync_preview_for_active_doc();
                        self.sync_terminal_sizes();
                    }
                } else {
                    if self.terminal_layout.mode == TerminalMode::Hidden {
                        self.terminal_layout.mode = TerminalMode::Split;
                    }
                    self.focus_region = FocusRegion::Terminal;
                    self.sync_preview_for_active_doc();
                    self.sync_terminal_sizes();
                }
            }
            Command::Find => self.open_find_bar(false),
            Command::Replace => self.open_find_bar(true),
            Command::FindNext => self.jump_find_match(true),
            Command::FindPrevious => self.jump_find_match(false),
            Command::ProjectFind => self.open_project_search(false),
            Command::ProjectReplace => self.open_project_search(true),
            Command::TogglePreview => self.toggle_preview_mode(),
            Command::NextTab => self.cycle_document_tab(false),
            Command::PreviousTab => self.cycle_document_tab(true),
            Command::Quit => {
                let mut to_drop = Vec::new();
                self.prepare_for_window_close(&mut to_drop);
                drop(to_drop);
                cx.quit();
                return;
            }
        }
        cx.notify();
    }

    fn cycle_document_tab(&mut self, reverse: bool) {
        let len = self.store.documents.len();
        if len <= 1 {
            return;
        }
        let Some(active) = self.store.active_id else {
            return;
        };
        let Some(idx) = self.store.documents.iter().position(|d| d.id == active) else {
            return;
        };
        let next_idx = if reverse {
            (idx + len - 1) % len
        } else {
            (idx + 1) % len
        };
        let next_id = self.store.documents[next_idx].id;
        self.activate_tab(next_id);
    }
}
