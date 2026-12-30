//! `RioWorkspace` — the root GPUI view of a Rio window.
//!
//! The workspace owns all per-window state and is split by responsibility:
//!
//! | Sub-module | Responsibility |
//! |---|---|
//! | `mod.rs` | State definition, construction, window open/close lifecycle |
//! | [`pump`] | Adaptive background ticker and the `BgMessage` / PTY / WebView2 event pump |
//! | [`project`] | Project folder switching, file index, Git refresh, open dialogs, project replace |
//! | [`documents`] | Opening, autosaving, saving, closing documents and external disk changes |
//! | [`preview`] | On-demand WebView2 host and native image preview lifecycle |
//! | [`render`] | Root layout composition, splitters and drag-resize handling |
//!
//! Feature views (`titlebar`, `sidebar`, `editor_pane`, `terminal_pane`, `statusbar`,
//! `overlays`, `input`) add further `impl RioWorkspace` blocks in their own modules.

#![cfg(feature = "ui")]

mod documents;
mod preview;
mod project;
mod pump;
mod render;

use crate::core::console_layout::ConsoleLayout;
use crate::core::files::PendingImports;
use crate::core::layout::{SidebarLayout, TerminalLayout, TerminalMode};
use crate::core::prefs::Preferences;
use crate::core::scroll::WheelDelta;
use crate::core::search::IndexedFile;
use crate::core::stocks::StockSymbol;
use crate::core::tree::DirectoryTreeModel;
use crate::core::wake::WakeSignal;
use crate::editor::document::DocumentStore;
use crate::editor::view::FindBarState;
#[cfg(windows)]
use crate::platform::focus_win11_window;
use crate::preview::webview::PreviewWebHost;
use crate::services::fs_watch::FsWatchService;
use crate::services::git_service::GitService;
use crate::services::search_service::SearchService;
use crate::services::stock_service::StockService;
use crate::services::syntax_service::SyntaxService;
use crate::services::{BgMessage, BgSender};
use crate::terminal::env::ShellChoice;
use crate::terminal::session::{TerminalSession, TerminalSnapshot};
use crate::ui::state::{
    DragKind, FocusRegion, ImagePreviewCache, ModalKind, PendingWebViewCreate, PopupMenu,
};
use crossbeam_channel::{unbounded, Receiver};
use gpui::{point, prelude::*, px, Context, FocusHandle, Focusable, Window};
use raw_window_handle::RawWindowHandle;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Fixed chrome sizes (logical px); defined once in `core::editor_geometry::chrome`.
pub(in crate::ui) mod geometry {
    pub use crate::core::editor_geometry::chrome::{
        BREADCRUMB_H, FIND_BAR_H, MIN_EDITOR_W, PREVIEW_BAR_H, SPLITTER_W, STATUS_BAR_H,
        TAB_STRIP_H,
    };
}

/// Default (and initial) logical window size.
const DEFAULT_WINDOW_SIZE: (f32, f32) = (1280.0, 820.0);

/// An in-progress splitter drag, capturing the layouts at mouse-down so every move event
/// computes the new layout from a stable origin instead of accumulating rounding drift.
#[derive(Debug, Clone, Copy)]
pub(in crate::ui) struct DragState {
    pub kind: DragKind,
    /// Mouse coordinate along the drag axis at mouse-down (x for vertical splitters, y otherwise).
    pub start_pos: f32,
    pub start_sidebar: SidebarLayout,
    pub start_terminal: TerminalLayout,
}

pub struct RioWorkspace {
    pub(super) focus_handle: FocusHandle,
    pub(super) focus_region: FocusRegion,
    pub(super) win11_chrome_applied: bool,
    pub(super) window_handle: Option<RawWindowHandle>,
    pub(super) window_size: (f32, f32),

    // Project, Explorer & Background Services
    pub(super) prefs: Preferences,
    pub(super) project_root: Option<PathBuf>,
    pub(super) project_files: Vec<IndexedFile>,
    pub(super) project_files_cancel: Arc<AtomicBool>,
    pub(super) tree: DirectoryTreeModel,
    pub(super) git_svc: GitService,
    pub(super) fs_watch: FsWatchService,
    pub(super) search_svc: SearchService,
    pub(super) stock_svc: StockService,
    pub(super) syntax_svc: SyntaxService,
    pub(super) pending_imports: PendingImports,
    #[cfg(windows)]
    pub(super) shell_drag_active: bool,

    // Sidebar State
    pub(super) files_layout: SidebarLayout,
    pub(super) search_layout: SidebarLayout,
    pub(super) explorer_scroll: usize,
    /// Deadline of a debounced find-bar search (large documents only).
    pub(super) find_refresh_due: Option<std::time::Instant>,
    /// Restarted on terminal input so a blinking cursor is solid while typing.
    pub(super) cursor_blink_epoch: std::time::Instant,
    /// Fractional wheel remainder shared by every scrollable surface (see `core::scroll`).
    pub(super) wheel: crate::core::scroll::WheelAccumulator,
    pub(super) showing_search: bool,

    // Documents & Editor State
    pub(super) store: DocumentStore,
    pub(super) editor_scroll_lines: HashMap<u64, usize>,
    pub(super) editor_scroll_x: HashMap<u64, f32>,
    pub(super) editor_selecting_doc: Option<u64>,
    /// Last pointer position of an editor drag-select; drives edge autoscroll from the pump.
    pub(super) editor_drag_pointer: Option<(f32, f32)>,
    pub(super) last_drag_scroll_at: Instant,
    pub(super) find_bar: FindBarState,
    pub(super) find_bar_just_searched: bool,
    pub(super) find_bar_select_all: bool,
    /// Last edited document and when; drives the 1 s debounced autosave.
    pub(super) last_edit_at: Option<(u64, Instant)>,

    // On-Demand WebView2 & Native Image Preview
    pub(super) webview_host: Option<PreviewWebHost>,
    pub(super) pending_webview_create: Option<PendingWebViewCreate>,
    /// Hosts waiting to be dropped outside of any GPUI entity borrow (see [`pump`]).
    pub(super) pending_webview_drops: Vec<PreviewWebHost>,
    /// Generation counter that invalidates in-flight WebView2 creations.
    pub(super) webview_gen: u64,
    pub(super) preview_error: Option<String>,
    pub(super) image_cache: Option<ImagePreviewCache>,

    // Integrated Multi-Tab & Split Terminal Console
    pub(super) side_preview: crate::ui::terminal_preview::SidePreview,
    pub(super) terminal_layout: TerminalLayout,
    pub(super) terminal_scroll: gpui::ScrollHandle,
    pub(super) default_shell: ShellChoice,
    pub(super) console_layout: ConsoleLayout,
    pub(super) terminals: HashMap<u64, TerminalSession>,
    pub(super) term_snapshots: HashMap<u64, Arc<TerminalSnapshot>>,
    /// Cached grid view per terminal (see `ui::terminal_grid_view`).
    pub(super) term_views:
        HashMap<u64, gpui::Entity<crate::ui::terminal_grid_view::TerminalGridView>>,
    pub(super) next_term_id: u64,
    pub(super) next_term_number: usize,
    pub(super) marked_copied_path: Option<PathBuf>,
    pub(super) last_term_resize_at: Instant,
    pub(super) term_resize_deferred: bool,
    /// Measured glyph advances; every column computation reads these.
    pub(super) glyphs: crate::core::editor_geometry::GlyphMetrics,
    pub(super) glyphs_measured: bool,
    /// Drag selection inside a terminal pane, in viewport cells.
    pub(super) term_selection: Option<(u64, crate::terminal::selection::TermSelection)>,
    /// Terminal whose selection is being dragged.
    pub(super) term_selecting: Option<u64>,
    /// Button held inside a mouse-reporting TUI, for its drag and release reports.
    pub(super) term_mouse_button: Option<(u64, crate::terminal::mouse::MouseButtonCode)>,

    // Transient UI State (Drag, IME, Popups, Modals, Toast)
    pub(super) dragging: Option<DragState>,
    pub(super) ime_marked: Option<String>,
    pub(super) popup_menu: Option<PopupMenu>,
    pub(super) modal: Option<ModalKind>,
    pub(super) modal_select_all: bool,
    pub(super) pre_modal_focus: Option<FocusRegion>,
    pub(super) toast: Option<(String, Instant)>,

    pub(super) bg_tx: BgSender,
    /// Wakes the pump from PTY readers and background services (see `core::wake`).
    pub(super) wake: WakeSignal,
    /// Last drawn phase of a blinking terminal cursor.
    pub(super) blink_phase: bool,
    pub(super) bg_rx: Receiver<BgMessage>,
}

impl Focusable for RioWorkspace {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl RioWorkspace {
    pub fn new(initial_path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let wake = WakeSignal::default();
        let (raw_bg_tx, bg_rx) = unbounded::<BgMessage>();
        let bg_tx = BgSender::new(raw_bg_tx, wake.clone());
        let syntax_svc = SyntaxService::spawn(bg_tx.clone());

        // Native window-close hook (`×`, Alt+F4, taskbar close): flushes dirty documents
        // synchronously, tears WebView2 down outside the entity borrow and terminates all
        // ConPTY sessions without blocking (< 100 ms total exit).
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
        let default_shell = ShellChoice::from_pref(&prefs.default_shell);
        let last_folder = prefs.last_folder.clone();

        let mut ws = Self {
            focus_handle,
            focus_region: FocusRegion::Editor,
            win11_chrome_applied: false,
            window_handle: None,
            window_size: DEFAULT_WINDOW_SIZE,

            prefs,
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
            #[cfg(windows)]
            shell_drag_active: false,

            files_layout: SidebarLayout::new(155.0, 228.0),
            search_layout: SidebarLayout::new(260.0, 350.0),
            explorer_scroll: 0,
            find_refresh_due: None,
            cursor_blink_epoch: std::time::Instant::now(),
            wheel: Default::default(),
            showing_search: false,

            store: DocumentStore::new(),
            editor_scroll_lines: HashMap::new(),
            editor_scroll_x: HashMap::new(),
            editor_selecting_doc: None,
            editor_drag_pointer: None,
            last_drag_scroll_at: Instant::now(),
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

            side_preview: Default::default(),
            terminal_layout: TerminalLayout::default(),
            terminal_scroll: gpui::ScrollHandle::new(),
            default_shell,
            console_layout: ConsoleLayout::default(),
            terminals: HashMap::new(),
            term_snapshots: HashMap::new(),
            term_views: HashMap::new(),
            next_term_id: 1,
            next_term_number: 1,
            marked_copied_path: None,
            last_term_resize_at: Instant::now(),
            term_resize_deferred: false,
            glyphs: Default::default(),
            glyphs_measured: false,
            term_selection: None,
            term_selecting: None,
            term_mouse_button: None,

            dragging: None,
            ime_marked: None,
            popup_menu: None,
            modal: None,
            modal_select_all: false,
            pre_modal_focus: None,
            toast: None,

            bg_tx,

            wake,

            blink_phase: true,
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
        } else if let Some(last) = last_folder.filter(|p| p.is_dir()) {
            ws.open_project_folder(last);
        }

        if ws.console_layout.current().is_none() {
            ws.spawn_terminal(None);
        }
        if ws.store.active().is_none() && ws.terminal_layout.mode != TerminalMode::Hidden {
            ws.focus_region = FocusRegion::Terminal;
        }

        Self::spawn_background_ticker(cx);
        ws
    }

    /// Releases every per-window resource before the native window closes. WebView2 hosts are
    /// handed back through `to_drop` so the caller destroys them outside the entity borrow.
    pub(in crate::ui) fn prepare_for_window_close(&mut self, to_drop: &mut Vec<PreviewWebHost>) {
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
        self.terminate_all_terminals();
        to_drop.append(&mut self.pending_webview_drops);
        self.fs_watch.stop();
    }

    /// Terminates every terminal session (non-blocking) and resets the console layout.
    pub(in crate::ui) fn terminate_all_terminals(&mut self) {
        for (_, mut term) in self.terminals.drain() {
            term.terminate();
        }
        self.clear_side_preview();
        self.term_snapshots.clear();
        self.console_layout = ConsoleLayout::default();
    }

    pub(in crate::ui) fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub(in crate::ui) fn active_sidebar_layout(&self) -> SidebarLayout {
        if self.showing_search {
            self.search_layout
        } else {
            self.files_layout
        }
    }

    pub(in crate::ui) fn set_active_sidebar_layout(&mut self, layout: SidebarLayout) {
        if self.showing_search {
            self.search_layout = layout;
        } else {
            self.files_layout = layout;
        }
    }

    /// Starts a splitter drag at `start_pos` (window coordinate along the drag axis).
    pub(in crate::ui) fn begin_drag(&mut self, kind: DragKind, start_pos: f32) {
        self.dragging = Some(DragState {
            kind,
            start_pos,
            start_sidebar: self.active_sidebar_layout(),
            start_terminal: self.terminal_layout,
        });
        self.sync_preview_for_active_doc();
    }

    pub(in crate::ui) fn reclaim_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        #[cfg(windows)]
        if let Some(RawWindowHandle::Win32(h)) = self.window_handle {
            focus_win11_window(h.hwnd.get());
        }
    }
}

/// Converts a GPUI `ScrollDelta` into Rio's platform-neutral [`WheelDelta`].
pub(in crate::ui) fn gpui_wheel_delta(delta: gpui::ScrollDelta) -> WheelDelta {
    match delta {
        gpui::ScrollDelta::Lines(p) => WheelDelta::Lines { x: p.x, y: p.y },
        gpui::ScrollDelta::Pixels(p) => WheelDelta::Pixels {
            x: f32::from(p.x),
            y: f32::from(p.y),
        },
    }
}

/// Opens a new top-level Rio window, optionally rooted at `initial_path` (folder or file).
pub fn open_new_rio_window(initial_path: Option<PathBuf>, cx: &mut gpui::App) {
    let (w, h) = DEFAULT_WINDOW_SIZE;
    let bounds = gpui::Bounds::centered(None, gpui::size(px(w), px(h)), cx);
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
