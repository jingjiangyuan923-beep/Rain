//! Lazy-loaded directory tree model with Rain's folder-first natural sorting,
//! ignored-name filtering, and child diffing.
//! Mirrors `Sources/Rain/Project/DirectoryTreeModel.swift`.

use crate::core::files::is_ignored_name;
use crate::core::path_util::platform_path_key;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct TreeEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_folder: bool,
    pub depth: usize,
    pub loaded: bool,
    pub children: Vec<TreeEntry>,
}

impl TreeEntry {
    pub fn new(path: PathBuf, is_folder: bool, depth: usize) -> Self {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| path.display().to_string());
        Self {
            path,
            name,
            is_folder,
            depth,
            loaded: false,
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FlatTreeRow {
    pub path: PathBuf,
    pub key: String,
    pub name: String,
    pub is_folder: bool,
    pub depth: usize,
    pub expanded: bool,
}

#[derive(Debug, Default)]
pub struct DirectoryTreeModel {
    pub root: Option<TreeEntry>,
    pub root_unreadable: bool,
    pub expanded: HashSet<String>,
    pub selected: Option<PathBuf>,
    flat_cache: Vec<FlatTreeRow>,
}

impl DirectoryTreeModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self, root_path: PathBuf) -> Vec<PathBuf> {
        self.expanded.clear();
        self.selected = None;
        self.root_unreadable = false;
        let canonical = fs::canonicalize(&root_path).unwrap_or(root_path);
        let mut entry = TreeEntry::new(canonical.clone(), true, 0);
        let (ok, has_git) = load_children(&mut entry);
        self.root_unreadable = !ok;
        self.expanded.insert(platform_path_key(&canonical));
        self.root = Some(entry);
        self.rebuild_flat_cache();
        if has_git {
            vec![canonical]
        } else {
            Vec::new()
        }
    }

    pub fn toggle_expand(&mut self, path: &Path) -> (bool, Vec<PathBuf>) {
        let key = platform_path_key(path);
        if self.expanded.contains(&key) {
            self.expanded.remove(&key);
            self.rebuild_flat_cache();
            return (false, Vec::new());
        }
        let mut git_dirs = Vec::new();
        if let Some(root) = &mut self.root {
            if let Some(node) = find_mut(root, &key) {
                if node.is_folder {
                    let (_, has_git) = load_children(node);
                    if has_git {
                        git_dirs.push(node.path.clone());
                    }
                    self.expanded.insert(key);
                    self.rebuild_flat_cache();
                    return (true, git_dirs);
                }
            }
        }
        (false, git_dirs)
    }

    pub fn refresh_expanded(&mut self) -> Vec<PathBuf> {
        let mut git_dirs = Vec::new();
        let expanded = self.expanded.clone();
        if let Some(root) = &mut self.root {
            refresh_recursive(root, &expanded, &mut git_dirs);
        }
        self.rebuild_flat_cache();
        git_dirs
    }

    /// Ensure `dir` (and its ancestors up to root) are expanded, refresh children, and optionally select `reveal`.
    pub fn expand_and_reveal(&mut self, dir: &Path, reveal: Option<&Path>) -> Vec<PathBuf> {
        let mut git_dirs = Vec::new();
        let root_path = match &self.root {
            Some(r) => r.path.clone(),
            None => return git_dirs,
        };
        let target_dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        // Walk ancestors from target_dir up to root_path so every folder along the path is expanded.
        let mut chain = Vec::new();
        let mut cur = target_dir.as_path();
        loop {
            chain.push(cur.to_path_buf());
            if platform_path_key(cur) == platform_path_key(&root_path) {
                break;
            }
            match cur.parent() {
                Some(p) if p != cur => cur = p,
                _ => break,
            }
        }
        chain.reverse();
        if let Some(root) = &mut self.root {
            for ancestor in chain {
                let key = platform_path_key(&ancestor);
                self.expanded.insert(key.clone());
                if let Some(node) = find_mut(root, &key) {
                    if node.is_folder {
                        let (_, has_git) = load_children(node);
                        if has_git {
                            git_dirs.push(node.path.clone());
                        }
                    }
                }
            }
        }
        git_dirs.extend(self.refresh_expanded());
        if let Some(item) = reveal {
            let canon = fs::canonicalize(item).unwrap_or_else(|_| item.to_path_buf());
            self.selected = Some(canon);
        }
        git_dirs
    }

    fn rebuild_flat_cache(&mut self) {
        self.flat_cache.clear();
        if let Some(root) = &self.root {
            for child in &root.children {
                flatten_node(child, &self.expanded, &mut self.flat_cache);
            }
        }
    }

    /// Zero-allocation cached flattened rows for per-frame Explorer rendering.
    pub fn flat_rows(&self) -> &[FlatTreeRow] {
        &self.flat_cache
    }

    pub fn flatten(&self) -> Vec<FlatTreeRow> {
        self.flat_cache.clone()
    }

    pub fn expanded_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(root) = &self.root {
            collect_expanded(root, &self.expanded, &mut dirs);
        }
        dirs
    }
}

fn find_mut<'a>(node: &'a mut TreeEntry, target_key: &str) -> Option<&'a mut TreeEntry> {
    if platform_path_key(&node.path) == target_key {
        return Some(node);
    }
    for child in &mut node.children {
        if let Some(found) = find_mut(child, target_key) {
            return Some(found);
        }
    }
    None
}

fn refresh_recursive(
    node: &mut TreeEntry,
    expanded: &HashSet<String>,
    git_dirs: &mut Vec<PathBuf>,
) {
    if !node.is_folder {
        return;
    }
    let key = platform_path_key(&node.path);
    if !expanded.contains(&key) {
        return;
    }
    let (_, has_git) = load_children(node);
    if has_git {
        git_dirs.push(node.path.clone());
    }
    for child in &mut node.children {
        refresh_recursive(child, expanded, git_dirs);
    }
}

fn flatten_node(node: &TreeEntry, expanded: &HashSet<String>, out: &mut Vec<FlatTreeRow>) {
    let key = platform_path_key(&node.path);
    let is_exp = node.is_folder && expanded.contains(&key);
    out.push(FlatTreeRow {
        path: node.path.clone(),
        key,
        name: node.name.clone(),
        is_folder: node.is_folder,
        depth: node.depth,
        expanded: is_exp,
    });
    if is_exp {
        for child in &node.children {
            flatten_node(child, expanded, out);
        }
    }
}

fn collect_expanded(node: &TreeEntry, expanded: &HashSet<String>, out: &mut Vec<PathBuf>) {
    if !node.is_folder {
        return;
    }
    let key = platform_path_key(&node.path);
    if expanded.contains(&key) {
        out.push(node.path.clone());
        for child in &node.children {
            collect_expanded(child, expanded, out);
        }
    }
}

fn load_children(entry: &mut TreeEntry) -> (bool, bool) {
    let Ok(read_dir) = fs::read_dir(&entry.path) else {
        return (false, false);
    };
    let mut has_git = false;
    let mut raw_items: Vec<(PathBuf, String, bool)> = Vec::new();
    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            has_git = true;
        }
        if is_ignored_name(&name) {
            continue;
        }
        let path = entry.path.join(&name);
        let is_folder = fs::symlink_metadata(&path)
            .map(|m| m.is_dir() && !m.file_type().is_symlink())
            .unwrap_or(false);
        raw_items.push((path, name, is_folder));
    }

    raw_items.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| natural_cmp(&a.1, &b.1)));

    let mut existing: HashMap<String, TreeEntry> = entry
        .children
        .drain(..)
        .map(|c| (platform_path_key(&c.path), c))
        .collect();

    let next_depth = entry.depth + 1;
    entry.children = raw_items
        .into_iter()
        .map(|(path, _, is_folder)| {
            let key = platform_path_key(&path);
            if let Some(mut cached) = existing.remove(&key) {
                if cached.is_folder == is_folder {
                    cached.depth = next_depth;
                    return cached;
                }
            }
            TreeEntry::new(path, is_folder, next_depth)
        })
        .collect();
    entry.loaded = true;
    (true, has_git)
}

/// Natural case-insensitive filename comparison (aligns with macOS `localizedStandardCompare`).
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(&ac), Some(&bc)) if ac.is_ascii_digit() && bc.is_ascii_digit() => {
                let mut an = String::new();
                while let Some(&c) = ai.peek() {
                    if c.is_ascii_digit() {
                        an.push(c);
                        ai.next();
                    } else {
                        break;
                    }
                }
                let mut bn = String::new();
                while let Some(&c) = bi.peek() {
                    if c.is_ascii_digit() {
                        bn.push(c);
                        bi.next();
                    } else {
                        break;
                    }
                }
                let at = an.trim_start_matches('0');
                let bt = bn.trim_start_matches('0');
                let ord = at.len().cmp(&bt.len()).then_with(|| at.cmp(bt));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(_), Some(_)) => {
                let (Some(a_ch), Some(b_ch)) = (ai.next(), bi.next()) else {
                    return a.cmp(b);
                };
                let ac = a_ch.to_lowercase().next().unwrap_or('\0');
                let bc = b_ch.to_lowercase().next().unwrap_or('\0');
                let ord = ac.cmp(&bc);
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sorting_orders_numbers_human_style() {
        let mut names = vec!["file10.rs", "file2.rs", "file1.rs", "Alpha.rs", "beta.rs"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            vec!["Alpha.rs", "beta.rs", "file1.rs", "file2.rs", "file10.rs"]
        );
    }
}
