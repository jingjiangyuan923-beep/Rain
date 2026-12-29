//! Structured background services & coordinators decoupled from GPUI view state.
//!
//! Each service encapsulates its own concurrency invariants (debouncing, in-flight coalescing,
//! atomic cancellation, and noise filtering) and is unit-testable without the UI feature.

pub mod fs_watch;
pub mod git_service;
pub mod search_service;
pub mod stock_service;
pub mod syntax_service;

use crate::core::git::GitStatus;
use crate::core::persistence::SaveOutcome;
use crate::core::search::{IndexedFile, SearchResults};
use crate::core::stocks::StockQuote;
use crate::editor::document::OpenDocument;
use crate::editor::large_file::SparseLineIndex;
use crate::syntax::HighlightSpan;
use std::path::PathBuf;

/// Unified message bus delivered from all background workers back to the UI workspace.
pub enum BgMessage {
    FileLoaded {
        path: PathBuf,
        focus_editor: bool,
        result: Result<OpenDocument, String>,
    },
    ProjectFilesIndexed {
        root: PathBuf,
        files: Vec<IndexedFile>,
    },
    SyntaxDone {
        doc_id: u64,
        version: u64,
        spans: Vec<HighlightSpan>,
    },
    LargeIndexDone {
        doc_id: u64,
        index: SparseLineIndex,
    },
    SaveDone {
        doc_id: u64,
        saved_version: u64,
        automatic: bool,
        outcome: SaveOutcome,
    },
    GitUpdated {
        root: PathBuf,
        status: GitStatus,
    },
    SearchDone {
        ticket: u64,
        results: SearchResults,
    },
    StockUpdated {
        code: String,
        quote: StockQuote,
    },
    TrashDone {
        path: PathBuf,
        error: Option<String>,
    },
    ImportDone {
        dir: PathBuf,
        last: Option<(PathBuf, bool)>,
    },
}
