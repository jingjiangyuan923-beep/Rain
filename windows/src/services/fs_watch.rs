//! Debounced, noise-filtered filesystem watcher coordinator.

use crate::platform::{DirectoryWatcher, FsWatchEvent};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FS_DEBOUNCE_WINDOW: Duration = Duration::from_millis(300);

/// Returns true for high-churn build/VCS/temp paths that must not trigger Explorer or disk rescans.
pub fn should_ignore_fs_event_path(path: &Path) -> bool {
    for comp in path.components() {
        if let Some(s) = comp.as_os_str().to_str() {
            if matches!(
                s,
                ".git"
                    | "node_modules"
                    | "target"
                    | ".rain-backups"
                    | "__pycache__"
                    | ".next"
                    | "dist"
            ) || s.contains(".rio-tmp-")
            {
                return true;
            }
        }
    }
    false
}

#[derive(Default)]
pub struct FsWatchService {
    watcher: Option<DirectoryWatcher>,
    debounce_at: Option<Instant>,
    full_rescan: bool,
    changed_paths: HashSet<PathBuf>,
}

impl FsWatchService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn watch_root(&mut self, root: PathBuf) {
        self.stop();
        self.watcher = DirectoryWatcher::start(root);
    }

    pub fn stop(&mut self) {
        self.watcher = None;
        self.debounce_at = None;
        self.full_rescan = false;
        self.changed_paths.clear();
    }

    pub fn has_pending(&self) -> bool {
        self.debounce_at.is_some()
    }

    /// Drain incoming OS notifications and return `true` once the 300ms coalesce window settles.
    pub fn poll_ready(&mut self) -> bool {
        while let Some(ev) = self.watcher.as_ref().and_then(|w| w.rx.try_recv().ok()) {
            self.ingest_event(ev, Instant::now());
        }
        if let Some(at) = self.debounce_at {
            if at.elapsed() >= FS_DEBOUNCE_WINDOW {
                self.debounce_at = None;
                self.full_rescan = false;
                self.changed_paths.clear();
                return true;
            }
        }
        false
    }

    fn ingest_event(&mut self, ev: FsWatchEvent, now: Instant) {
        match ev {
            FsWatchEvent::FullRescan => {
                self.full_rescan = true;
                self.debounce_at = Some(now);
            }
            FsWatchEvent::Paths(paths) => {
                for p in paths {
                    if should_ignore_fs_event_path(&p) {
                        continue;
                    }
                    if self.changed_paths.len() < 256 {
                        self.changed_paths.insert(p);
                    } else {
                        self.full_rescan = true;
                    }
                    self.debounce_at = Some(now);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_vcs_build_and_temp_noise_paths() {
        assert!(should_ignore_fs_event_path(Path::new(
            "/proj/.git/index.lock"
        )));
        assert!(should_ignore_fs_event_path(Path::new(
            "/proj/target/debug/rio"
        )));
        assert!(should_ignore_fs_event_path(Path::new(
            "/proj/node_modules/a/b.js"
        )));
        assert!(should_ignore_fs_event_path(Path::new(
            "/proj/.a.rs.rio-tmp-123"
        )));
        assert!(!should_ignore_fs_event_path(Path::new("/proj/src/main.rs")));

        let mut svc = FsWatchService::new();
        let now = Instant::now();
        svc.ingest_event(
            FsWatchEvent::Paths(vec![PathBuf::from("/proj/.git/HEAD")]),
            now,
        );
        assert!(!svc.has_pending());

        svc.ingest_event(
            FsWatchEvent::Paths(vec![PathBuf::from("/proj/src/main.rs")]),
            now,
        );
        assert!(svc.has_pending());
    }
}
