//! Document lifecycle: opening (instant for small files, background thread for large ones),
//! debounced autosave, manual/synchronous saves, closing, source/preview toggling and
//! reacting to external changes on disk.

use super::RioWorkspace;
use crate::core::fingerprint::FileFingerprint;
use crate::core::formats::PreviewKind;
use crate::core::layout::TerminalMode;
use crate::core::persistence::{DocumentPersistence, ExternalDiskAction, SaveOutcome};
use crate::editor::document::{DocumentBody, OpenDocument};
use crate::editor::large_file::SparseLineIndex;
use crate::services::BgMessage;
use crate::ui::state::FocusRegion;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

/// Plain-text files above this size load on a background thread so opening even 100 MB+
/// user-chosen files never blocks the UI frame loop.
const ASYNC_OPEN_BYTES: u64 = 2 * 1024 * 1024;

/// Upper bound for waiting on in-flight background autosaves before a synchronous save.
const SAVE_SETTLE_TIMEOUT: Duration = Duration::from_secs(1);

/// Writes the document's current text synchronously (verified against the last known disk
/// fingerprint unless `allow_overwrite_conflict`) and records the outcome. Returns `None` for
/// documents without an editable text buffer.
fn write_document_now(
    doc: &mut OpenDocument,
    automatic: bool,
    allow_overwrite_conflict: bool,
) -> Option<SaveOutcome> {
    let text = doc.text_buffer()?.to_string_full();
    let outcome = DocumentPersistence::perform_verified_write(
        &doc.path,
        doc.persistence.base_fingerprint.as_ref(),
        &text,
        doc.persistence.has_bom,
        doc.persistence.line_ending,
        allow_overwrite_conflict,
    );
    doc.persistence
        .apply_save_outcome(outcome.clone(), automatic, &text);
    Some(outcome)
}

impl RioWorkspace {
    /// Opens `path` in a tab (or focuses the existing tab).
    pub(in crate::ui) fn open_file(&mut self, path: PathBuf, focus_editor: bool) {
        if let Some(prev) = self.store.active_id {
            self.trigger_autosave_for(prev);
        }
        if let Some(host) = &self.webview_host {
            host.pause_media();
        }

        let canonical = fs::canonicalize(&path).unwrap_or(path);
        if let Some(existing) = self.store.find_by_path(&canonical) {
            self.store.select(existing);
            self.finish_doc_activation(existing, &canonical, focus_editor);
            return;
        }

        let is_preview = PreviewKind::from_path(&canonical).is_some_and(|k| k.uses_file_preview());
        let file_len = fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);

        if !is_preview && file_len > ASYNC_OPEN_BYTES {
            let name = canonical
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("文件");
            let mb = file_len as f64 / (1024.0 * 1024.0);
            self.show_toast(format!("正在后台载入 {name}（{mb:.1} MB）…"));
            let tx = self.bg_tx.clone();
            thread::spawn(move || {
                let result = OpenDocument::load_from_disk(0, canonical.clone()).map(Box::new);
                let _ = tx.send(BgMessage::FileLoaded {
                    path: canonical,
                    focus_editor,
                    result,
                });
            });
            return;
        }

        match self.store.open_or_focus(canonical.clone()) {
            Ok(doc_id) => self.finish_doc_activation(doc_id, &canonical, focus_editor),
            Err(err) => self.show_toast(format!("无法打开文件：{err}")),
        }
    }

    /// Switches to an already open tab: autosaves the tab being left, focuses the editor and
    /// makes sure highlighting/preview of the new tab are current.
    pub(in crate::ui) fn activate_tab(&mut self, doc_id: u64) {
        if let Some(prev) = self.store.active_id.filter(|&prev| prev != doc_id) {
            self.trigger_autosave_for(prev);
        }
        if !self.store.select(doc_id) {
            return;
        }
        self.focus_region = FocusRegion::Editor;
        self.schedule_doc_background_tasks(doc_id);
        self.sync_preview_for_active_doc();
    }

    pub(super) fn finish_doc_activation(&mut self, doc_id: u64, path: &Path, focus_editor: bool) {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            self.terminal_layout.mode = TerminalMode::Split;
            self.sync_terminal_sizes();
        }
        if let Some(parent) = path.parent() {
            self.git_svc.discover_for(parent, &self.bg_tx);
        }
        self.schedule_doc_background_tasks(doc_id);
        if focus_editor {
            self.focus_region = FocusRegion::Editor;
        }
        self.sync_preview_for_active_doc();
    }

    /// Queues syntax highlighting for stale text documents and the full line index scan for
    /// large read-only documents.
    pub(in crate::ui) fn schedule_doc_background_tasks(&mut self, doc_id: u64) {
        let Some(doc) = self.store.get(doc_id) else {
            return;
        };
        match &doc.body {
            DocumentBody::Text {
                buffer,
                grammar: Some(grammar),
                highlight_version,
                ..
            } => {
                if *highlight_version != buffer.version {
                    self.syntax_svc
                        .submit(doc_id, buffer.version, *grammar, buffer.snapshot());
                }
            }
            DocumentBody::LargeReadOnly(view) if !view.index.complete => {
                let mmap = view.mmap_handle();
                let tx = self.bg_tx.clone();
                thread::spawn(move || {
                    let cancel = AtomicBool::new(false);
                    if let Some(index) = SparseLineIndex::scan_full(&mmap, &cancel) {
                        let _ = tx.send(BgMessage::LargeIndexDone { doc_id, index });
                    }
                });
            }
            _ => {}
        }
    }

    /// Starts a verified background save of a dirty, conflict-free document.
    pub(in crate::ui) fn trigger_autosave_for(&mut self, doc_id: u64) {
        let Some(doc) = self.store.get_mut(doc_id) else {
            return;
        };
        let p = &doc.persistence;
        if !p.dirty || p.conflict || p.pending_save {
            return;
        }
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        // Take an O(1) Rope snapshot on the UI thread; string materialization and SHA-256
        // verification run exclusively on the background worker thread.
        let snapshot = buf.snapshot();
        let saved_version = buf.version;
        let path = doc.path.clone();
        let expected = doc.persistence.base_fingerprint.clone();
        let has_bom = doc.persistence.has_bom;
        let ending = doc.persistence.line_ending;
        doc.persistence.pending_save = true;
        let tx = self.bg_tx.clone();

        thread::spawn(move || {
            let text = snapshot.to_string();
            let outcome = DocumentPersistence::perform_verified_write(
                &path,
                expected.as_ref(),
                &text,
                has_bom,
                ending,
                false,
            );
            let _ = tx.send(BgMessage::SaveDone {
                doc_id,
                saved_version,
                automatic: true,
                outcome,
            });
        });
    }

    /// Waits (bounded) for in-flight background autosaves to report back, so a following
    /// synchronous save verifies against the fingerprint the autosave just wrote instead of
    /// misreporting a disk conflict — or, on close, losing the latest edits.
    fn settle_pending_saves(&mut self) {
        let deadline = Instant::now() + SAVE_SETTLE_TIMEOUT;
        while self
            .store
            .documents
            .iter()
            .any(|d| d.persistence.pending_save)
        {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            match self.bg_rx.recv_timeout(left) {
                Ok(msg) => self.handle_bg_message(msg),
                Err(_) => break,
            }
        }
    }

    /// Ctrl+S: saves the active document now. Office documents are flushed by their editor.
    pub(in crate::ui) fn save_active_manual(&mut self, allow_overwrite_conflict: bool) {
        let Some(doc_id) = self.store.active_id else {
            return;
        };
        if let Some(host) = &self.webview_host {
            if host.target.doc_id == doc_id && host.target.kind == PreviewKind::Office {
                host.flush_office(true);
                return;
            }
        }
        self.settle_pending_saves();
        let Some(doc) = self.store.get_mut(doc_id) else {
            return;
        };
        if !doc.persistence.dirty && !doc.persistence.conflict {
            return;
        }
        if let Some(SaveOutcome::Written(_)) =
            write_document_now(doc, false, allow_overwrite_conflict)
        {
            self.refresh_all_git();
        }
    }

    /// Synchronously saves every dirty, conflict-free document (window close, project switch).
    pub(in crate::ui) fn flush_all_dirty_sync(&mut self) {
        self.settle_pending_saves();
        for doc in &mut self.store.documents {
            if doc.persistence.dirty && !doc.persistence.conflict {
                write_document_now(doc, true, false);
            }
        }
    }

    /// Synchronously saves one dirty, conflict-free document (tab close).
    pub(in crate::ui) fn save_doc_sync(&mut self, doc_id: u64) {
        self.settle_pending_saves();
        if let Some(doc) = self.store.get_mut(doc_id) {
            if doc.persistence.dirty && !doc.persistence.conflict {
                write_document_now(doc, true, false);
            }
        }
    }

    pub(in crate::ui) fn close_doc(&mut self, doc_id: u64) {
        if let Some(host) = &self.webview_host {
            if host.target.doc_id == doc_id && host.target.kind == PreviewKind::Office {
                host.flush_office(true);
            }
        }
        self.save_doc_sync(doc_id);
        self.editor_scroll_lines.remove(&doc_id);
        self.editor_scroll_x.remove(&doc_id);
        if self.webview_host.as_ref().map(|h| h.target.doc_id) == Some(doc_id) {
            self.teardown_webview();
        }
        if self.last_edit_at.is_some_and(|(id, _)| id == doc_id) {
            self.last_edit_at = None;
        }
        self.store.close(doc_id);
        if self.store.active().is_none() && self.terminal_layout.mode != TerminalMode::Hidden {
            self.focus_region = FocusRegion::Terminal;
        }
        self.sync_preview_for_active_doc();
    }

    /// Ctrl+Shift+V: toggles between source and preview (or Office body editing).
    pub(in crate::ui) fn toggle_preview_mode(&mut self) {
        let Some(doc) = self.store.active_mut() else {
            return;
        };
        let Some(kind) = doc.preview_kind else {
            return;
        };
        if !kind.is_editable(&doc.path) {
            return;
        }
        if kind == PreviewKind::Office {
            doc.editing_office = !doc.editing_office;
            doc.showing_preview = !doc.editing_office;
        } else if doc.showing_preview {
            if let Err(e) = doc.ensure_text_loaded() {
                self.show_toast(format!("读取源码失败：{e}"));
                return;
            }
            doc.showing_preview = false;
            doc.interactive_html = false;
            let id = doc.id;
            self.teardown_webview();
            self.schedule_doc_background_tasks(id);
        } else {
            doc.showing_preview = true;
            self.sync_preview_for_active_doc();
        }
    }

    /// Re-validates open documents against disk after file-system notifications: clean
    /// documents silently reload, dirty ones are flagged as conflicts.
    pub(super) fn check_open_documents_disk(&mut self) {
        let mut reloaded = Vec::new();
        for doc in &mut self.store.documents {
            if doc.persistence.base_fingerprint.is_none() {
                continue;
            }
            if doc.persistence.pending_save {
                doc.persistence.check_after_save = true;
                continue;
            }
            // Cheap (size, mtime) token first; only hash files whose metadata changed.
            let token = DocumentPersistence::disk_version_token(&doc.path);
            if token.is_some() && token == doc.persistence.disk_token {
                continue;
            }
            let disk_fp = FileFingerprint::of_path(&doc.path);
            match doc.persistence.evaluate_external_disk(disk_fp) {
                ExternalDiskAction::ReloadFromDisk => {
                    if doc.reload_from_disk().is_ok() {
                        reloaded.push(doc.id);
                    }
                }
                ExternalDiskAction::Unchanged => {
                    doc.persistence.disk_token = token;
                }
                ExternalDiskAction::Conflict => {}
            }
        }
        let reloaded_active = self
            .store
            .active_id
            .is_some_and(|id| reloaded.contains(&id));
        // Reloading drops highlight spans, so re-highlight every reloaded document (not only
        // the active one) to avoid unhighlighted text when switching tabs later.
        for id in reloaded {
            self.schedule_doc_background_tasks(id);
        }
        if reloaded_active {
            self.sync_preview_for_active_doc();
        }
    }
}
