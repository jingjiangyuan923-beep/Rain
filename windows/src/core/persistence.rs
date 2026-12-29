//! Pure persistence & conflict state machine for text documents.
//! Mirrors `Sources/Rain/Editor/DocumentPersistence.swift`.

use crate::core::fingerprint::FileFingerprint;
use crate::core::text_file::{write_bytes_safely, DecodedText, LineEnding};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Written(FileFingerprint),
    Conflict,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPersistence {
    pub path: PathBuf,
    pub has_bom: bool,
    pub line_ending: LineEnding,
    pub base_fingerprint: Option<FileFingerprint>,
    pub disk_token: Option<(u64, u128)>,
    pub dirty: bool,
    pub conflict: bool,
    pub save_failure: Option<String>,
    pub did_autosave: bool,
    pub pending_save: bool,
    pub check_after_save: bool,
    pub revision: u64,
}

impl DocumentPersistence {
    pub fn new(path: PathBuf, has_bom: bool, line_ending: LineEnding, base_bytes: &[u8]) -> Self {
        let disk_token = Self::disk_version_token(&path);
        Self {
            path,
            has_bom,
            line_ending,
            base_fingerprint: Some(FileFingerprint::of_bytes(base_bytes)),
            disk_token,
            dirty: false,
            conflict: false,
            save_failure: None,
            did_autosave: false,
            pending_save: false,
            check_after_save: false,
            revision: 0,
        }
    }

    pub fn new_preview_only(path: PathBuf) -> Self {
        // Never synchronously hash huge read-only logs or binary media files on the UI thread.
        Self {
            path,
            has_bom: false,
            line_ending: LineEnding::Lf,
            base_fingerprint: None,
            disk_token: None,
            dirty: false,
            conflict: false,
            save_failure: None,
            did_autosave: false,
            pending_save: false,
            check_after_save: false,
            revision: 0,
        }
    }

    pub fn save_notice(&self) -> &'static str {
        if self.conflict {
            if self.dirty {
                "磁盘已更改，自动保存暂停"
            } else {
                "磁盘文件已更改"
            }
        } else if self.save_failure.is_some() {
            "自动保存失败，按 Ctrl+S 重试"
        } else if self.dirty {
            "待保存"
        } else if self.did_autosave {
            "已自动保存"
        } else {
            ""
        }
    }

    pub fn has_warning(&self) -> bool {
        self.conflict || self.save_failure.is_some()
    }

    /// O(1) edit marker for the UI keystroke hot path; exact SHA-256 verification runs off-thread
    /// when autosaving or saving manually.
    pub fn mark_dirty_fast(&mut self) {
        self.revision += 1;
        self.dirty = true;
        self.did_autosave = false;
        self.save_failure = None;
    }

    pub fn mark_modified(&mut self, current_text: &str) {
        self.revision += 1;
        let current_bytes = DecodedText::encode_bytes(current_text, self.has_bom, self.line_ending);
        let current_fp = FileFingerprint::of_bytes(&current_bytes);
        self.dirty = self.pending_save || self.base_fingerprint.as_ref() != Some(&current_fp);
        self.did_autosave = false;
        self.save_failure = None;
    }

    pub fn reset_baseline(&mut self, decoded: &DecodedText, raw_bytes: &[u8]) {
        self.has_bom = decoded.has_bom;
        self.line_ending = decoded.line_ending;
        self.base_fingerprint = Some(FileFingerprint::of_bytes(raw_bytes));
        self.disk_token = Self::disk_version_token(&self.path);
        self.dirty = false;
        self.conflict = false;
        self.did_autosave = false;
        self.save_failure = None;
        self.revision += 1;
    }

    pub fn relocate(&mut self, new_path: PathBuf) {
        self.path = new_path;
    }

    /// Check disk fingerprint against baseline and decide whether to reload or flag conflict.
    pub fn evaluate_external_disk(
        &mut self,
        disk_fp: Option<FileFingerprint>,
    ) -> ExternalDiskAction {
        let differs = disk_fp != self.base_fingerprint;
        if !differs {
            self.conflict = false;
            return ExternalDiskAction::Unchanged;
        }
        if !self.dirty && disk_fp.is_some() {
            self.conflict = false;
            return ExternalDiskAction::ReloadFromDisk;
        }
        self.conflict = true;
        ExternalDiskAction::Conflict
    }

    /// Perform a verified write (used both by background autosave worker and Ctrl+S).
    /// When `allow_overwrite_conflict` is false, refuses to overwrite if disk fingerprint changed.
    pub fn perform_verified_write(
        path: &Path,
        expected_base: Option<&FileFingerprint>,
        text: &str,
        has_bom: bool,
        line_ending: LineEnding,
        allow_overwrite_conflict: bool,
    ) -> SaveOutcome {
        if !allow_overwrite_conflict {
            let current_disk = FileFingerprint::of_path(path);
            if current_disk.as_ref() != expected_base {
                return SaveOutcome::Conflict;
            }
        }
        let encoded = DecodedText::encode_bytes(text, has_bom, line_ending);
        match write_bytes_safely(path, &encoded) {
            Ok(()) => SaveOutcome::Written(FileFingerprint::of_bytes(&encoded)),
            Err(e) => SaveOutcome::Failed(e.to_string()),
        }
    }

    /// Apply outcome of a completed save while preserving edits made during the save.
    pub fn apply_save_outcome(&mut self, outcome: SaveOutcome, automatic: bool, latest_text: &str) {
        self.pending_save = false;
        match outcome {
            SaveOutcome::Written(new_fp) => {
                self.base_fingerprint = Some(new_fp.clone());
                self.disk_token = Self::disk_version_token(&self.path);
                let latest_bytes =
                    DecodedText::encode_bytes(latest_text, self.has_bom, self.line_ending);
                self.dirty = FileFingerprint::of_bytes(&latest_bytes) != new_fp;
                self.conflict = false;
                self.did_autosave = automatic && !self.dirty;
                self.save_failure = None;
            }
            SaveOutcome::Conflict => {
                self.conflict = true;
            }
            SaveOutcome::Failed(msg) => {
                self.save_failure = Some(msg);
            }
        }
    }

    /// O(1) UI-thread completion path for background autosaves: compares the buffer version
    /// captured when the `Rope` snapshot was taken (`unchanged_since_snapshot`) instead of
    /// copying and SHA-256-hashing the entire document on the main thread.
    pub fn apply_save_outcome_versioned(
        &mut self,
        outcome: SaveOutcome,
        automatic: bool,
        unchanged_since_snapshot: bool,
    ) {
        self.pending_save = false;
        match outcome {
            SaveOutcome::Written(new_fp) => {
                self.base_fingerprint = Some(new_fp);
                self.disk_token = Self::disk_version_token(&self.path);
                self.dirty = !unchanged_since_snapshot;
                self.conflict = false;
                self.did_autosave = automatic && unchanged_since_snapshot;
                self.save_failure = None;
            }
            SaveOutcome::Conflict => {
                self.conflict = true;
            }
            SaveOutcome::Failed(msg) => {
                self.save_failure = Some(msg);
            }
        }
    }

    pub fn disk_version_token(path: &Path) -> Option<(u64, u128)> {
        let meta = fs::metadata(path).ok()?;
        let mtime = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some((meta.len(), mtime))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalDiskAction {
    Unchanged,
    ReloadFromDisk,
    Conflict,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_pauses_autosave_and_preserves_dirty_notice() {
        let mut p = DocumentPersistence::new(
            PathBuf::from(r"C:\proj\a.rs"),
            false,
            LineEnding::Lf,
            b"fn main() {}",
        );
        assert_eq!(p.save_notice(), "");
        assert!(!p.has_warning());

        p.mark_modified("fn main() { println!(\"hi\"); }");
        assert!(p.dirty);
        assert_eq!(p.save_notice(), "待保存");

        let external = FileFingerprint::of_bytes(b"externally edited");
        assert_eq!(
            p.evaluate_external_disk(Some(external)),
            ExternalDiskAction::Conflict
        );
        assert!(p.conflict);
        assert!(p.has_warning());
        assert_eq!(p.save_notice(), "磁盘已更改，自动保存暂停");

        // Manual overwrite succeeds and clears conflict.
        let new_text = "fn main() { println!(\"hi\"); }";
        let fp = FileFingerprint::of_bytes(new_text.as_bytes());
        p.apply_save_outcome(SaveOutcome::Written(fp), false, new_text);
        assert!(!p.dirty);
        assert!(!p.conflict);
        assert!(!p.has_warning());
    }

    #[test]
    fn clean_document_reloads_on_external_change() {
        let mut p =
            DocumentPersistence::new(PathBuf::from(r"C:\proj\a.rs"), false, LineEnding::Lf, b"v1");
        let v2 = FileFingerprint::of_bytes(b"v2");
        assert_eq!(
            p.evaluate_external_disk(Some(v2)),
            ExternalDiskAction::ReloadFromDisk
        );
        assert!(!p.conflict);
    }

    #[test]
    fn edits_made_during_background_save_keep_dirty_true() {
        let mut p =
            DocumentPersistence::new(PathBuf::from(r"C:\proj\a.rs"), false, LineEnding::Lf, b"v1");
        p.mark_modified("v2");
        p.pending_save = true;
        let saved_fp = FileFingerprint::of_bytes(b"v2");
        // User typed "v3" while "v2" was being written.
        p.apply_save_outcome(SaveOutcome::Written(saved_fp.clone()), true, "v3");
        assert!(p.dirty);
        assert!(!p.did_autosave);

        // Versioned fast path marks clean when snapshot version still matches, dirty otherwise.
        p.pending_save = true;
        p.apply_save_outcome_versioned(SaveOutcome::Written(saved_fp.clone()), true, false);
        assert!(p.dirty);
        assert!(!p.did_autosave);

        p.pending_save = true;
        p.apply_save_outcome_versioned(SaveOutcome::Written(saved_fp), true, true);
        assert!(!p.dirty);
        assert!(p.did_autosave);
    }
}
