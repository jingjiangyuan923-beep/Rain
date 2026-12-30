//! Shared UI state enums, overlay descriptors, and layout geometry constants.

#![cfg(feature = "ui")]

use crate::core::search::SearchHit;
use crate::preview::webview::PreviewTarget;
use raw_window_handle::RawWindowHandle;
use std::path::PathBuf;

pub use crate::core::editor_geometry::chrome::TOP_BAR_H;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FocusRegion {
    Editor,
    Terminal,
    Explorer,
    FindBar,
    ProjectSearch,
    Modal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum DragKind {
    Sidebar,
    Terminal,
    Preview,
    TerminalSplit(crate::core::console_layout::Divider),
}

#[derive(Debug, Clone)]
pub(super) enum PopupMenu {
    TopMenu {
        name: &'static str,
        x: f32,
    },
    ExplorerCreate {
        parent: PathBuf,
        x: f32,
        y: f32,
    },
    ExplorerContext {
        target: Option<PathBuf>,
        x: f32,
        y: f32,
    },
    TerminalTabContext {
        term_id: u64,
        x: f32,
        y: f32,
    },
    TerminalBodyContext {
        term_id: u64,
        x: f32,
        y: f32,
    },
}

#[derive(Debug, Clone)]
pub(super) enum ModalKind {
    About,
    QuickOpen {
        input: String,
        selected: usize,
    },
    GoToLine {
        input: String,
        error: Option<String>,
    },
    Stocks {
        input: String,
        error: Option<String>,
    },
    NewEntry {
        parent: PathBuf,
        is_folder: bool,
        input: String,
        error: Option<String>,
    },
    RenameEntry {
        source: PathBuf,
        input: String,
        error: Option<String>,
    },
    RenameTerminal {
        term_id: u64,
        input: String,
    },
    ConfirmDelete {
        path: PathBuf,
    },
    ConfirmReplaceAll {
        hits: Vec<SearchHit>,
        replacement: String,
    },
    ConfirmCloseTerminal {
        ids: Vec<u64>,
    },
    ConfirmSwitchProject {
        folder: PathBuf,
    },
}

pub(super) struct ImagePreviewCache {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub zoom: f32,
}

pub(super) struct PendingWebViewCreate {
    pub gen: u64,
    pub parent_handle: RawWindowHandle,
    pub bounds: (f64, f64, f64, f64),
    pub target: PreviewTarget,
    pub source_text: Option<String>,
}
