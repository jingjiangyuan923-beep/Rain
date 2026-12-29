//! Floating overlay lifecycle, quick-open fuzzy matching, and modal submission logic.
//!
//! Sub-modules:
//! - [`modals`]: Modal dialog cards (Quick Open, Go to Line, file create/rename, confirmations)
//! - [`top_menus`]: Top menu bar dropdowns (`文件`, `编辑`, `查找`, `显示`, `终端`)
//! - [`context_menus`]: Explorer and Terminal right-click context menus

#![cfg(feature = "ui")]

mod context_menus;
mod modals;
mod top_menus;

use crate::core::files::{create_entry, is_unchanged_rename, rename_entry};
use crate::core::formats::PreviewKind;
use crate::core::keymap::parse_goto_line_col;
use crate::core::layout::TerminalMode;
use crate::core::stocks::StockSymbol;
use crate::editor::document::DocumentBody;
use crate::platform::move_to_trash;
use crate::services::BgMessage;
use crate::ui::state::{FocusRegion, ModalKind, PopupMenu};
use crate::ui::workspace::RioWorkspace;
use gpui::{Context, Window};
use std::path::PathBuf;
use std::thread;

/// Maximum ranked candidates retained by the Quick Open palette (rendered in a 10-row window).
const QUICK_OPEN_MAX_RESULTS: usize = 64;

impl RioWorkspace {
    pub(in crate::ui) fn open_modal(
        &mut self,
        modal: ModalKind,
        select_all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = None;
        if self.focus_region != FocusRegion::Modal {
            self.pre_modal_focus = Some(self.focus_region);
        }
        self.modal = Some(modal);
        self.modal_select_all = select_all;
        self.focus_region = FocusRegion::Modal;
        self.reclaim_focus(window, cx);
        self.sync_preview_for_active_doc();
    }

    pub(in crate::ui) fn dismiss_modal(&mut self) {
        self.modal = None;
        self.modal_select_all = false;
        self.restore_focus_after_modal();
        self.sync_preview_for_active_doc();
    }

    fn restore_focus_after_modal(&mut self) {
        let preferred = self.pre_modal_focus.take().unwrap_or(FocusRegion::Editor);
        self.focus_region = if preferred == FocusRegion::Editor
            && self.store.active().is_none()
            && self.terminal_layout.mode != TerminalMode::Hidden
        {
            FocusRegion::Terminal
        } else if preferred == FocusRegion::Modal {
            FocusRegion::Editor
        } else {
            preferred
        };
    }

    pub(in crate::ui) fn open_popup(
        &mut self,
        popup: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.popup_menu = Some(popup);
        self.reclaim_focus(window, cx);
        self.sync_preview_for_active_doc();
    }

    pub(in crate::ui) fn close_popups(&mut self) {
        if self.popup_menu.is_some() {
            self.popup_menu = None;
            self.sync_preview_for_active_doc();
        }
    }

    pub(in crate::ui) fn open_new_entry_modal(
        &mut self,
        parent: PathBuf,
        is_folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = if is_folder {
            "未命名文件夹".to_string()
        } else {
            "未命名.txt".to_string()
        };
        self.open_modal(
            ModalKind::NewEntry {
                parent,
                is_folder,
                input: initial,
                error: None,
            },
            true,
            window,
            cx,
        );
    }

    pub(in crate::ui) fn open_rename_entry_modal(
        &mut self,
        source: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial = source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        self.open_modal(
            ModalKind::RenameEntry {
                source,
                input: initial,
                error: None,
            },
            true,
            window,
            cx,
        );
    }

    pub(in crate::ui) fn quick_open_matches(&self, query: &str) -> Vec<(PathBuf, String)> {
        let query_lower = query.trim().to_lowercase();
        let mut scored: Vec<(i32, usize)> = self
            .project_files
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let score = entry.score_lowered_query(&query_lower)?;
                Some((score, idx))
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0).then_with(|| {
                self.project_files[a.1]
                    .rel
                    .len()
                    .cmp(&self.project_files[b.1].rel.len())
            })
        });
        scored
            .into_iter()
            .take(QUICK_OPEN_MAX_RESULTS)
            .map(|(_, idx)| {
                let entry = &self.project_files[idx];
                (entry.path.clone(), entry.rel.clone())
            })
            .collect()
    }

    pub(in crate::ui) fn submit_modal(&mut self) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            ModalKind::About => {}
            ModalKind::QuickOpen { input, selected } => {
                let matches = self.quick_open_matches(&input);
                if let Some((path, _)) = matches
                    .get(selected.min(matches.len().saturating_sub(1)))
                    .cloned()
                {
                    self.pre_modal_focus = None;
                    self.open_file(path, true);
                }
            }
            ModalKind::GoToLine { input, .. } => match parse_goto_line_col(&input) {
                Some((line, col)) => {
                    if let Some(doc_id) = self.store.active_id {
                        if let Some(doc) = self.store.get_mut(doc_id) {
                            match &mut doc.body {
                                DocumentBody::Text { buffer, .. } => {
                                    buffer.move_to_line_col(line, col, false);
                                }
                                DocumentBody::LargeReadOnly(view) => {
                                    let target = line
                                        .saturating_sub(1)
                                        .min(view.line_count().saturating_sub(1));
                                    self.editor_scroll_lines.insert(doc_id, target);
                                }
                                DocumentBody::FilePreview => {}
                            }
                        }
                        self.center_cursor_in_viewport(doc_id);
                        self.pre_modal_focus = None;
                        self.focus_region = FocusRegion::Editor;
                    }
                }
                None => {
                    self.modal = Some(ModalKind::GoToLine {
                        input,
                        error: Some("请输入有效行号或 行:列（如 42 或 42:10）".into()),
                    });
                    return;
                }
            },
            ModalKind::Stocks { input, .. } => match StockSymbol::parse_list(&input) {
                Some(symbols) => {
                    self.stock_svc.set_symbols(symbols);
                    self.prefs.stock_codes = input.trim().to_string();
                    self.prefs.save();
                }
                None => {
                    self.modal = Some(ModalKind::Stocks {
                        input,
                        error: Some("最多输入 3 个不重复的股票代码（如 600519 00700 AAPL）".into()),
                    });
                    return;
                }
            },
            ModalKind::NewEntry {
                parent,
                is_folder,
                input,
                ..
            } => match create_entry(&parent, input.trim(), is_folder) {
                Ok(created) => {
                    let git_dirs = self.tree.expand_and_reveal(&parent, Some(&created));
                    for g in git_dirs {
                        self.git_svc.discover_for(&g, &self.bg_tx);
                    }
                    self.refresh_all_git();
                    self.refresh_project_files_index();
                    let should_open = !is_folder
                        && PreviewKind::from_path(&created)
                            .map(|k| k.is_text_backed())
                            .unwrap_or(true);
                    self.pre_modal_focus = None;
                    if should_open {
                        self.open_file(created, true);
                    } else {
                        self.focus_region = FocusRegion::Explorer;
                    }
                }
                Err(e) => {
                    self.modal = Some(ModalKind::NewEntry {
                        parent,
                        is_folder,
                        input,
                        error: Some(e.to_string()),
                    });
                    return;
                }
            },
            ModalKind::RenameEntry { source, input, .. } => {
                let trimmed = input.trim();
                // Pure no-op when the user submits the exact existing filename without changes.
                if !is_unchanged_rename(&source, trimmed) {
                    self.flush_all_dirty_sync();
                    match rename_entry(&source, trimmed) {
                        Ok(target) => {
                            self.store.relocate_prefix(&source, Some(&target));
                            let parent = target.parent().unwrap_or(&target).to_path_buf();
                            let git_dirs = self.tree.expand_and_reveal(&parent, Some(&target));
                            for g in git_dirs {
                                self.git_svc.discover_for(&g, &self.bg_tx);
                            }
                            if let Some(active) = self.store.active_id {
                                self.schedule_doc_background_tasks(active);
                            }
                            self.refresh_all_git();
                            self.refresh_project_files_index();
                        }
                        Err(e) => {
                            self.modal = Some(ModalKind::RenameEntry {
                                source,
                                input,
                                error: Some(e.to_string()),
                            });
                            return;
                        }
                    }
                }
            }
            ModalKind::RenameTerminal { term_id, input } => {
                if let Some(term) = self.terminals.get_mut(&term_id) {
                    let trimmed = input.trim();
                    term.custom_name = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    };
                }
            }
            ModalKind::ConfirmDelete { path } => {
                self.flush_all_dirty_sync();
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let error = move_to_trash(&path).err();
                    let _ = tx.send(BgMessage::TrashDone { path, error });
                });
            }
            ModalKind::ConfirmReplaceAll { hits, replacement } => {
                self.execute_project_replace(&hits, &replacement);
            }
            ModalKind::ConfirmCloseTerminal { term_id } => {
                self.close_terminal(term_id, true);
            }
            ModalKind::ConfirmSwitchProject { folder } => {
                self.pre_modal_focus = None;
                self.open_project_folder(folder);
            }
        }
        self.modal_select_all = false;
        if self.focus_region == FocusRegion::Modal {
            self.restore_focus_after_modal();
        } else {
            self.pre_modal_focus = None;
        }
        self.sync_preview_for_active_doc();
    }
}
