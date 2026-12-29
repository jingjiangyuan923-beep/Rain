//! Project file name validation, copy collision suffixing, and import preview state.
//! Mirrors `Sources/Rain/Project/ProjectFiles.swift` and `PendingImports` in `Explorer.swift`.

use std::fs;
use std::path::{Path, PathBuf};

pub const IGNORED_NAMES: &[&str] = &[".DS_Store", ".git", ".build"];

const WINDOWS_RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOpError {
    InvalidName,
    HiddenName,
    RecursiveCopy,
    Unsaved,
    AlreadyExists(PathBuf),
    Io(String),
}

impl std::fmt::Display for FileOpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName => write!(
                f,
                "请输入有效的名称，不能包含路径分隔符、Windows 非法字符或系统保留名。"
            ),
            Self::HiddenName => write!(f, "目录树会隐藏这个名称，请换一个名称。"),
            Self::RecursiveCopy => write!(f, "不能把文件夹复制到自身或其子目录。"),
            Self::Unsaved => write!(f, "有文件尚未保存，请先完成输入或处理保存冲突后再试。"),
            Self::AlreadyExists(p) => write!(f, "目标已存在：{}", p.display()),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FileOpError {}

pub fn is_ignored_name(name: &str) -> bool {
    IGNORED_NAMES.contains(&name)
}

/// Validate a file or folder name for Windows 11 (and macOS) safety.
pub fn destination(parent: &Path, name: &str) -> Result<PathBuf, FileOpError> {
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err(FileOpError::InvalidName);
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if WINDOWS_RESERVED_STEMS.contains(&stem.as_str()) {
        return Err(FileOpError::InvalidName);
    }
    if is_ignored_name(name) {
        return Err(FileOpError::HiddenName);
    }
    Ok(parent.join(name))
}

/// Compute a non-colliding copy name using Rain's " 副本" / " 副本 N" convention.
pub fn next_copy_name<F>(original_name: &str, is_folder: bool, mut exists: F) -> String
where
    F: FnMut(&str) -> bool,
{
    if !exists(original_name) {
        return original_name.to_string();
    }
    let (stem, ext) = if is_folder {
        (original_name, "")
    } else {
        match original_name.rfind('.') {
            Some(pos) if pos > 0 => (&original_name[..pos], &original_name[pos + 1..]),
            _ => (original_name, ""),
        }
    };
    let mut number = 1usize;
    loop {
        let suffix = if number == 1 {
            " 副本".to_string()
        } else {
            format!(" 副本 {number}")
        };
        let candidate = if ext.is_empty() {
            format!("{stem}{suffix}")
        } else {
            format!("{stem}{suffix}.{ext}")
        };
        if !exists(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

pub fn create_entry(parent: &Path, name: &str, folder: bool) -> Result<PathBuf, FileOpError> {
    let target = destination(parent, name)?;
    if target.exists() {
        return Err(FileOpError::AlreadyExists(target));
    }
    if folder {
        fs::create_dir(&target).map_err(|e| FileOpError::Io(e.to_string()))?;
    } else {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| FileOpError::Io(e.to_string()))?;
    }
    Ok(target)
}

/// Returns `true` when `new_name` (trimmed) is byte-for-byte identical to `source`'s current
/// filename — so submitting an unedited rename modal can close as a pure no-op while still
/// allowing case-only renames (such as `readme.md` -> `README.md`) on Windows NTFS.
pub fn is_unchanged_rename(source: &Path, new_name: &str) -> bool {
    let trimmed = new_name.trim();
    !trimmed.is_empty() && source.file_name().and_then(|n| n.to_str()) == Some(trimmed)
}

/// Rename a file or folder, allowing case-only renames on Windows NTFS while preventing
/// accidental clobbering of an unrelated existing file.
pub fn rename_entry(source: &Path, new_name: &str) -> Result<PathBuf, FileOpError> {
    let parent = source
        .parent()
        .ok_or_else(|| FileOpError::Io("missing parent".into()))?;
    let target = destination(parent, new_name)?;
    let same_case_insensitive = source
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case(new_name))
        .unwrap_or(false);
    if target.exists() && !same_case_insensitive {
        return Err(FileOpError::AlreadyExists(target));
    }
    fs::rename(source, &target).map_err(|e| FileOpError::Io(e.to_string()))?;
    Ok(target)
}

pub fn copy_into(source: &Path, parent: &Path) -> Result<PathBuf, FileOpError> {
    let meta = fs::symlink_metadata(source).map_err(|e| FileOpError::Io(e.to_string()))?;
    let is_folder = meta.is_dir() && !meta.file_type().is_symlink();
    if is_folder {
        let canon_src = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
        let canon_parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        if canon_parent == canon_src || canon_parent.starts_with(&canon_src) {
            return Err(FileOpError::RecursiveCopy);
        }
    }
    let orig_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(FileOpError::InvalidName)?;
    let chosen = next_copy_name(orig_name, is_folder, |cand| parent.join(cand).exists());
    let target = destination(parent, &chosen)?;
    if is_folder {
        copy_dir_recursive(source, &target).map_err(|e| FileOpError::Io(e.to_string()))?;
    } else {
        fs::copy(source, &target).map_err(|e| FileOpError::Io(e.to_string()))?;
    }
    Ok(target)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

/// Tracks queued drag-in imports so only a single imported file auto-opens when all copies finish.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PendingImports {
    count: usize,
    preview_latest: bool,
}

impl PendingImports {
    pub fn is_copying(&self) -> bool {
        self.count > 0
    }

    pub fn begin(&mut self, item_count: usize) {
        self.count += 1;
        self.preview_latest = item_count == 1;
    }

    pub fn cancel_preview(&mut self) {
        self.preview_latest = false;
    }

    pub fn finish(&mut self, last_copy: Option<(PathBuf, bool)>) -> Option<PathBuf> {
        self.count = self.count.saturating_sub(1);
        if self.is_copying() || !self.preview_latest {
            return None;
        }
        match last_copy {
            Some((path, false)) => Some(path),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_windows_and_hidden_names() {
        let parent = Path::new(r"C:\project");
        assert!(destination(parent, "Note.md").is_ok());
        assert!(destination(parent, "笔记 副本.md").is_ok());

        for bad in [
            "",
            "   ",
            ".",
            "..",
            "a/b",
            r"a\b",
            "a:b",
            "a*b",
            "a?b",
            "a|b",
            "CON",
            "nul.txt",
            "trailing.",
            "trailing ",
            "bad\0name",
        ] {
            assert_eq!(
                destination(parent, bad),
                Err(FileOpError::InvalidName),
                "name={bad:?}"
            );
        }
        for hidden in [".git", ".build", ".DS_Store"] {
            assert_eq!(destination(parent, hidden), Err(FileOpError::HiddenName));
        }
    }

    #[test]
    fn copy_suffix_and_pending_imports() {
        let existing = ["note.md", "note 副本.md"];
        let name = next_copy_name("note.md", false, |c| existing.contains(&c));
        assert_eq!(name, "note 副本 2.md");

        let mut imports = PendingImports::default();
        let file = PathBuf::from(r"C:\project\笔记 副本.md");
        let folder = PathBuf::from(r"C:\project\folder.pdf");

        imports.begin(1);
        imports.begin(1);
        assert_eq!(imports.finish(Some((PathBuf::from("a.txt"), false))), None);
        assert!(imports.is_copying());
        assert_eq!(
            imports.finish(Some((file.clone(), false))),
            Some(file.clone())
        );
        assert!(!imports.is_copying());

        imports.begin(1);
        assert_eq!(imports.finish(Some((folder, true))), None);
        imports.begin(2);
        assert_eq!(imports.finish(Some((file.clone(), false))), None);
        imports.begin(1);
        imports.cancel_preview();
        assert_eq!(imports.finish(Some((file, false))), None);
    }

    #[test]
    fn unchanged_rename_detects_exact_same_name_but_allows_case_change() {
        let src = Path::new("/project/readme.md");
        assert!(is_unchanged_rename(src, "readme.md"));
        assert!(is_unchanged_rename(src, "  readme.md "));
        assert!(!is_unchanged_rename(src, "README.md"));
        assert!(!is_unchanged_rename(src, "notes.md"));
    }
}
