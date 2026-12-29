//! Project-level workflow: switching the project folder, the background file index used by
//! quick open, Git refresh, native open dialogs and project-wide replace.

use super::{open_new_rio_window, RioWorkspace};
use crate::core::layout::TerminalMode;
use crate::core::path_util::platform_path_key;
use crate::core::search::{IndexedFile, ProjectSearch, SearchHit};
use crate::services::BgMessage;
use crate::ui::state::{FocusRegion, ModalKind};
use gpui::{Context, PathPromptOptions};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

impl RioWorkspace {
    /// Makes `folder` the project root: saves and closes all documents, restarts watchers,
    /// Git discovery and the file index, and replaces all terminals with a fresh shell.
    pub(in crate::ui) fn open_project_folder(&mut self, folder: PathBuf) {
        self.flush_all_dirty_sync();
        self.store.close_all();
        self.teardown_webview();
        self.git_svc.clear();
        self.search_svc.cancel_active();
        self.project_files.clear();
        self.editor_scroll_lines.clear();
        self.editor_scroll_x.clear();
        self.project_root = Some(folder.clone());
        self.prefs.last_folder = Some(folder.clone());
        self.prefs.save();

        self.explorer_scroll = 0;
        self.search_svc.scroll = 0;
        let nested_git_dirs = self.tree.reset(folder.clone());
        self.fs_watch.watch_root(folder.clone());
        self.git_svc.discover_for(&folder, &self.bg_tx);
        for dir in nested_git_dirs {
            self.git_svc.discover_for(&dir, &self.bg_tx);
        }
        self.refresh_project_files_index();

        self.terminate_all_terminals();
        self.next_term_number = 1;
        self.spawn_terminal(None);
        if self.terminal_layout.mode != TerminalMode::Hidden {
            self.focus_region = FocusRegion::Terminal;
        }
    }

    /// Rebuilds the quick-open file list on a background thread, cancelling any previous scan.
    pub(in crate::ui) fn refresh_project_files_index(&mut self) {
        self.project_files_cancel.store(true, Ordering::Release);
        let Some(root) = self.project_root.clone() else {
            self.project_files.clear();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.project_files_cancel = cancel.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let raw_files = ProjectSearch::list_all_files(&root, &cancel);
            if !cancel.load(Ordering::Acquire) {
                let files = raw_files
                    .into_iter()
                    .map(|p| IndexedFile::new(p, Some(&root)))
                    .collect();
                let _ = tx.send(BgMessage::ProjectFilesIndexed { root, files });
            }
        });
    }

    pub(in crate::ui) fn refresh_all_git(&mut self) {
        self.git_svc
            .refresh_all(self.project_root.as_deref(), &self.bg_tx);
    }

    /// Shows the native folder picker. With `new_window`, every chosen folder opens in its own
    /// window; otherwise the first folder replaces the current project (after confirmation if a
    /// terminal is still running a task).
    pub(in crate::ui) fn pick_folder_dialog(&mut self, new_window: bool, cx: &mut Context<Self>) {
        let prompt = if new_window {
            "打开新项目"
        } else {
            "选择项目文件夹"
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: new_window,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            if new_window {
                cx.update(|app| {
                    for folder in paths.into_iter().filter(|p| p.is_dir()) {
                        open_new_rio_window(Some(folder), app);
                    }
                });
            } else if let Some(folder) = paths.into_iter().find(|p| p.is_dir()) {
                let _ = this.update(cx, |ws, cx| {
                    ws.request_switch_project(folder);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Switches to `folder`, asking for confirmation first when a terminal task would be killed.
    fn request_switch_project(&mut self, folder: PathBuf) {
        let has_running_task = self.terminals.values().any(|t| t.has_running_task());
        if has_running_task && self.project_root.is_some() {
            self.popup_menu = None;
            if self.focus_region != FocusRegion::Modal {
                self.pre_modal_focus = Some(self.focus_region);
            }
            self.modal = Some(ModalKind::ConfirmSwitchProject { folder });
            self.modal_select_all = false;
            self.focus_region = FocusRegion::Modal;
            self.sync_preview_for_active_doc();
        } else {
            self.open_project_folder(folder);
        }
    }

    pub(in crate::ui) fn pick_file_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("打开文件".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            if let Some(file) = paths.into_iter().find(|p| p.is_file()) {
                let _ = this.update(cx, |ws, cx| {
                    ws.open_file(file, true);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(in crate::ui) fn trigger_project_search(&mut self) {
        self.search_svc
            .trigger_now(self.project_root.clone(), &self.store, &self.bg_tx);
    }

    /// Replaces all `hits` on disk. Files with unsaved or conflicting edits in Rio are skipped
    /// so a project replace can never clobber in-editor work.
    pub(in crate::ui) fn execute_project_replace(&mut self, hits: &[SearchHit], replacement: &str) {
        let protected: HashSet<_> = self
            .store
            .documents
            .iter()
            .filter(|d| d.persistence.dirty || d.persistence.conflict)
            .map(|d| platform_path_key(&d.path))
            .collect();
        let report = ProjectSearch::replace(hits, replacement, &protected);
        let mut reloaded = Vec::new();
        for written in &report.written {
            if let Some(doc) = self
                .store
                .find_by_path(written)
                .and_then(|id| self.store.get_mut(id))
            {
                if doc.reload_from_disk().is_ok() {
                    reloaded.push(doc.id);
                }
            }
        }
        // Re-highlight reloaded documents; otherwise stale spans would paint the new text.
        for id in reloaded {
            self.schedule_doc_background_tasks(id);
        }
        self.show_toast(format!(
            "已替换 {} 处（{} 个文件写入，{} 个跳过）",
            report.count,
            report.written.len(),
            report.skipped.len()
        ));
        self.refresh_all_git();
        self.trigger_project_search();
    }
}
