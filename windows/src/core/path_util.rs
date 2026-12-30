//! Cross-platform and Windows-specific path normalization, breadcrumb display,
//! and shell argument escaping for drag-and-drop into terminals.

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    PowerShell,
    Cmd,
    Posix,
}

/// Normalize a path string into a canonical lookup key.
/// On Windows paths (or when `case_insensitive` is true), drive letters and components
/// are lowercased and separators normalized to `/`.
pub fn normalized_key(path: &Path, case_insensitive: bool) -> String {
    let raw = strip_verbatim_prefix(&path.to_string_lossy());
    let unified = raw.replace('\\', "/");
    let trimmed = if unified.len() > 1 && !is_drive_root(&unified) {
        unified.trim_end_matches('/').to_string()
    } else {
        unified
    };
    if case_insensitive {
        trimmed.to_lowercase()
    } else {
        trimmed
    }
}

pub fn platform_path_key(path: &Path) -> String {
    normalized_key(path, cfg!(windows))
}

fn is_drive_root(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/'
}

/// Strip Windows extended-length prefixes (`\\?\` or `\\?\UNC\`) for clean UI display.
pub fn strip_verbatim_prefix(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
}

/// Build the parsing name that Explorer receives when dragging a tree entry.
pub fn shell_drag_path(path: &Path) -> PathBuf {
    // SHParseDisplayName rejects the verbatim drive and UNC paths returned by canonicalize.
    // Preserve other namespaces and never substitute a lossy filename.
    if let Some(name) = path.to_str() {
        if let Some(rest) = name.strip_prefix(r"\\?\") {
            let bytes = rest.as_bytes();
            if rest.starts_with(r"UNC\")
                || (bytes.first().is_some_and(u8::is_ascii_alphabetic)
                    && rest[1..].starts_with(r":\"))
            {
                return PathBuf::from(strip_verbatim_prefix(name));
            }
        }
    }
    path.to_path_buf()
}

/// Apply Windows extended-length prefix when needed for paths exceeding MAX_PATH.
pub fn to_windows_long_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s.starts_with(r"\\?\") || s.len() < 248 {
        return path.to_path_buf();
    }
    if let Some(unc) = s.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else {
        PathBuf::from(format!(r"\\?\{s}"))
    }
}

/// Build breadcrumb segments relative to the opened project root (including root folder name).
pub fn breadcrumb_segments(file: &Path, project_root: Option<&Path>) -> Vec<String> {
    let clean_file = PathBuf::from(strip_verbatim_prefix(&file.to_string_lossy()));
    if let Some(root) = project_root {
        let clean_root = PathBuf::from(strip_verbatim_prefix(&root.to_string_lossy()));
        let file_key = normalized_key(&clean_file, cfg!(windows));
        let root_key = normalized_key(&clean_root, cfg!(windows));
        let prefix = if root_key.ends_with('/') {
            root_key.clone()
        } else {
            format!("{root_key}/")
        };
        if file_key.starts_with(&prefix) {
            let mut parts = Vec::new();
            if let Some(root_name) = clean_root.file_name().and_then(|n| n.to_str()) {
                parts.push(root_name.to_string());
            }
            let rel_count = clean_root.components().count();
            for comp in clean_file.components().skip(rel_count) {
                if let Component::Normal(os) = comp {
                    parts.push(os.to_string_lossy().into_owned());
                }
            }
            if !parts.is_empty() {
                return parts;
            }
        }
    }
    clean_file
        .components()
        .filter_map(|c| match c {
            Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().into_owned()),
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

pub fn format_breadcrumb(file: &Path, project_root: Option<&Path>) -> String {
    breadcrumb_segments(file, project_root).join("   ›   ")
}

/// Format absolute file/folder paths for insertion into a terminal input prompt.
/// Rejects relative paths and any path containing ASCII/Unicode control characters
/// so dragged paths can never inject newlines or terminal escape sequences.
pub fn shell_drop_text(paths: &[String], shell: ShellKind) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(paths.len());
    for raw in paths {
        let path = strip_verbatim_prefix(raw);
        if !is_absolute_path_str(&path) || path.chars().any(|c| c.is_control()) {
            return None;
        }
        out.push(escape_single_path(&path, shell));
    }
    Some(out.join(" "))
}

fn is_absolute_path_str(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with(r"\\") {
        return true;
    }
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

fn escape_single_path(path: &str, shell: ShellKind) -> String {
    match shell {
        ShellKind::PowerShell => {
            let safe = path.chars().all(|c| {
                c.is_alphanumeric()
                    || matches!(
                        c,
                        '\\' | '/' | ':' | '-' | '.' | '_' | '+' | '@' | '%' | '='
                    )
            });
            if safe {
                path.to_string()
            } else {
                format!("'{}'", path.replace('\'', "''"))
            }
        }
        ShellKind::Cmd => {
            let needs_quote = path.chars().any(|c| {
                c.is_whitespace()
                    || matches!(c, '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%' | '!')
            });
            if !needs_quote && !path.contains('"') {
                path.to_string()
            } else {
                // Inside cmd double-quotes, escape embedded quotes and percent signs safely.
                let escaped = path.replace('"', "\"\"").replace('%', "%%");
                format!("\"{escaped}\"")
            }
        }
        ShellKind::Posix => {
            // Convert Windows drive backslashes (e.g. `C:\Users\...`) to forward slashes for
            // BusyBox-w32 / Git Bash while preserving pure POSIX paths untouched.
            let b = path.as_bytes();
            let normalized: std::borrow::Cow<'_, str> =
                if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
                    std::borrow::Cow::Owned(path.replace('\\', "/"))
                } else {
                    std::borrow::Cow::Borrowed(path)
                };
            let safe = normalized.chars().all(|c| {
                c.is_alphanumeric()
                    || matches!(c, '/' | '-' | '.' | '_' | '+' | '@' | '%' | ':' | ',' | '=')
            });
            if safe {
                normalized.into_owned()
            } else {
                format!("'{}'", normalized.replace('\'', r"'\''"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_drop_escaping_and_control_rejection() {
        assert_eq!(
            shell_drop_text(&[r"C:\项目\Rain.rs".into()], ShellKind::PowerShell).as_deref(),
            Some(r"C:\项目\Rain.rs")
        );
        assert_eq!(
            shell_drop_text(
                &[r"C:\My Docs\a b.txt".into(), r"C:\it's\$x.rs".into()],
                ShellKind::PowerShell
            )
            .as_deref(),
            Some(r"'C:\My Docs\a b.txt' 'C:\it''s\$x.rs'")
        );
        assert_eq!(
            shell_drop_text(&[r"C:\My Docs\a&b.txt".into()], ShellKind::Cmd).as_deref(),
            Some(r#""C:\My Docs\a&b.txt""#)
        );
        assert_eq!(
            shell_drop_text(&["/a b".into(), "/it's/$x".into()], ShellKind::Posix).as_deref(),
            Some(r"'/a b' '/it'\''s/$x'")
        );
        assert_eq!(
            shell_drop_text(&[r"C:\My Docs\设计笔记.md".into()], ShellKind::Posix).as_deref(),
            Some(r"'C:/My Docs/设计笔记.md'")
        );
        assert_eq!(shell_drop_text(&[], ShellKind::PowerShell), None);
        assert_eq!(
            shell_drop_text(&["relative\\file.rs".into()], ShellKind::PowerShell),
            None
        );
        for ctrl in ['\n', '\r', '\t', '\x1b'] {
            assert_eq!(
                shell_drop_text(
                    &[r"C:\ok.rs".into(), format!(r"C:\bad{ctrl}name.rs")],
                    ShellKind::PowerShell
                ),
                None
            );
        }
    }

    #[test]
    fn shell_drag_uses_explorer_names_for_canonical_tree_paths() {
        for (tree, shell) in [
            (r"\\?\C:\项目\a b.txt", r"C:\项目\a b.txt"),
            (r"\\?\UNC\server\share\目录", r"\\server\share\目录"),
            (r"D:\notes.txt", r"D:\notes.txt"),
            (r"\\?\Volume{test}\note", r"\\?\Volume{test}\note"),
        ] {
            assert_eq!(shell_drag_path(Path::new(tree)), Path::new(shell));
        }
    }

    #[test]
    fn verbatim_prefix_and_case_insensitive_key() {
        assert_eq!(strip_verbatim_prefix(r"\\?\C:\Users\dev"), r"C:\Users\dev");
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share\a.txt"),
            r"\\server\share\a.txt"
        );
        assert_eq!(
            normalized_key(Path::new(r"C:\Users\dev\Rain\"), true),
            "c:/users/dev/rain"
        );
    }
}
