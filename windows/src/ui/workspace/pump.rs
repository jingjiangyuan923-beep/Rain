//! Background event pump: an adaptive ticker drains the unified [`BgMessage`] bus, terminal
//! PTY updates and WebView2 IPC, and drives debounced work (autosave, project search,
//! terminal resize, file-system notifications, toast expiry).
//!
//! WebView2 hosts are created and destroyed strictly *outside* `this.update(..)` so Win32
//! message pumping inside WebView2 never re-enters GPUI while `App` is borrowed.

use super::RioWorkspace;
use crate::core::persistence::SaveOutcome;
use crate::editor::document::DocumentBody;
use crate::preview::bridge::BridgeEvent;
use crate::preview::webview::PreviewWebHost;
use crate::services::BgMessage;
use crate::ui::state::PendingWebViewCreate;
use gpui::Context;
use std::time::{Duration, Instant};

/// Tick interval while there is (or recently was) work to do.
const ACTIVE_TICK: Duration = Duration::from_millis(20);
/// Tick interval once the workspace has been idle for [`IDLE_AFTER_TICKS`] ticks.
const IDLE_TICK: Duration = Duration::from_millis(100);
const IDLE_AFTER_TICKS: u32 = 25;

/// Quiet period after the last edit before the document is autosaved.
const AUTOSAVE_DEBOUNCE: Duration = Duration::from_secs(1);
/// How long a transient toast stays visible.
const TOAST_TTL: Duration = Duration::from_secs(4);
/// Minimum spacing between ConPTY resizes while a splitter is being dragged.
const TERMINAL_RESIZE_THROTTLE: Duration = Duration::from_millis(60);

impl RioWorkspace {
    /// Spawns the per-window ticker task. It stops automatically once the entity is released.
    pub(super) fn spawn_background_ticker(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut idle_ticks: u32 = 0;
            loop {
                let wait = if idle_ticks < IDLE_AFTER_TICKS {
                    ACTIVE_TICK
                } else {
                    IDLE_TICK
                };
                cx.background_executor().timer(wait).await;

                let mut to_drop: Vec<PreviewWebHost> = Vec::new();
                let mut to_create: Option<PendingWebViewCreate> = None;
                let mut active_work = false;
                let alive = this
                    .update(cx, |ws, cx| {
                        let mut changed = ws.poll_background_work();
                        changed |= ws.poll_side_preview(cx);
                        if !ws.pending_webview_drops.is_empty() {
                            to_drop.append(&mut ws.pending_webview_drops);
                            active_work = true;
                        }
                        if let Some(req) = ws.pending_webview_create.take() {
                            if let Some(old) = ws.webview_host.take() {
                                old.pause_media();
                                old.set_visible(false);
                                to_drop.push(old);
                            }
                            to_create = Some(req);
                            changed = true;
                            active_work = true;
                        }
                        active_work |= changed || ws.has_pending_timed_work();
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
                idle_ticks = if active_work {
                    0
                } else {
                    idle_ticks.saturating_add(1)
                };

                drop(to_drop);
                if let Some(req) = to_create {
                    let result = PreviewWebHost::create(
                        req.parent_handle,
                        req.bounds,
                        req.target.clone(),
                        req.source_text.as_deref(),
                    );
                    let mut stale: Option<PreviewWebHost> = None;
                    let _ = this.update(cx, |ws, cx| {
                        stale = ws.install_created_webview(req.gen, result);
                        cx.notify();
                    });
                    drop(stale);
                }
            }
        })
        .detach();
    }

    /// Whether a debounce/throttle timer or live preview needs the fast tick rate.
    fn has_pending_timed_work(&self) -> bool {
        self.last_edit_at.is_some()
            || self.fs_watch.has_pending()
            || self.search_svc.has_pending_debounce()
            || self.term_resize_deferred
            || self.webview_host.is_some()
            || self.toast.is_some()
            || self.terminals.values().any(|t| t.has_pending_sync())
    }

    /// Runs one pump iteration; returns `true` when the UI needs a repaint.
    fn poll_background_work(&mut self) -> bool {
        let mut dirty_ui = false;

        while let Ok(msg) = self.bg_rx.try_recv() {
            self.handle_bg_message(msg);
            dirty_ui = true;
        }
        dirty_ui |= self.drain_terminal_updates();
        dirty_ui |= self.drain_webview_events();
        dirty_ui |= self.poll_timers();
        dirty_ui
    }

    /// Applies a single background-worker result to workspace state.
    pub(super) fn handle_bg_message(&mut self, msg: BgMessage) {
        match msg {
            BgMessage::FileLoaded {
                path,
                focus_editor,
                result,
            } => match result {
                Ok(doc) => {
                    let doc_id = self.store.insert_loaded(doc);
                    self.toast = None;
                    self.finish_doc_activation(doc_id, &path, focus_editor);
                }
                Err(err) => self.show_toast(format!("无法打开文件：{err}")),
            },
            BgMessage::ProjectFilesIndexed { root, files } => {
                if self.project_root.as_deref() == Some(root.as_path()) {
                    self.project_files = files;
                }
            }
            BgMessage::SyntaxDone {
                doc_id,
                version,
                spans,
            } => {
                if let Some(DocumentBody::Text {
                    buffer,
                    highlights,
                    highlight_version,
                    ..
                }) = self.store.get_mut(doc_id).map(|d| &mut d.body)
                {
                    // Drop stale results: the buffer changed after the snapshot was taken.
                    if buffer.version == version {
                        *highlights = spans;
                        *highlight_version = version;
                    }
                }
            }
            BgMessage::LargeIndexDone { doc_id, index } => {
                if let Some(DocumentBody::LargeReadOnly(view)) =
                    self.store.get_mut(doc_id).map(|d| &mut d.body)
                {
                    view.index = index;
                }
            }
            BgMessage::SaveDone {
                doc_id,
                saved_version,
                automatic,
                outcome,
            } => self.on_save_done(doc_id, saved_version, automatic, outcome),
            BgMessage::GitUpdated { root, status } => {
                self.git_svc.on_updated(root, status, &self.bg_tx);
            }
            BgMessage::SearchDone { ticket, results } => {
                self.search_svc.on_done(ticket, results);
            }
            BgMessage::StockUpdated { code, quote } => {
                self.stock_svc.on_updated(code, quote);
            }
            BgMessage::TrashDone { path, error } => {
                if let Some(e) = error {
                    self.show_toast(format!("移到回收站失败：{e}"));
                } else {
                    self.store.relocate_prefix(&path, None);
                    self.tree.refresh_expanded();
                    self.refresh_all_git();
                    self.refresh_project_files_index();
                    self.sync_preview_for_active_doc();
                }
            }
            BgMessage::ImportDone { dir, last } => {
                let reveal = last.as_ref().map(|(p, _)| p.as_path());
                self.tree.expand_and_reveal(&dir, reveal);
                self.refresh_all_git();
                self.refresh_project_files_index();
                if let Some(to_open) = self.pending_imports.finish(last) {
                    self.open_file(to_open, true);
                }
            }
        }
    }

    fn on_save_done(
        &mut self,
        doc_id: u64,
        saved_version: u64,
        automatic: bool,
        outcome: SaveOutcome,
    ) {
        let written = matches!(outcome, SaveOutcome::Written(_));
        let mut should_recheck = false;
        if let Some(doc) = self.store.get_mut(doc_id) {
            if let Some(buf) = doc.text_buffer() {
                let unchanged = buf.version == saved_version;
                doc.persistence
                    .apply_save_outcome_versioned(outcome, automatic, unchanged);
                if doc.persistence.dirty && !doc.persistence.conflict {
                    // Edits landed while the save was in flight: schedule another autosave.
                    self.last_edit_at = Some((doc_id, Instant::now()));
                }
                should_recheck = std::mem::take(&mut doc.persistence.check_after_save);
            }
        }
        if should_recheck {
            self.check_open_documents_disk();
        }
        if written {
            self.refresh_all_git();
        }
    }

    /// Refreshes snapshots of terminals whose PTY produced output and closes exited shells.
    fn drain_terminal_updates(&mut self) -> bool {
        let mut dirty_ui = false;
        let mut exited_ids = Vec::new();
        for (&id, term) in self.terminals.iter_mut() {
            if term.take_dirty() {
                let snap = term.snapshot();
                if snap.exited {
                    exited_ids.push(id);
                }
                self.term_snapshots.insert(id, snap);
                dirty_ui = true;
            }
        }
        for id in exited_ids {
            self.close_terminal(id, true);
        }
        dirty_ui
    }

    /// Applies WebView2 IPC messages from the Markdown and Office editors.
    fn drain_webview_events(&mut self) -> bool {
        let Some(host) = self.webview_host.as_mut() else {
            return false;
        };
        let events = host.drain_events();
        if events.is_empty() {
            return false;
        }
        let target_doc = host.target.doc_id;
        let office_state = host
            .office_session
            .as_ref()
            .map(|s| (s.dirty(), s.conflict));

        for ev in events {
            match ev {
                BridgeEvent::MarkdownChange(payload) => {
                    let composing = payload
                        .get("composing")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let Some(text) = payload.get("text").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    if composing {
                        continue;
                    }
                    let Some(doc) = self.store.get_mut(target_doc) else {
                        continue;
                    };
                    let Some(buf) = doc.text_buffer_mut() else {
                        continue;
                    };
                    if !buf.equals_str(text) {
                        let len = buf.len_bytes();
                        buf.replace_byte_range(0..len, text);
                        doc.persistence.mark_modified(text);
                        self.last_edit_at = Some((target_doc, Instant::now()));
                    }
                }
                BridgeEvent::OfficeEvent(_) => {
                    if let (Some(doc), Some((dirty, conflict))) =
                        (self.store.get_mut(target_doc), office_state)
                    {
                        doc.persistence.dirty = dirty;
                        doc.persistence.conflict = conflict;
                    }
                }
            }
        }
        true
    }

    /// Fires debounced and periodic work whose deadline has passed.
    fn poll_timers(&mut self) -> bool {
        let mut dirty_ui = false;

        // Debounced autosave, paused while an IME composition is in progress.
        if self.ime_marked.is_none() {
            if let Some((doc_id, at)) = self.last_edit_at {
                if at.elapsed() >= AUTOSAVE_DEBOUNCE {
                    self.last_edit_at = None;
                    self.trigger_autosave_for(doc_id);
                    dirty_ui = true;
                }
            }
        }

        if self
            .search_svc
            .poll_debounce(self.project_root.clone(), &self.store, &self.bg_tx)
        {
            dirty_ui = true;
        }

        // Flush a ConPTY resize deferred while a splitter drag was throttled.
        if self.term_resize_deferred
            && (self.dragging.is_none()
                || self.last_term_resize_at.elapsed() >= TERMINAL_RESIZE_THROTTLE)
        {
            self.sync_terminal_sizes();
        }

        // Debounced and noise-filtered file-system notifications.
        if self.fs_watch.poll_ready() {
            self.tree.refresh_expanded();
            self.refresh_all_git();
            self.refresh_project_files_index();
            self.check_open_documents_disk();
            dirty_ui = true;
        }

        // Periodic 微指标 quote polling.
        self.stock_svc.poll_if_due(&self.bg_tx);

        if let Some((_, at)) = &self.toast {
            if at.elapsed() >= TOAST_TTL {
                self.toast = None;
                dirty_ui = true;
            }
        }

        dirty_ui
    }
}
