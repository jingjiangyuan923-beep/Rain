//! Git porcelain v1 -z parsing, ancestor folder histogram, incremental merges,
//! and multi-repository tracking using system `git.exe` (or `git`).
//! Mirrors `Sources/Rain/Project/Git.swift`.

use crate::core::path_util::{normalized_key, strip_verbatim_prefix};
use crate::core::theme::colors;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GitChange {
    pub code: String,
}

impl GitChange {
    pub fn new(code: impl Into<String>) -> Self {
        Self { code: code.into() }
    }

    pub fn is_ignored(&self) -> bool {
        self.code == "!!"
    }

    pub fn badge(&self) -> String {
        match self.code.as_str() {
            "!!" => String::new(),
            "??" => "?".to_string(),
            "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => "!".to_string(),
            s => {
                let mut chars = s.chars();
                let first = chars.next().unwrap_or(' ');
                let second = chars.next().unwrap_or(' ');
                let chosen = if second == ' ' { first } else { second };
                chosen.to_string()
            }
        }
    }

    pub fn color(&self) -> u32 {
        match self.badge().as_str() {
            "" => colors::DIM,
            "?" | "A" | "C" => colors::GIT_ADDED,
            "!" | "D" => colors::GIT_CONFLICT,
            "R" => colors::GIT_RENAMED,
            _ => colors::GIT_MODIFIED,
        }
    }

    pub fn detail(&self) -> String {
        if self.is_ignored() {
            return "已忽略".to_string();
        }
        let b = self.badge();
        if b == "?" {
            return "未跟踪".to_string();
        }
        if b == "!" {
            return "合并冲突".to_string();
        }
        let label = |c: char| match c {
            'A' => Some("新增"),
            'M' => Some("修改"),
            'D' => Some("删除"),
            'R' => Some("重命名"),
            'C' => Some("复制"),
            'T' => Some("类型变更"),
            _ => None,
        };
        let mut chars = self.code.chars();
        let first = chars.next().unwrap_or(' ');
        let second = chars.next().unwrap_or(' ');
        let mut parts = Vec::new();
        if let Some(l) = label(first) {
            parts.push(format!("已暂存 · {l}"));
        }
        if let Some(l) = label(second) {
            parts.push(format!("未暂存 · {l}"));
        }
        parts.join("，")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitStatus {
    pub branch: String,
    pub count: usize,
    pub changes: HashMap<String, GitChange>,
    ignored: HashSet<String>,
    folders: HashMap<String, HashMap<GitChange, usize>>,
}

impl GitStatus {
    fn key(path: &str) -> String {
        let stripped = strip_verbatim_prefix(path).replace('\\', "/");
        let trimmed = stripped.trim_end_matches('/');
        if cfg!(windows) {
            trimmed.to_lowercase()
        } else {
            trimmed.to_string()
        }
    }

    pub fn parse_porcelain(data: &[u8], root: &Path) -> Self {
        let mut status = Self::default();
        let root_key = normalized_key(root, cfg!(windows));
        let mut records = data.split(|&b| b == 0);
        while let Some(record) = records.next() {
            if record.len() <= 3 {
                continue;
            }
            let code = String::from_utf8_lossy(&record[..2]).into_owned();
            let value = String::from_utf8_lossy(&record[3..]).into_owned();
            if code == "##" {
                let mut branch = value.split("...").next().unwrap_or("").to_string();
                for prefix in ["No commits yet on ", "Initial commit on "] {
                    if let Some(rest) = branch.strip_prefix(prefix) {
                        branch = rest.to_string();
                    }
                }
                if branch.starts_with("HEAD (") {
                    branch = "HEAD".to_string();
                }
                status.branch = branch;
                continue;
            }
            if code.contains('R') || code.contains('C') {
                let _ = records.next();
            }
            let change = GitChange::new(code);
            let joined = format!("{root_key}/{}", value.trim_end_matches('/'));
            let full_key = Self::key(&joined);
            if change.is_ignored() {
                status.ignored.insert(full_key);
                continue;
            }
            status.set_file(&full_key, Some(change), &root_key);
        }
        status
    }

    pub fn requires_full_scan(&self, path: &str) -> bool {
        let key = Self::key(path);
        if self.folders.contains_key(&key) {
            return true;
        }
        self.changes
            .get(&key)
            .map(|c| c.code.contains('R') || c.code.contains('C'))
            .unwrap_or(false)
    }

    fn set_file(&mut self, path_key: &str, new_change: Option<GitChange>, root_key: &str) {
        let old = self.changes.get(path_key).cloned();
        if old == new_change {
            return;
        }
        match &new_change {
            Some(c) => {
                self.changes.insert(path_key.to_string(), c.clone());
                if old.is_none() {
                    self.count += 1;
                }
            }
            None => {
                self.changes.remove(path_key);
                if old.is_some() {
                    self.count = self.count.saturating_sub(1);
                }
            }
        }

        let mut ancestor = path_key;
        while let Some(slash) = ancestor.rfind('/') {
            ancestor = &ancestor[..slash];
            let key = ancestor.to_string();
            if let Some(ref old_c) = old {
                if let Some(hist) = self.folders.get_mut(&key) {
                    if let Some(cnt) = hist.get_mut(old_c) {
                        *cnt = cnt.saturating_sub(1);
                        if *cnt == 0 {
                            hist.remove(old_c);
                        }
                    }
                    if hist.is_empty() {
                        self.folders.remove(&key);
                    }
                }
            }
            if let Some(ref new_c) = new_change {
                *self
                    .folders
                    .entry(key.clone())
                    .or_default()
                    .entry(new_c.clone())
                    .or_insert(0) += 1;
            }

            let cur_is_none = !self.changes.contains_key(&key);
            let new_is_conflict = new_change
                .as_ref()
                .map(|c| c.badge() == "!")
                .unwrap_or(false);
            if cur_is_none || new_is_conflict {
                if let Some(ref c) = new_change {
                    self.changes.insert(key.clone(), c.clone());
                } else {
                    self.changes.remove(&key);
                }
            } else if self.changes.get(&key) == old.as_ref() {
                let old_exhausted = old
                    .as_ref()
                    .map(|o| {
                        self.folders
                            .get(&key)
                            .and_then(|h| h.get(o))
                            .copied()
                            .unwrap_or(0)
                            == 0
                    })
                    .unwrap_or(true);
                if old_exhausted {
                    let replacement = self.folders.get(&key).and_then(|h| {
                        h.keys()
                            .find(|c| c.badge() == "!")
                            .or_else(|| h.keys().next())
                            .cloned()
                    });
                    if let Some(rep) = replacement {
                        self.changes.insert(key.clone(), rep);
                    } else {
                        self.changes.remove(&key);
                    }
                }
            }

            if key == root_key {
                break;
            }
        }
    }

    pub fn merge(&mut self, delta: &GitStatus, paths: &[String], root: &Path) -> bool {
        let root_key = normalized_key(root, cfg!(windows));
        let mut changed = false;
        for raw_path in paths {
            let key = Self::key(raw_path);
            let was = self.change_at(&key);
            if delta.ignored.contains(&key) {
                self.ignored.insert(key.clone());
            } else {
                self.ignored.remove(&key);
            }
            self.set_file(&key, delta.changes.get(&key).cloned(), &root_key);
            if was != self.change_at(&key) {
                changed = true;
            }
        }
        changed
    }

    pub fn change_at(&self, path: &str) -> Option<GitChange> {
        let key = Self::key(path);
        self.change_at_key(&key)
    }

    /// Zero-allocation lookup when `key` is already normalized via `platform_path_key`.
    pub fn change_at_key(&self, key: &str) -> Option<GitChange> {
        if let Some(c) = self.changes.get(key) {
            return Some(c.clone());
        }
        if self.ignored.is_empty() {
            return None;
        }
        let mut part = key;
        while !part.is_empty() {
            if self.ignored.contains(part) {
                return Some(GitChange::new("!!"));
            }
            let Some(slash) = part.rfind('/') else {
                break;
            };
            part = &part[..slash];
        }
        None
    }

    pub fn change_for_path(&self, path: &Path) -> Option<GitChange> {
        self.change_at_key(&normalized_key(path, cfg!(windows)))
    }
}

/// Discover `git.exe` on Windows (PATH + common Git for Windows install directories)
/// or `git` on macOS/Unix. Cached in `OnceLock` to avoid repeated PATH/disk scans.
pub fn find_git_executable() -> Option<PathBuf> {
    static GIT_EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    GIT_EXE
        .get_or_init(|| {
            #[cfg(windows)]
            {
                if let Ok(path_var) = std::env::var("PATH") {
                    for dir in std::env::split_paths(&path_var) {
                        let candidate = dir.join("git.exe");
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
                for fallback in [
                    r"C:\Program Files\Git\cmd\git.exe",
                    r"C:\Program Files\Git\bin\git.exe",
                    r"C:\Program Files (x86)\Git\cmd\git.exe",
                ] {
                    let p = PathBuf::from(fallback);
                    if p.is_file() {
                        return Some(p);
                    }
                }
                None
            }
            #[cfg(not(windows))]
            {
                for candidate in [
                    "/usr/bin/git",
                    "/opt/homebrew/bin/git",
                    "/usr/local/bin/git",
                ] {
                    let p = PathBuf::from(candidate);
                    if p.is_file() {
                        return Some(p);
                    }
                }
                None
            }
        })
        .clone()
}

/// Walk upward from `directory` to locate the enclosing `.git` directory or linked worktree file.
pub fn repository_root(directory: &Path) -> Option<PathBuf> {
    let mut dir = std::fs::canonicalize(directory).unwrap_or_else(|_| directory.to_path_buf());
    loop {
        if dir.join(".git").exists() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Query git status synchronously (call on a background thread).
pub fn read_git_status(root: &Path, paths: &[String]) -> Option<GitStatus> {
    let git = find_git_executable()?;
    let mut cmd = Command::new(git);
    cmd.args([
        "--no-optional-locks",
        "--literal-pathspecs",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-C",
    ])
    .arg(root)
    .args([
        "status",
        "--porcelain=v1",
        "-z",
        "--branch",
        "--untracked-files=all",
        "--ignore-submodules=dirty",
        "--ignored=matching",
        "--",
    ])
    .args(paths)
    .env("LC_ALL", "C")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_NO_LAZY_FETCH", "1")
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .stdout(Stdio::piped());

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(GitStatus::parse_porcelain(&output.stdout, root))
}

/// Multi-repository status cache (supports nested sub-repositories inside a workspace).
#[derive(Debug, Default, Clone)]
pub struct GitStateStore {
    pub git_available: bool,
    /// Map of `root_key -> (root_path, root_prefix_with_slash, status)` to eliminate per-row `format!`.
    repos: HashMap<String, (PathBuf, String, GitStatus)>,
}

impl GitStateStore {
    pub fn new() -> Self {
        Self {
            git_available: find_git_executable().is_some(),
            repos: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.repos.clear();
    }

    pub fn upsert(&mut self, root: PathBuf, status: GitStatus) {
        let key = normalized_key(&root, cfg!(windows));
        let prefix = format!("{key}/");
        self.repos.insert(key, (root, prefix, status));
    }

    pub fn status_for_key(&self, target_key: &str) -> Option<&GitStatus> {
        self.repos
            .iter()
            .filter(|(root_key, (_, prefix, _))| {
                target_key == root_key.as_str() || target_key.starts_with(prefix.as_str())
            })
            .max_by_key(|(root_key, _)| root_key.len())
            .map(|(_, (_, _, status))| status)
    }

    pub fn status_for(&self, path: &Path) -> Option<&GitStatus> {
        let target = normalized_key(path, cfg!(windows));
        self.status_for_key(&target)
    }

    pub fn change_for_key(&self, target_key: &str) -> Option<GitChange> {
        self.status_for_key(target_key)?.change_at_key(target_key)
    }

    pub fn change_for(&self, path: &Path) -> Option<GitChange> {
        let target = normalized_key(path, cfg!(windows));
        self.change_for_key(&target)
    }

    pub fn repo_roots(&self) -> Vec<PathBuf> {
        self.repos.values().map(|(p, _, _)| p.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn porcelain(entries: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for e in entries {
            out.extend_from_slice(e.as_bytes());
            out.push(0);
        }
        out
    }

    #[test]
    fn parses_porcelain_and_merges_incrementally() {
        let root = Path::new("/repo");
        let mut status = GitStatus::parse_porcelain(
            &porcelain(&[
                "## main...origin/main",
                " M src/a.rs",
                "UU src/b.rs",
                "R  src/new.rs",
                "src/old.rs",
                "!! build",
            ]),
            root,
        );

        assert_eq!(status.branch, "main");
        assert_eq!(status.count, 3);
        assert_eq!(status.change_at("/repo/src/a.rs").unwrap().badge(), "M");
        assert_eq!(status.change_at("/repo/src/b.rs").unwrap().badge(), "!");
        assert_eq!(status.change_at("/repo/src/new.rs").unwrap().badge(), "R");
        // Conflict takes precedence on ancestor folder.
        assert_eq!(status.change_at("/repo/src").unwrap().badge(), "!");
        // Ignored directory applies to nested files.
        assert!(status
            .change_at("/repo/build/output.o")
            .unwrap()
            .is_ignored());

        // Resolving conflict leaves src with remaining change badge.
        let delta = GitStatus::parse_porcelain(&porcelain(&["## main"]), root);
        let changed = status.merge(&delta, &["/repo/src/b.rs".into()], root);
        assert!(changed);
        assert_eq!(status.count, 2);
        assert_eq!(status.change_at("/repo/src/b.rs"), None);
        assert_ne!(status.change_at("/repo/src").unwrap().badge(), "!");

        let detached = GitStatus::parse_porcelain(&porcelain(&["## HEAD (no branch)"]), root);
        assert_eq!(detached.branch, "HEAD");
        let initial = GitStatus::parse_porcelain(&porcelain(&["## No commits yet on dev"]), root);
        assert_eq!(initial.branch, "dev");
    }
}
