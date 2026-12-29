//! Parallel project-wide literal search and fingerprint-verified safe replace.
//! Mirrors `Sources/Rain/Search/ProjectSearch.swift`.

use crate::core::files::IGNORED_NAMES;
use crate::core::fingerprint::FileFingerprint;
use crate::core::formats::PreviewKind;
use crate::core::git::{read_git_status, repository_root, GitStatus};
use crate::core::path_util::platform_path_key;
use crate::core::text_file::{read_utf8_file, write_bytes_safely, SEARCH_FILE_LIMIT};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

fn shared_search_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(2).clamp(1, 6))
            .unwrap_or(2);
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .thread_name(|i| format!("rio-search-{i}"))
            .build()
            .ok()
    })
    .as_ref()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: PathBuf,
    pub fingerprint: FileFingerprint,
    /// Byte range inside the file's UTF-8 content.
    pub byte_range: Range<usize>,
    pub line: usize,
    pub snippet: String,
    /// Byte range inside `snippet`.
    pub highlight: Range<usize>,
}

impl SearchHit {
    pub fn matches_text(&self, text: &str) -> bool {
        self.fingerprint == FileFingerprint::of_bytes(text.as_bytes())
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub files: usize,
    pub truncated: bool,
    pub unreadable: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ReplaceReport {
    pub count: usize,
    pub written: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
}

pub struct ProjectSearch {
    pub root: PathBuf,
    pub query: String,
    pub case_sensitive: bool,
}

impl ProjectSearch {
    fn is_excluded_dir_or_file(name: &str) -> bool {
        IGNORED_NAMES.contains(&name) || matches!(name, "node_modules" | ".rain-backups" | "target")
    }

    pub fn scan(
        &self,
        open_buffers: &HashMap<String, String>,
        cancelled: &AtomicBool,
    ) -> SearchResults {
        let mut results = SearchResults::default();
        if self.query.is_empty() {
            return results;
        }

        let mut candidates = Vec::new();
        let mut unreadable_dirs = 0usize;
        let repo = repository_root(&self.root);
        let inherited = repo.as_deref().and_then(|r| {
            if r == self.root {
                None
            } else {
                read_git_status(r, &[])
            }
        });
        Self::collect_files(
            &self.root,
            inherited.as_ref(),
            cancelled,
            true,
            &mut candidates,
            &mut unreadable_dirs,
        );
        results.unreadable += unreadable_dirs;

        if cancelled.load(Ordering::Relaxed) {
            return results;
        }

        let search_one = |path: &PathBuf| -> (Vec<SearchHit>, bool) {
            if cancelled.load(Ordering::Relaxed) {
                return (Vec::new(), false);
            }
            let key = platform_path_key(path);
            let content = if let Some(buf) = open_buffers.get(&key) {
                buf.clone()
            } else {
                match read_utf8_file(path, SEARCH_FILE_LIMIT) {
                    Ok(text) => text,
                    Err(crate::core::text_file::TextReadError::TooLarge)
                    | Err(crate::core::text_file::TextReadError::InvalidEncoding)
                    | Err(crate::core::text_file::TextReadError::NotRegularFile) => {
                        return (Vec::new(), false)
                    }
                    Err(crate::core::text_file::TextReadError::Io(_)) => return (Vec::new(), true),
                }
            };
            let hits = find_hits_in_text(
                path,
                &content,
                &self.query,
                self.case_sensitive,
                usize::MAX,
                cancelled,
            );
            (hits, false)
        };

        let per_file: Vec<(Vec<SearchHit>, bool)> = if let Some(pool) = shared_search_pool() {
            pool.install(|| candidates.par_iter().map(search_one).collect())
        } else {
            candidates.iter().map(search_one).collect()
        };

        for (hits, unreadable) in per_file {
            if unreadable {
                results.unreadable += 1;
            }
            if !hits.is_empty() {
                results.files += 1;
                results.hits.extend(hits);
            }
        }

        results
    }

    /// List all non-ignored regular files under `root` (including docs/media) for Ctrl+P Quick Open.
    pub fn list_all_files(root: &Path, cancelled: &AtomicBool) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut unreadable = 0usize;
        let repo = repository_root(root);
        let inherited = repo.as_deref().and_then(|r| {
            if r == root {
                None
            } else {
                read_git_status(r, &[])
            }
        });
        Self::collect_files(
            root,
            inherited.as_ref(),
            cancelled,
            false,
            &mut out,
            &mut unreadable,
        );
        out
    }

    fn collect_files(
        dir: &Path,
        inherited_git: Option<&GitStatus>,
        cancelled: &AtomicBool,
        text_only: bool,
        out: &mut Vec<PathBuf>,
        unreadable: &mut usize,
    ) {
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            *unreadable += 1;
            return;
        };
        let mut items: Vec<_> = entries.filter_map(|e| e.ok()).collect();
        items.sort_by_key(|e| e.file_name());

        let has_git = items.iter().any(|e| e.file_name() == ".git");
        let local_git = if has_git {
            read_git_status(dir, &[])
        } else {
            None
        };
        let git = local_git.as_ref().or(inherited_git);

        for item in items {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            if Self::is_excluded_dir_or_file(&name) {
                continue;
            }
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if git
                .and_then(|g| g.change_for_path(&path))
                .map(|c| c.is_ignored())
                .unwrap_or(false)
            {
                continue;
            }
            if meta.is_dir() {
                Self::collect_files(&path, git, cancelled, text_only, out, unreadable);
            } else if meta.is_file()
                && (!text_only
                    || PreviewKind::from_path(&path)
                        .map(|k| k.is_text_backed())
                        .unwrap_or(true))
            {
                out.push(path);
            }
        }
    }

    /// Replace only reviewed hits whose file fingerprint still matches and is not in `protected_keys`.
    pub fn replace(
        hits: &[SearchHit],
        replacement: &str,
        protected_keys: &HashSet<String>,
    ) -> ReplaceReport {
        let mut report = ReplaceReport::default();
        let mut grouped: HashMap<PathBuf, Vec<&SearchHit>> = HashMap::new();
        for hit in hits {
            grouped.entry(hit.path.clone()).or_default().push(hit);
        }

        for (path, mut matches) in grouped {
            let key = platform_path_key(&path);
            if protected_keys.contains(&key) {
                report.skipped.push(path);
                continue;
            }
            if fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(true)
            {
                report.skipped.push(path);
                continue;
            }
            let Ok(current) = read_utf8_file(&path, SEARCH_FILE_LIMIT) else {
                report.skipped.push(path);
                continue;
            };
            if !matches[0].matches_text(&current) {
                report.skipped.push(path);
                continue;
            }
            matches.sort_by_key(|h| h.byte_range.start);
            let mut updated = current;
            let mut valid = true;
            for hit in matches.iter().rev() {
                if hit.byte_range.end > updated.len()
                    || !updated.is_char_boundary(hit.byte_range.start)
                    || !updated.is_char_boundary(hit.byte_range.end)
                {
                    valid = false;
                    break;
                }
                updated.replace_range(hit.byte_range.clone(), replacement);
            }
            if !valid {
                report.skipped.push(path);
                continue;
            }
            match write_bytes_safely(&path, updated.as_bytes()) {
                Ok(()) => {
                    report.count += matches.len();
                    report.written.push(path);
                }
                Err(_) => report.skipped.push(path),
            }
        }
        report
    }
}

pub fn find_hits_in_text(
    path: &Path,
    text: &str,
    query: &str,
    case_sensitive: bool,
    limit: usize,
    cancelled: &AtomicBool,
) -> Vec<SearchHit> {
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut fp: Option<FileFingerprint> = None;

    let ranges = find_literal_ranges(text, query, case_sensitive, limit, cancelled);
    if ranges.is_empty() {
        return hits;
    }

    let mut line = 1usize;
    let mut prev_pos = 0usize;
    for byte_range in ranges {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let fingerprint = fp
            .get_or_insert_with(|| FileFingerprint::of_bytes(text.as_bytes()))
            .clone();
        line += text[prev_pos..byte_range.start]
            .bytes()
            .filter(|&b| b == b'\n')
            .count();
        prev_pos = byte_range.start;

        let (snippet, highlight) = extract_snippet(text, byte_range.clone());
        hits.push(SearchHit {
            path: path.to_path_buf(),
            fingerprint,
            byte_range,
            line,
            snippet,
            highlight,
        });
    }
    hits
}

pub fn find_literal_ranges(
    text: &str,
    query: &str,
    case_sensitive: bool,
    limit: usize,
    cancelled: &AtomicBool,
) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    if query.is_empty() || limit == 0 {
        return out;
    }
    if case_sensitive {
        let mut offset = 0;
        while offset < text.len() && out.len() < limit && !cancelled.load(Ordering::Relaxed) {
            let Some(pos) = text[offset..].find(query) else {
                break;
            };
            let start = offset + pos;
            let end = start + query.len();
            out.push(start..end);
            offset = end;
        }
    } else if query.is_ascii() {
        let needle = query.to_ascii_lowercase();
        let nb = needle.as_bytes();
        let tb = text.as_bytes();
        let mut i = 0;
        while i + nb.len() <= tb.len() && out.len() < limit && !cancelled.load(Ordering::Relaxed) {
            if tb[i..i + nb.len()].eq_ignore_ascii_case(nb)
                && text.is_char_boundary(i)
                && text.is_char_boundary(i + nb.len())
            {
                out.push(i..i + nb.len());
                i += nb.len();
            } else {
                i += 1;
            }
        }
    } else {
        // Unicode-safe case-insensitive search preserving original byte offsets.
        let needle_chars: Vec<char> = query.to_lowercase().chars().collect();
        let text_indices: Vec<(usize, char)> = text.char_indices().collect();
        let mut idx = 0;
        while idx < text_indices.len() && out.len() < limit && !cancelled.load(Ordering::Relaxed) {
            let mut matched = true;
            let mut t_i = idx;
            let mut n_i = 0;
            while n_i < needle_chars.len() {
                if t_i >= text_indices.len() {
                    matched = false;
                    break;
                }
                let lower: Vec<char> = text_indices[t_i].1.to_lowercase().collect();
                if n_i + lower.len() > needle_chars.len()
                    || needle_chars[n_i..n_i + lower.len()] != lower[..]
                {
                    matched = false;
                    break;
                }
                n_i += lower.len();
                t_i += 1;
            }
            if matched {
                let start = text_indices[idx].0;
                let end = if t_i < text_indices.len() {
                    text_indices[t_i].0
                } else {
                    text.len()
                };
                out.push(start..end);
                idx = t_i.max(idx + 1);
            } else {
                idx += 1;
            }
        }
    }
    out
}

fn extract_snippet(text: &str, range: Range<usize>) -> (String, Range<usize>) {
    let mut start = range.start;
    for (back_chars, (idx, ch)) in text[..range.start].char_indices().rev().enumerate() {
        if ch == '\n' || ch == '\r' || back_chars >= 28 {
            break;
        }
        start = idx;
    }

    let mut end = range.end;
    for (fwd_chars, (rel, ch)) in text[range.end..].char_indices().enumerate() {
        if ch == '\n' || ch == '\r' || fwd_chars >= 80 {
            break;
        }
        end = range.end + rel + ch.len_utf8();
    }

    let snippet = text[start..end].to_string();
    let highlight = (range.start - start)..(range.end - start);
    (snippet, highlight)
}

/// Pre-normalized Quick Open index entry avoiding per-frame path stripping and lowercasing.
#[derive(Debug, Clone)]
pub struct IndexedFile {
    pub path: PathBuf,
    pub rel: String,
    rel_lower: String,
}

impl IndexedFile {
    pub fn new(path: PathBuf, root: Option<&Path>) -> Self {
        let rel = root
            .and_then(|r| path.strip_prefix(r).ok())
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let rel_lower = rel.to_lowercase();
        Self {
            path,
            rel,
            rel_lower,
        }
    }

    /// Zero-allocation fuzzy match against an already trimmed & lowercased query.
    pub fn score_lowered_query(&self, query_lower: &str) -> Option<i32> {
        fuzzy_match_normalized(query_lower, &self.rel_lower)
    }
}

/// Score how well `query` matches a project-relative path for Ctrl+P Quick Open.
/// Higher scores rank first; returns `None` when characters of `query` do not match in order.
pub fn fuzzy_match_path(query: &str, rel_path: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    let normalized = rel_path.replace('\\', "/").to_lowercase();
    fuzzy_match_normalized(&q, &normalized)
}

fn fuzzy_match_normalized(q: &str, normalized: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(-(normalized.len() as i32));
    }
    let file_name = normalized.rsplit('/').next().unwrap_or(normalized);

    if file_name == q {
        return Some(10_000 - normalized.len() as i32);
    }
    if file_name.starts_with(q) {
        return Some(8_000 - file_name.len() as i32 * 4 - normalized.len() as i32);
    }
    if let Some(pos) = file_name.find(q) {
        return Some(6_000 - pos as i32 * 10 - normalized.len() as i32);
    }
    if let Some(pos) = normalized.find(q) {
        return Some(4_000 - pos as i32 * 4 - normalized.len() as i32);
    }

    // Subsequence match across normalized relative path with word-boundary & consecutive bonuses.
    let mut score = 1_000i32;
    let mut q_chars = q.chars().peekable();
    let mut prev_matched = false;
    let mut prev_sep = true;
    for ch in normalized.chars() {
        if q_chars.peek() == Some(&ch) {
            q_chars.next();
            score += if prev_matched { 18 } else { 6 };
            if prev_sep {
                score += 24;
            }
            prev_matched = true;
        } else {
            prev_matched = false;
            score -= 1;
        }
        prev_sep = matches!(ch, '/' | '_' | '-' | '.' | ' ');
    }
    if q_chars.peek().is_none() {
        Some(score - normalized.len() as i32)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_chinese_and_case_insensitive_hits_with_bounded_snippets() {
        let cancel = AtomicBool::new(false);
        let text = "第一行 hello world\n第二行 HELLO 中文测试\n第三行 end";
        let hits = find_hits_in_text(Path::new("a.rs"), text, "hello", false, 100, &cancel);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, 1);
        assert_eq!(&hits[0].snippet[hits[0].highlight.clone()], "hello");
        assert_eq!(hits[1].line, 2);
        assert_eq!(&hits[1].snippet[hits[1].highlight.clone()], "HELLO");

        let exact = find_hits_in_text(Path::new("a.rs"), text, "HELLO", true, 100, &cancel);
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].line, 2);
    }

    #[test]
    fn fuzzy_path_ranking_prefers_basename_prefix_over_deep_subsequence() {
        let s_exact = fuzzy_match_path("workspace.rs", "src/ui/workspace.rs").unwrap();
        let s_prefix = fuzzy_match_path("work", "src/ui/workspace.rs").unwrap();
        let s_subseq = fuzzy_match_path("wsrs", "src/ui/workspace.rs").unwrap();
        assert!(s_exact > s_prefix);
        assert!(s_prefix > s_subseq);
        assert!(fuzzy_match_path("zzz", "src/ui/workspace.rs").is_none());
    }
}
