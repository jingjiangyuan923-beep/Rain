//! Coalescing background Git status service (at most one in-flight `git.exe` per repository).

use crate::core::git::{read_git_status, repository_root, GitChange, GitStateStore, GitStatus};
use crate::core::path_util::platform_path_key;
use crate::services::BgMessage;
use crossbeam_channel::Sender;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread;

pub struct GitService {
    pub store: GitStateStore,
    in_flight: HashSet<String>,
    pending: HashMap<String, PathBuf>,
}

impl Default for GitService {
    fn default() -> Self {
        Self::new()
    }
}

impl GitService {
    pub fn new() -> Self {
        Self {
            store: GitStateStore::new(),
            in_flight: HashSet::new(),
            pending: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.store.clear();
        self.in_flight.clear();
        self.pending.clear();
    }

    pub fn status_for(&self, path: &Path) -> Option<&GitStatus> {
        self.store.status_for(path)
    }

    pub fn change_for(&self, path: &Path) -> Option<GitChange> {
        self.store.change_for(path)
    }

    pub fn change_for_key(&self, key: &str) -> Option<GitChange> {
        self.store.change_for_key(key)
    }

    /// Enqueue a coalesced refresh for `root`. Returns `true` if a new background query should spawn.
    fn mark_or_queue(&mut self, root: &Path) -> bool {
        let key = platform_path_key(root);
        if self.in_flight.contains(&key) {
            self.pending.insert(key, root.to_path_buf());
            return false;
        }
        self.in_flight.insert(key);
        true
    }

    pub fn request_refresh(&mut self, root: PathBuf, bg_tx: &Sender<BgMessage>) {
        if !self.store.git_available {
            return;
        }
        if !self.mark_or_queue(&root) {
            return;
        }
        let tx = bg_tx.clone();
        thread::spawn(move || {
            let status = read_git_status(&root, &[]).unwrap_or_default();
            let _ = tx.send(BgMessage::GitUpdated { root, status });
        });
    }

    pub fn discover_for(&mut self, dir: &Path, bg_tx: &Sender<BgMessage>) {
        if !self.store.git_available {
            return;
        }
        if let Some(root) = repository_root(dir) {
            self.request_refresh(root, bg_tx);
        }
    }

    pub fn refresh_all(&mut self, project_root: Option<&Path>, bg_tx: &Sender<BgMessage>) {
        if !self.store.git_available {
            return;
        }
        let roots = self.store.repo_roots();
        if roots.is_empty() {
            if let Some(root) = project_root {
                self.discover_for(root, bg_tx);
            }
            return;
        }
        for root in roots {
            self.request_refresh(root, bg_tx);
        }
    }

    pub fn on_updated(&mut self, root: PathBuf, status: GitStatus, bg_tx: &Sender<BgMessage>) {
        let key = platform_path_key(&root);
        self.in_flight.remove(&key);
        self.store.upsert(root, status);
        if let Some(pending_root) = self.pending.remove(&key) {
            self.request_refresh(pending_root, bg_tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_concurrent_refreshes_for_same_repo() {
        let mut svc = GitService::new();
        let repo = PathBuf::from("/workspace/demo");
        assert!(svc.mark_or_queue(&repo));
        // Second concurrent request queues instead of spawning another git.exe.
        assert!(!svc.mark_or_queue(&repo));
        assert!(!svc.mark_or_queue(&repo));
        assert_eq!(svc.in_flight.len(), 1);
        assert_eq!(svc.pending.len(), 1);
    }
}
