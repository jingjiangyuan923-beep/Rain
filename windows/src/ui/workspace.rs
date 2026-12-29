//! RioWorkspace orchestration shell — owns workspace state, wires background services
//! (`FsWatchService`, `GitService`, `SearchService`, `StockService`, `SyntaxService`),
//! coordinates document/WebView2 lifecycles, and composes focused UI view modules.

#![cfg(feature = "ui")]

use crate::core::console_layout::ConsoleLayout;
use crate::core::files::PendingImports;
use crate::core::fingerprint::FileFingerprint;
use crate::core::formats::PreviewKind;
use crate::core::layout::{SidebarLayout, TerminalLayout, TerminalMode};
use crate::core::path_util::platform_path_key;
use crate::core::persistence::{DocumentPersistence, ExternalDiskAction, SaveOutcome};
use crate::core::prefs::Preferences;
use crate::core::search::{ProjectSearch, SearchHit};
use crate::core::stocks::StockSymbol;
use crate::core::theme::{colors, font_size, fonts};
use crate::core::tree::DirectoryTreeModel;
use crate::editor::document::{DocumentBody, DocumentStore, OpenDocument};
use crate::editor::large_file::SparseLineIndex;
use crate::editor::view::FindBarState;
#[cfg(windows)]
use crate::platform::{apply_win11_window_chrome, focus_win11_window, is_win11_minimized};
use crate::preview::bridge::BridgeEvent;
use crate::preview::webview::{PreviewTarget, PreviewWebHost};
use crate::services::fs_watch::FsWatchService;
use crate::services::git_service::GitService;
use crate::services::search_service::SearchService;
use crate::services::stock_service::StockService;
use crate::services::syntax_service::SyntaxService;
use crate::services::BgMessage;
use crate::terminal::env::ShellChoice;
use crate::terminal::session::{TerminalSession, TerminalSnapshot};
use crate::ui::state::{
    DragKind, FocusRegion, ImagePreviewCache, ModalKind, PendingWebViewCreate, PopupMenu, TOP_BAR_H,
};
use crossbeam_channel::{unbounded, Receiver, Sender};
use gpui::{
    canvas, div, point, prelude::*, px, rgb, Context, ElementInputHandler, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions,
    Render, SharedString, Window,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Plain text files above this size load on a background thread so opening even 100 MB+
/// user-chosen files never blocks the UI frame loop.
const ASYNC_OPEN_BYTES: u64 = 2 * 1024 * 1024;

pub struct RioWorkspace {
    pub(super) focus_handle: FocusHandle,
    pub(super) focus_region: FocusRegion,
    pub(super) win11_chrome_applied: bool,
    pub(super) window_handle: Option<RawWindowHandle>,
    pub(super) window_size: (f32, f32),

    // Project, Explorer & Background Services
    pub(super) prefs: Preferences,
    pub(super) project_root: Option<PathBuf>,
    pub(super) project_files: Vec<PathBuf>,
    pub(super) project_files_cancel: Arc<AtomicBool>,
    pub(super) tree: DirectoryTreeModel,
    pub(super) git_svc: GitService,
    pub(super) fs_watch: FsWatchService,
    pub(super) search_svc: SearchService,
    pub(super) stock_svc: StockService,
    pub(super) syntax_svc: SyntaxService,
    pub(super) pending_imports: PendingImports,

    // Sidebar State
    pub(super) files_layout: SidebarLayout,
    pub(super) search_layout: SidebarLayout,
    pub(super) explorer_scroll: usize,
    pub(super) showing_search: bool,

    // Documents & Editor State
    pub(super) store: DocumentStore,
    pub(super) editor_scroll_lines: HashMap<u64, usize>,
    pub(super) editor_scroll_x: HashMap<u64, f32>,
    pub(super) editor_selecting_doc: Option<u64>,
    pub(super) find_bar: FindBarState,
    pub(super) find_bar_just_searched: bool,
    pub(super) find_bar_select_all: bool,
    pub(super) last_edit_at: Option<(u64, Instant)>,

    // On-Demand WebView2 & Native Image Preview
    pub(super) webview_host: Option<PreviewWebHost>,
    pub(super) pending_webview_create: Option<PendingWebViewCreate>,
    pub(super) pending_webview_drops: Vec<PreviewWebHost>,
    pub(super) webview_gen: u64,
    pub(super) preview_error: Option<String>,
    pub(super) image_cache: Option<ImagePreviewCache>,

    // Integrated Multi-Tab & Split Terminal Console
    pub(super) terminal_layout: TerminalLayout,
    pub(super) terminal_split_ratio: f32,
    pub(super) default_shell: ShellChoice,
    pub(super) console_layout: ConsoleLayout<u64>,
    pub(super) terminals: HashMap<u64, TerminalSession>,
    pub(super) term_snapshots: HashMap<u64, TerminalSnapshot>,
    pub(super) next_term_id: u64,
    pub(super) next_term_number: usize,
    pub(super) marked_copied_path: Option<PathBuf>,
    pub(super) last_term_resize_at: Instant,
    pub(super) term_resize_deferred: bool,

    // Transient UI State (Drag, IME, Popups, Modals, Toast)
    pub(super) dragging: Option<(DragKind, f32, SidebarLayout, TerminalLayout, f32)>,
    pub(super) ime_marked: Option<String>,
    pub(super) popup_menu: Option<PopupMenu>,
    pub(super) modal: Option<ModalKind>,
    pub(super) modal_select_all: bool,
    pub(super) toast: Option<(String, Instant)>,

    pub(super) bg_tx: Sender<BgMessage>,
    pub(super) bg_rx: Receiver<BgMessage>,
}

impl Focusable for RioWorkspace {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl RioWorkspace {
    pub fn new(
        initial_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let (bg_tx, bg_rx) = unbounded::<BgMessage>();
        let syntax_svc = SyntaxService::spawn(bg_tx.clone());

        // Clean native window-close hook (handles `×`, Alt+F4, taskbar close):
        // flushes all dirty docs synchronously, tears down WebView2 outside entity borrow,
        // and terminates all ConPTY sessions non-blockingly (<100ms total exit).
        let close_entity = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            if let Some(ws) = close_entity.upgrade() {
                let mut to_drop: Vec<PreviewWebHost> = Vec::new();
                ws.update(cx, |this, _cx| {
                    this.prepare_for_window_close(&mut to_drop);
                });
                drop(to_drop);
            }
            true
        });

        let prefs = Preferences::load();
        let stock_symbols = StockSymbol::parse_list(&prefs.stock_codes).unwrap_or_default();

        let mut ws = Self {
            focus_handle,
            focus_region: FocusRegion::Editor,
            win11_chrome_applied: false,
            window_handle: None,
            window_size: (1280.0, 820.0),

            prefs: prefs.clone(),
            project_root: None,
            project_files: Vec::new(),
            project_files_cancel: Arc::new(AtomicBool::new(false)),
            tree: DirectoryTreeModel::new(),
            git_svc: GitService::new(),
            fs_watch: FsWatchService::new(),
            search_svc: SearchService::new(),
            stock_svc: StockService::new(stock_symbols),
            syntax_svc,
            pending_imports: PendingImports::default(),

            files_layout: SidebarLayout::new(155.0, 228.0),
            search_layout: SidebarLayout::new(260.0, 350.0),
            explorer_scroll: 0,
            showing_search: false,

            store: DocumentStore::new(),
            editor_scroll_lines: HashMap::new(),
            editor_scroll_x: HashMap::new(),
            editor_selecting_doc: None,
            find_bar: FindBarState::default(),
            find_bar_just_searched: false,
            find_bar_select_all: false,
            last_edit_at: None,

            webview_host: None,
            pending_webview_create: None,
            pending_webview_drops: Vec::new(),
            webview_gen: 0,
            preview_error: None,
            image_cache: None,

            terminal_layout: TerminalLayout::default(),
            terminal_split_ratio: 0.5,
            default_shell: ShellChoice::from_pref(&prefs.default_shell),
            console_layout: ConsoleLayout::new(),
            terminals: HashMap::new(),
            term_snapshots: HashMap::new(),
            next_term_id: 1,
            next_term_number: 1,
            marked_copied_path: None,
            last_term_resize_at: Instant::now(),
            term_resize_deferred: false,

            dragging: None,
            ime_marked: None,
            popup_menu: None,
            modal: None,
            modal_select_all: false,
            toast: None,

            bg_tx,
            bg_rx,
        };

        if let Some(arg) = initial_path {
            if arg.is_dir() {
                ws.open_project_folder(arg);
            } else if arg.is_file() {
                if let Some(parent) = arg.parent() {
                    ws.open_project_folder(parent.to_path_buf());
                }
                ws.open_file(arg, true);
            }
        } else if let Some(last) = prefs.last_folder.clone() {
            if last.is_dir() {
                ws.open_project_folder(last);
            }
        }

        if ws.console_layout.items().is_empty() {
            ws.spawn_terminal(None);
        }
        if ws.store.active().is_none() && ws.terminal_layout.mode != TerminalMode::Hidden {
            ws.focus_region = FocusRegion::Terminal;
        }

        // Adaptive background ticker: 20ms while active, backing off to 100ms when idle.
        // Deferred WebView2 create/drop runs strictly OUTSIDE `this.update(...)` so Win32
        // message pumping never re-enters GPUI while `App` is borrowed.
        cx.spawn(async move |this, cx| {
            let mut idle_ticks: u32 = 0;
            loop {
                let wait_ms = if idle_ticks < 25 { 20 } else { 100 };
                cx.background_executor()
                    .timer(Duration::from_millis(wait_ms))
                    .await;
                let mut to_drop: Vec<PreviewWebHost> = Vec::new();
                let mut to_create: Option<PendingWebViewCreate> = None;
                let mut active_work = false;
                let keep_going = this
                    .update(cx, |ws, cx| {
                        let mut changed = ws.poll_background_work();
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
                        if changed
                            || ws.last_edit_at.is_some()
                            || ws.fs_watch.has_pending()
                            || ws.search_svc.has_pending_debounce()
                            || ws.term_resize_deferred
                            || ws.webview_host.is_some()
                        {
                            active_work = true;
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !keep_going {
                    break;
                }
                if active_work {
                    idle_ticks = 0;
                } else {
                    idle_ticks = idle_ticks.saturating_add(1);
                }

                drop(to_drop);
                if let Some(req) = to_create {
                    let result = PreviewWebHost::create(
                        req.parent_handle,
                        req.bounds,
                        req.target.clone(),
                        req.source_text.as_deref(),
                    );
                    let mut stale_discard: Option<PreviewWebHost> = None;
                    let _ = this.update(cx, |ws, cx| {
                        if ws.webview_gen == req.gen {
                            match result {
                                Ok(host) => {
                                    let rect = ws.compute_preview_rect();
                                    host.set_bounds(rect.0, rect.1, rect.2, rect.3);
                                    host.set_visible(ws.should_show_webview_now());
                                    ws.webview_host = Some(host);
                                    ws.preview_error = None;
                                }
                                Err(err) => {
                                    ws.preview_error = Some(err);
                                }
                            }
                            cx.notify();
                        } else if let Ok(stale) = result {
                            stale.set_visible(false);
                            stale_discard = Some(stale);
                        }
                    });
                    drop(stale_discard);
                }
            }
        })
        .detach();

        ws
    }

    pub(super) fn prepare_for_window_close(&mut self, to_drop: &mut Vec<PreviewWebHost>) {
        self.flush_all_dirty_sync();
        self.search_svc.cancel_active();
        self.project_files_cancel.store(true, Ordering::Release);
        self.pending_webview_create = None;
        self.webview_gen = self.webview_gen.wrapping_add(1);
        if let Some(host) = self.webview_host.take() {
            host.pause_media();
            host.set_visible(false);
            to_drop.push(host);
        }
        to_drop.append(&mut self.pending_webview_drops);

        for (_, mut term) in self.terminals.drain() {
            term.terminate();
        }
        self.term_snapshots.clear();
        self.console_layout.reset();
        self.fs_watch.stop();
    }

    pub(super) fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub(super) fn active_sidebar_layout(&self) -> SidebarLayout {
        if self.showing_search {
            self.search_layout
        } else {
            self.files_layout
        }
    }

    pub(super) fn set_active_sidebar_layout(&mut self, layout: SidebarLayout) {
        if self.showing_search {
            self.search_layout = layout;
        } else {
            self.files_layout = layout;
        }
    }

    pub(super) fn reclaim_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        #[cfg(windows)]
        if let Some(RawWindowHandle::Win32(h)) = self.window_handle {
            focus_win11_window(h.hwnd.get());
        }
    }

    // ------------------------------------------------------------------------
    // Project, Explorer, File Index & Git
    // ------------------------------------------------------------------------

    pub(super) fn open_project_folder(&mut self, folder: PathBuf) {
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
        let git_dirs = self.tree.reset(folder.clone());
        self.fs_watch.watch_root(folder.clone());
        self.git_svc.discover_for(&folder, &self.bg_tx);
        for d in git_dirs {
            self.git_svc.discover_for(&d, &self.bg_tx);
        }
        self.refresh_project_files_index();

        let ids: Vec<u64> = self.terminals.keys().copied().collect();
        for id in ids {
            if let Some(mut t) = self.terminals.remove(&id) {
                t.terminate();
            }
        }
        self.term_snapshots.clear();
        self.console_layout.reset();
        self.next_term_number = 1;
        self.spawn_terminal(None);
        if self.terminal_layout.mode != TerminalMode::Hidden {
            self.focus_region = FocusRegion::Terminal;
        }
    }

    pub(super) fn refresh_project_files_index(&mut self) {
        self.project_files_cancel.store(true, Ordering::Release);
        let Some(root) = self.project_root.clone() else {
            self.project_files.clear();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.project_files_cancel = cancel.clone();
        let tx = self.bg_tx.clone();
        thread::spawn(move || {
            let files = ProjectSearch::list_all_files(&root, &cancel);
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(BgMessage::ProjectFilesIndexed { root, files });
            }
        });
    }

    pub(super) fn refresh_all_git(&mut self) {
        self.git_svc
            .refresh_all(self.project_root.as_deref(), &self.bg_tx);
    }

    pub(super) fn pick_folder_dialog(&mut self, new_window: bool, cx: &mut Context<Self>) {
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
            if paths.is_empty() {
                return;
            }
            if new_window {
                let _ = cx.update(|app| {
                    for folder in paths {
                        if folder.is_dir() {
                            open_new_rio_window(Some(folder), app);
                        }
                    }
                });
            } else if let Some(folder) = paths.into_iter().find(|p| p.is_dir()) {
                let _ = this.update(cx, |ws, cx| {
                    let has_running_term = ws.terminals.values().any(|t| t.has_running_task());
                    if has_running_term && ws.project_root.is_some() {
                        ws.popup_menu = None;
                        ws.modal = Some(ModalKind::ConfirmSwitchProject { folder });
                        ws.modal_select_all = false;
                        ws.focus_region = FocusRegion::Modal;
                        ws.sync_preview_for_active_doc();
                    } else {
                        ws.open_project_folder(folder);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn pick_file_dialog(&mut self, cx: &mut Context<Self>) {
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

    // ------------------------------------------------------------------------
    // Document Opening (Instant <=2 MiB + Async Background >2 MiB), Saving & Closing
    // ------------------------------------------------------------------------

    pub(super) fn open_file(&mut self, path: PathBuf, focus_editor: bool) {
        if let Some(prev) = self.store.active_id {
            self.trigger_autosave_for(prev);
        }
        if let Some(ref host) = self.webview_host {
            host.pause_media();
        }

        let canonical = fs::canonicalize(&path).unwrap_or(path);
        if let Some(existing) = self.store.find_by_path(&canonical) {
            self.store.select(existing);
            self.finish_doc_activation(existing, &canonical, focus_editor);
            return;
        }

        let is_preview = PreviewKind::from_path(&canonical)
            .map(|k| k.uses_file_preview())
            .unwrap_or(false);
        let file_len = fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);

        // Load large user-chosen plain-text files (>2 MiB) on a background thread so
        // Rio stays 100% responsive even when opening 50–500 MB editable files.
        if !is_preview && file_len > ASYNC_OPEN_BYTES {
            let name = canonical
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("文件");
            let mb = file_len as f64 / (1024.0 * 1024.0);
            self.show_toast(format!("正在后台载入 {name}（{mb:.1} MB）…"));
            let tx = self.bg_tx.clone();
            let p = canonical.clone();
            thread::spawn(move || {
                let result = OpenDocument::load_from_disk(0, p.clone());
                let _ = tx.send(BgMessage::FileLoaded {
                    path: p,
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

    fn finish_doc_activation(&mut self, doc_id: u64, path: &std::path::Path, focus_editor: bool) {
        if self.terminal_layout.mode == TerminalMode::Expanded {
            self.terminal_layout.mode = TerminalMode::Split;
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

    pub(super) fn schedule_doc_background_tasks(&mut self, doc_id: u64) {
        let Some(doc) = self.store.documents.iter().find(|d| d.id == doc_id) else {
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
            DocumentBody::LargeReadOnly(view) => {
                if !view.index.complete {
                    let mmap = view.mmap_handle();
                    let tx = self.bg_tx.clone();
                    thread::spawn(move || {
                        let cancel = AtomicBool::new(false);
                        if let Some(index) = SparseLineIndex::scan_full(&mmap, &cancel) {
                            let _ = tx.send(BgMessage::LargeIndexDone { doc_id, index });
                        }
                    });
                }
            }
            _ => {}
        }
    }

    pub(super) fn trigger_autosave_for(&mut self, doc_id: u64) {
        let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) else {
            return;
        };
        if !doc.persistence.dirty || doc.persistence.conflict || doc.persistence.pending_save {
            return;
        }
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        let text = buf.to_string_full();
        let path = doc.path.clone();
        let expected = doc.persistence.base_fingerprint.clone();
        let has_bom = doc.persistence.has_bom;
        let ending = doc.persistence.line_ending;
        doc.persistence.pending_save = true;
        let tx = self.bg_tx.clone();

        thread::spawn(move || {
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
                automatic: true,
                outcome,
            });
        });
    }

    pub(super) fn save_active_manual(&mut self, allow_overwrite_conflict: bool) {
        let Some(doc_id) = self.store.active_id else {
            return;
        };
        if let Some(ref host) = self.webview_host {
            if host.target.doc_id == doc_id && host.target.kind == PreviewKind::Office {
                host.flush_office(true);
                return;
            }
        }
        let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) else {
            return;
        };
        if !doc.persistence.dirty && !doc.persistence.conflict {
            return;
        }
        let Some(buf) = doc.text_buffer() else {
            return;
        };
        let text = buf.to_string_full();
        let outcome = DocumentPersistence::perform_verified_write(
            &doc.path,
            doc.persistence.base_fingerprint.as_ref(),
            &text,
            doc.persistence.has_bom,
            doc.persistence.line_ending,
            allow_overwrite_conflict,
        );
        doc.persistence.apply_save_outcome(outcome.clone(), false, &text);
        if matches!(outcome, SaveOutcome::Written(_)) {
            self.refresh_all_git();
        }
    }

    pub(super) fn flush_all_dirty_sync(&mut self) {
        for doc in &mut self.store.documents {
            if !doc.persistence.dirty || doc.persistence.conflict {
                continue;
            }
            if let Some(buf) = doc.text_buffer() {
                let text = buf.to_string_full();
                let outcome = DocumentPersistence::perform_verified_write(
                    &doc.path,
                    doc.persistence.base_fingerprint.as_ref(),
                    &text,
                    doc.persistence.has_bom,
                    doc.persistence.line_ending,
                    false,
                );
                doc.persistence.apply_save_outcome(outcome, true, &text);
            }
        }
    }

    pub(super) fn save_doc_sync(&mut self, doc_id: u64) {
        if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) {
            if !doc.persistence.dirty || doc.persistence.conflict {
                return;
            }
            if let Some(buf) = doc.text_buffer() {
                let text = buf.to_string_full();
                let outcome = DocumentPersistence::perform_verified_write(
                    &doc.path,
                    doc.persistence.base_fingerprint.as_ref(),
                    &text,
                    doc.persistence.has_bom,
                    doc.persistence.line_ending,
                    false,
                );
                doc.persistence.apply_save_outcome(outcome, true, &text);
            }
        }
    }

    pub(super) fn close_doc(&mut self, doc_id: u64) {
        if let Some(ref host) = self.webview_host {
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
        self.store.close(doc_id);
        if self.store.active().is_none() && self.terminal_layout.mode != TerminalMode::Hidden {
            self.focus_region = FocusRegion::Terminal;
        }
        self.sync_preview_for_active_doc();
    }

    pub(super) fn toggle_preview_mode(&mut self) {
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

    // ------------------------------------------------------------------------
    // On-Demand WebView2 & Native Image Preview
    // ------------------------------------------------------------------------

    pub(super) fn teardown_webview(&mut self) {
        self.pending_webview_create = None;
        self.webview_gen = self.webview_gen.wrapping_add(1);
        if let Some(host) = self.webview_host.take() {
            host.pause_media();
            host.set_visible(false);
            self.pending_webview_drops.push(host);
        }
        self.preview_error = None;
    }

    fn should_show_webview_now(&self) -> bool {
        #[cfg(windows)]
        if let Some(RawWindowHandle::Win32(h)) = self.window_handle {
            if is_win11_minimized(h.hwnd.get()) {
                return false;
            }
        }
        if self.terminal_layout.mode == TerminalMode::Expanded
            || self.modal.is_some()
            || self.popup_menu.is_some()
        {
            return false;
        }
        self.store
            .active()
            .and_then(|doc| {
                doc.preview_kind
                    .map(|k| (doc.showing_preview || doc.editing_office) && k.needs_webview(&doc.path))
            })
            .unwrap_or(false)
    }

    fn compute_preview_rect(&self) -> (f64, f64, f64, f64) {
        let (win_w, win_h) = self.window_size;
        let side_w = self.active_sidebar_layout().width((win_w - 530.0).max(0.0));
        let top_chrome = TOP_BAR_H + 34.0 + 28.0 + 36.0;
        let bottom_bar = 27.0;
        let avail_right_h = (win_h - TOP_BAR_H - bottom_bar).max(0.0);
        let term_h = self.terminal_layout.height(avail_right_h);
        let split_rule = if self.terminal_layout.mode == TerminalMode::Split {
            5.0
        } else {
            0.0
        };
        let find_h = if self.find_bar.visible { 36.0 } else { 0.0 };
        let x = if side_w > 0.0 { side_w + 5.0 } else { 0.0 };
        let y = top_chrome;
        let w = (win_w - x).max(1.0);
        let h = (win_h - top_chrome - term_h - split_rule - find_h - bottom_bar).max(1.0);
        (x as f64, y as f64, w as f64, h as f64)
    }

    pub(super) fn sync_preview_for_active_doc(&mut self) {
        self.preview_error = None;
        let active_info = self.store.active().map(|doc| {
            let needs_wv = doc
                .preview_kind
                .map(|k| (doc.showing_preview || doc.editing_office) && k.needs_webview(&doc.path))
                .unwrap_or(false);
            let is_image = doc.preview_kind == Some(PreviewKind::Image) && doc.showing_preview;
            (
                doc.id,
                doc.path.clone(),
                doc.preview_kind,
                doc.interactive_html,
                doc.persistence.revision,
                needs_wv,
                is_image,
            )
        });

        let Some((doc_id, path, kind, interactive_html, revision, needs_wv, is_image)) = active_info
        else {
            self.teardown_webview();
            self.image_cache = None;
            return;
        };

        if is_image {
            self.teardown_webview();
            let same = self
                .image_cache
                .as_ref()
                .map(|c| c.path == path)
                .unwrap_or(false);
            if !same {
                if let Ok((w, h)) = image::image_dimensions(&path) {
                    self.image_cache = Some(ImagePreviewCache {
                        path,
                        width: w,
                        height: h,
                        zoom: 1.0,
                    });
                } else {
                    self.image_cache = None;
                }
            }
            return;
        }
        self.image_cache = None;

        if !needs_wv || !self.should_show_webview_now() {
            if !needs_wv {
                self.teardown_webview();
            } else if let Some(ref host) = self.webview_host {
                host.set_visible(false);
            }
            return;
        }

        let Some(kind) = kind else {
            self.teardown_webview();
            return;
        };

        let rect = self.compute_preview_rect();
        let target = PreviewTarget {
            doc_id,
            path,
            kind,
            interactive_html,
            revision,
        };

        if let Some(ref host) = self.webview_host {
            let same_content = if kind == PreviewKind::Markdown {
                true
            } else {
                host.target.revision == target.revision
            };
            if host.target.doc_id == target.doc_id
                && host.target.path == target.path
                && host.target.kind == target.kind
                && host.target.interactive_html == target.interactive_html
                && same_content
            {
                host.set_bounds(rect.0, rect.1, rect.2, rect.3);
                host.set_visible(true);
                return;
            }
        }

        if let Some(ref mut pending) = self.pending_webview_create {
            if pending.target.doc_id == target.doc_id
                && pending.target.path == target.path
                && pending.target.kind == target.kind
                && pending.target.interactive_html == target.interactive_html
                && (kind == PreviewKind::Markdown || pending.target.revision == target.revision)
            {
                pending.bounds = rect;
                return;
            }
        }

        self.teardown_webview();
        let Some(raw_handle) = self.window_handle else {
            return;
        };
        let src = self
            .store
            .documents
            .iter()
            .find(|d| d.id == doc_id)
            .and_then(|d| d.text_buffer().map(|b| b.to_string_full()));
        self.webview_gen = self.webview_gen.wrapping_add(1);
        self.pending_webview_create = Some(PendingWebViewCreate {
            gen: self.webview_gen,
            parent_handle: raw_handle,
            bounds: rect,
            target,
            source_text: src,
        });
    }

    // ------------------------------------------------------------------------
    // Project Search & Replace
    // ------------------------------------------------------------------------

    pub(super) fn trigger_project_search(&mut self) {
        self.search_svc
            .trigger_now(self.project_root.clone(), &self.store, &self.bg_tx);
    }

    pub(super) fn execute_project_replace(&mut self, hits: &[SearchHit], replacement: &str) {
        let mut protected = HashSet::new();
        for doc in &self.store.documents {
            if doc.persistence.dirty || doc.persistence.conflict {
                protected.insert(platform_path_key(&doc.path));
            }
        }
        let report = ProjectSearch::replace(hits, replacement, &protected);
        for written in &report.written {
            if let Some(id) = self.store.find_by_path(written) {
                if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == id) {
                    let _ = doc.reload_from_disk();
                }
            }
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

    // ------------------------------------------------------------------------
    // Background Event Pump
    // ------------------------------------------------------------------------

    fn poll_background_work(&mut self) -> bool {
        let mut dirty_ui = false;

        while let Ok(msg) = self.bg_rx.try_recv() {
            dirty_ui = true;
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
                    Err(err) => {
                        self.show_toast(format!("无法打开文件：{err}"));
                    }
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
                    if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) {
                        if let DocumentBody::Text {
                            buffer,
                            highlights,
                            highlight_version,
                            ..
                        } = &mut doc.body
                        {
                            if buffer.version == version {
                                *highlights = spans;
                                *highlight_version = version;
                            }
                        }
                    }
                }
                BgMessage::LargeIndexDone { doc_id, index } => {
                    if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) {
                        if let DocumentBody::LargeReadOnly(view) = &mut doc.body {
                            view.index = index;
                        }
                    }
                }
                BgMessage::SaveDone {
                    doc_id,
                    automatic,
                    outcome,
                } => {
                    let mut should_recheck = false;
                    if let Some(doc) = self.store.documents.iter_mut().find(|d| d.id == doc_id) {
                        if let Some(buf) = doc.text_buffer() {
                            let latest = buf.to_string_full();
                            doc.persistence
                                .apply_save_outcome(outcome.clone(), automatic, &latest);
                            if doc.persistence.dirty && !doc.persistence.conflict {
                                self.last_edit_at = Some((doc_id, Instant::now()));
                            }
                            if doc.persistence.check_after_save {
                                doc.persistence.check_after_save = false;
                                should_recheck = true;
                            }
                        }
                    }
                    if should_recheck {
                        self.check_open_documents_disk();
                    }
                    if matches!(outcome, SaveOutcome::Written(_)) {
                        self.refresh_all_git();
                    }
                }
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

        // Drain terminal PTY updates and auto-remove exited shells
        let term_ids: Vec<u64> = self.terminals.keys().copied().collect();
        let mut exited_ids = Vec::new();
        for id in term_ids {
            if let Some(term) = self.terminals.get_mut(&id) {
                if term.take_dirty() {
                    let snap = term.snapshot();
                    let is_exited = snap.exited;
                    self.term_snapshots.insert(id, snap);
                    dirty_ui = true;
                    if is_exited {
                        exited_ids.push(id);
                    }
                }
            }
        }
        for id in exited_ids {
            self.close_terminal(id, true);
            dirty_ui = true;
        }

        // Drain WebView2 IPC messages (Markdown & Office)
        if let Some(ref mut host) = self.webview_host {
            let events = host.drain_events();
            let target_doc = host.target.doc_id;
            let office_dirty = host.office_session.as_ref().map(|s| s.dirty());
            let office_conflict = host.office_session.as_ref().map(|s| s.conflict);
            for ev in events {
                dirty_ui = true;
                match ev {
                    BridgeEvent::MarkdownChange(payload) => {
                        let composing = payload
                            .get("composing")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        if !composing {
                            if let Some(text) = payload.get("text").and_then(|v| v.as_str()) {
                                if let Some(doc) =
                                    self.store.documents.iter_mut().find(|d| d.id == target_doc)
                                {
                                    if let Some(buf) = doc.text_buffer_mut() {
                                        if buf.to_string_full() != text {
                                            let len = buf.len_bytes();
                                            buf.replace_byte_range(0..len, text);
                                            doc.persistence.mark_modified(text);
                                            self.last_edit_at = Some((target_doc, Instant::now()));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    BridgeEvent::OfficeEvent(_) => {
                        if let Some(doc) =
                            self.store.documents.iter_mut().find(|d| d.id == target_doc)
                        {
                            if let Some(d) = office_dirty {
                                doc.persistence.dirty = d;
                            }
                            if let Some(c) = office_conflict {
                                doc.persistence.conflict = c;
                            }
                        }
                    }
                }
            }
        }

        // 1-second debounced autosave (paused during active IME composition)
        if self.ime_marked.is_none() {
            if let Some((doc_id, at)) = self.last_edit_at {
                if at.elapsed() >= Duration::from_secs(1) {
                    self.last_edit_at = None;
                    self.trigger_autosave_for(doc_id);
                    dirty_ui = true;
                }
            }
        }

        // Debounced 160ms Project Search
        if self
            .search_svc
            .poll_debounce(self.project_root.clone(), &self.store, &self.bg_tx)
        {
            dirty_ui = true;
        }

        // Flush deferred terminal ConPTY resize
        if self.term_resize_deferred
            && (self.dragging.is_none()
                || self.last_term_resize_at.elapsed() >= Duration::from_millis(60))
        {
            self.sync_terminal_sizes();
        }

        // Debounced & noise-filtered filesystem watcher notifications
        if self.fs_watch.poll_ready() {
            self.tree.refresh_expanded();
            self.refresh_all_git();
            self.refresh_project_files_index();
            self.check_open_documents_disk();
            dirty_ui = true;
        }

        // 30-second micro-indicator polling
        self.stock_svc.poll_if_due(&self.bg_tx);

        // Expire transient toast after 4s
        if let Some((_, at)) = &self.toast {
            if at.elapsed() >= Duration::from_secs(4) {
                self.toast = None;
                dirty_ui = true;
            }
        }

        dirty_ui
    }

    fn check_open_documents_disk(&mut self) {
        let mut reloaded_active = false;
        let active_id = self.store.active_id;
        for doc in &mut self.store.documents {
            if doc.persistence.base_fingerprint.is_none() {
                continue;
            }
            if doc.persistence.pending_save {
                doc.persistence.check_after_save = true;
                continue;
            }
            let token = DocumentPersistence::disk_version_token(&doc.path);
            if token.is_some() && token == doc.persistence.disk_token {
                continue;
            }
            let disk_fp = FileFingerprint::of_path(&doc.path);
            match doc.persistence.evaluate_external_disk(disk_fp) {
                ExternalDiskAction::ReloadFromDisk => {
                    if doc.reload_from_disk().is_ok() && Some(doc.id) == active_id {
                        reloaded_active = true;
                    }
                }
                ExternalDiskAction::Unchanged => {
                    doc.persistence.disk_token = token;
                }
                ExternalDiskAction::Conflict => {}
            }
        }
        if reloaded_active {
            if let Some(id) = active_id {
                self.schedule_doc_background_tasks(id);
            }
            self.sync_preview_for_active_doc();
        }
    }
}

impl Render for RioWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.win11_chrome_applied {
            if let Ok(handle) = HasWindowHandle::window_handle(window) {
                let raw = handle.as_raw();
                self.window_handle = Some(raw);
                #[cfg(windows)]
                if let RawWindowHandle::Win32(h) = raw {
                    apply_win11_window_chrome(h.hwnd.get());
                }
                self.win11_chrome_applied = true;
                self.sync_preview_for_active_doc();
            }
        }

        let vp = window.viewport_size();
        let new_size = (f32::from(vp.width), f32::from(vp.height));
        if (new_size.0 - self.window_size.0).abs() > 0.5
            || (new_size.1 - self.window_size.1).abs() > 0.5
        {
            self.window_size = new_size;
            self.sync_preview_for_active_doc();
            self.sync_terminal_sizes();
        }

        let (win_w, win_h) = self.window_size;
        let side_w = self.active_sidebar_layout().width((win_w - 530.0).max(0.0));
        let avail_right_h = (win_h - TOP_BAR_H - 27.0).max(0.0);
        let term_h = self.terminal_layout.height(avail_right_h);

        let mut right_column = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .overflow_hidden();

        if self.terminal_layout.mode != TerminalMode::Expanded {
            right_column = right_column.child(self.render_editor_area(cx));
        }

        if self.terminal_layout.mode == TerminalMode::Split {
            right_column = right_column.child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(5.0))
                    .w_full()
                    .flex_shrink_0()
                    .cursor_row_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.dragging = Some((
                                DragKind::Terminal,
                                f32::from(ev.position.y),
                                this.active_sidebar_layout(),
                                this.terminal_layout,
                                this.terminal_split_ratio,
                            ));
                        }),
                    )
                    .child(div().h(px(2.0)).w_full().bg(rgb(colors::BG)))
                    .child(div().h(px(1.0)).w_full().bg(rgb(colors::BORDER)))
                    .child(div().h(px(2.0)).w_full().bg(rgb(colors::BAR))),
            );
        } else if self.terminal_layout.mode == TerminalMode::Hidden {
            right_column = right_column.child(
                div()
                    .h(px(3.0))
                    .w_full()
                    .flex_shrink_0()
                    .bg(rgb(colors::BG))
                    .cursor_row_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.dragging = Some((
                                DragKind::Terminal,
                                f32::from(ev.position.y),
                                this.active_sidebar_layout(),
                                this.terminal_layout,
                                this.terminal_split_ratio,
                            ));
                        }),
                    ),
            );
        }

        if term_h > 0.0 {
            right_column = right_column.child(self.render_terminal_console(term_h, cx));
        }

        let mut middle = div()
            .flex()
            .flex_row()
            .flex_1()
            .w_full()
            .overflow_hidden();

        if side_w > 0.0 {
            middle = middle
                .child(self.render_sidebar(side_w, cx))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .w(px(5.0))
                        .h_full()
                        .flex_shrink_0()
                        .cursor_col_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, ev: &MouseDownEvent, _, _| {
                                this.dragging = Some((
                                    DragKind::Sidebar,
                                    f32::from(ev.position.x),
                                    this.active_sidebar_layout(),
                                    this.terminal_layout,
                                    this.terminal_split_ratio,
                                ));
                            }),
                        )
                        .child(div().w(px(2.0)).h_full().bg(rgb(colors::SIDE)))
                        .child(div().w(px(1.0)).h_full().bg(rgb(colors::BORDER)))
                        .child(div().w(px(2.0)).h_full().bg(rgb(colors::BG))),
                );
        }

        middle = middle.child(right_column);

        let ime_focus = self.focus_handle.clone();
        let ime_entity = cx.entity();
        let ime_hook = canvas(
            |bounds, _window, _cx| bounds,
            move |bounds, _, window, cx| {
                window.handle_input(
                    &ime_focus,
                    ElementInputHandler::new(bounds, ime_entity.clone()),
                    cx,
                );
            },
        )
        .w(px(0.0))
        .h(px(0.0));

        let mut root = div()
            .relative()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(colors::BG))
            .text_color(rgb(colors::FG))
            .font_family(fonts::UI_FAMILY)
            .child(ime_hook)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                this.handle_key_down(ev, window, cx);
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some((kind, start_pos, start_side, start_term, _start_ratio)) = this.dragging
                {
                    match kind {
                        DragKind::Sidebar => {
                            let avail = (this.window_size.0 - 530.0).max(155.0);
                            let next = start_side.dragged(f32::from(ev.position.x), avail);
                            this.set_active_sidebar_layout(next);
                        }
                        DragKind::Terminal => {
                            let avail = (this.window_size.1 - TOP_BAR_H - 27.0).max(100.0);
                            let delta = start_pos - f32::from(ev.position.y);
                            this.terminal_layout = start_term.dragged(delta, avail);
                        }
                        DragKind::TerminalSplit => {
                            let side_w = this
                                .active_sidebar_layout()
                                .width((this.window_size.0 - 530.0).max(0.0));
                            let side_rule = if side_w > 0.0 { 5.0 } else { 0.0 };
                            let right_w = (this.window_size.0 - side_w - side_rule).max(200.0);
                            let local_x = f32::from(ev.position.x) - side_w - side_rule;
                            let clamped = this.terminal_split_x_for(local_x, right_w);
                            this.terminal_split_ratio = (clamped / right_w).clamp(0.15, 0.85);
                        }
                    }
                    this.sync_preview_for_active_doc();
                    this.sync_terminal_sizes();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _, cx| {
                    let was_dragging = this.dragging.take().is_some();
                    this.editor_selecting_doc = None;
                    if was_dragging && this.term_resize_deferred {
                        this.sync_terminal_sizes();
                        cx.notify();
                    }
                }),
            )
            .child(self.render_top_bar(window, cx))
            .child(middle)
            .child(self.render_status_bar(cx));

        if let Some(ref menu) = self.popup_menu {
            root = root.child(self.render_popup_menu(menu, cx));
        }

        if let Some(ref modal) = self.modal {
            root = root.child(self.render_modal(modal, cx));
        }

        if let Some(ref preedit) = self.ime_marked {
            let (ix, iy) = self.ime_anchor_xy();
            root = root.child(
                div()
                    .absolute()
                    .left(px(ix))
                    .top(px(iy))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(rgb(colors::SELECTED))
                    .border_b_1()
                    .border_color(rgb(colors::ACCENT))
                    .text_size(px(font_size::CODE))
                    .text_color(rgb(colors::FG))
                    .child(SharedString::from(preedit.clone())),
            );
        }

        root
    }
}

pub fn open_new_rio_window(initial_path: Option<PathBuf>, cx: &mut gpui::App) {
    let bounds = gpui::Bounds::centered(None, gpui::size(px(1280.0), px(820.0)), cx);
    let task = cx.open_window(
        gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Rio".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.0), px(10.0))),
            }),
            ..Default::default()
        },
        move |window, cx| cx.new(|cx| RioWorkspace::new(initial_path, window, cx)),
    );
    cx.spawn(async move |_cx| {
        if let Err(err) = task.await {
            eprintln!("Rio open_window failed: {err:#}");
        }
    })
    .detach();
}
