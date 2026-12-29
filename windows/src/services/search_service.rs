//! Debounced, cancellable Project Search coordinator.

use crate::core::path_util::platform_path_key;
use crate::core::search::{ProjectSearch, SearchResults};
use crate::editor::document::DocumentStore;
use crate::services::BgMessage;
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const SEARCH_DEBOUNCE_WINDOW: Duration = Duration::from_millis(160);

pub struct SearchService {
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub focus_replace: bool,
    pub scroll: usize,
    pub results: SearchResults,
    pub running: bool,
    ticket: u64,
    cancel: Arc<AtomicBool>,
    debounce_at: Option<Instant>,
}

impl Default for SearchService {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchService {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            replacement: String::new(),
            case_sensitive: false,
            focus_replace: false,
            scroll: 0,
            results: SearchResults::default(),
            running: false,
            ticket: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            debounce_at: None,
        }
    }

    pub fn has_pending_debounce(&self) -> bool {
        self.debounce_at.is_some()
    }

    pub fn schedule_debounced(&mut self) {
        self.debounce_at = Some(Instant::now());
    }

    pub fn cancel_active(&mut self) {
        self.debounce_at = None;
        self.cancel.store(true, Ordering::Release);
        self.running = false;
    }

    pub fn poll_debounce(
        &mut self,
        root: Option<PathBuf>,
        store: &DocumentStore,
        bg_tx: &Sender<BgMessage>,
    ) -> bool {
        if let Some(at) = self.debounce_at {
            if at.elapsed() >= SEARCH_DEBOUNCE_WINDOW {
                self.debounce_at = None;
                self.trigger_now(root, store, bg_tx);
                return true;
            }
        }
        false
    }

    pub fn trigger_now(
        &mut self,
        root: Option<PathBuf>,
        store: &DocumentStore,
        bg_tx: &Sender<BgMessage>,
    ) {
        self.debounce_at = None;
        self.cancel.store(true, Ordering::Release);
        self.ticket += 1;
        let ticket = self.ticket;
        if self.query.is_empty() {
            self.results = SearchResults::default();
            self.running = false;
            return;
        }
        let Some(root) = root else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        self.running = true;

        let mut open_buffers = HashMap::new();
        for doc in &store.documents {
            if let Some(buf) = doc.text_buffer() {
                open_buffers.insert(platform_path_key(&doc.path), buf.to_string_full());
            }
        }
        let query = self.query.clone();
        let case_sensitive = self.case_sensitive;
        let tx = bg_tx.clone();

        thread::spawn(move || {
            let searcher = ProjectSearch {
                root,
                query,
                case_sensitive,
            };
            let results = searcher.scan(&open_buffers, &cancel);
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(BgMessage::SearchDone { ticket, results });
            }
        });
    }

    pub fn on_done(&mut self, ticket: u64, results: SearchResults) -> bool {
        if ticket == self.ticket {
            self.results = results;
            self.running = false;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discards_stale_ticket_results() {
        let mut svc = SearchService::new();
        svc.ticket = 5;
        svc.running = true;
        assert!(!svc.on_done(4, SearchResults::default()));
        assert!(svc.running);
        assert!(svc.on_done(5, SearchResults::default()));
        assert!(!svc.running);
    }
}
