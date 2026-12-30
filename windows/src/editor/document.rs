//! Document model and DocumentStore managing open tabs, deduplication,
//! lazy large-file loading, preview/source switching, and path relocation.
//! Mirrors `Sources/Rain/Application/DocumentStore.swift` and `Sources/Rain/Editor/Document.swift`.

use crate::core::edits::remap;
use crate::core::formats::PreviewKind;
use crate::core::path_util::{normalized_key, platform_path_key, strip_verbatim_prefix};
use crate::core::persistence::DocumentPersistence;
use crate::core::text_file::{DecodedText, LineEnding};
use crate::editor::buffer::TextBuffer;
use crate::editor::large_file::LargeFileView;
use crate::syntax::{Grammar, HighlightSpan};
use std::fs;
use std::path::{Path, PathBuf};

pub enum DocumentBody {
    Text {
        buffer: TextBuffer,
        grammar: Option<Grammar>,
        highlights: Vec<HighlightSpan>,
        /// Buffer version the last parse ran on; resubmitted while it differs.
        highlight_version: u64,
        /// Buffer version the offsets in `highlights` currently refer to.
        highlights_at: u64,
    },
    LargeReadOnly(LargeFileView),
    FilePreview,
}

pub struct OpenDocument {
    pub id: u64,
    pub path: PathBuf,
    pub preview_kind: Option<PreviewKind>,
    pub showing_preview: bool,
    pub interactive_html: bool,
    pub editing_office: bool,
    pub persistence: DocumentPersistence,
    pub body: DocumentBody,
}

impl OpenDocument {
    /// Bring highlight offsets up to the current buffer by remapping them through the edits
    /// made since; typed text keeps the color of the token it extends until the next parse.
    pub fn sync_highlight_offsets(&mut self) {
        if let DocumentBody::Text {
            buffer,
            highlights,
            highlights_at,
            ..
        } = &mut self.body
        {
            if *highlights_at == buffer.version {
                return;
            }
            match buffer.edits_since(*highlights_at) {
                Some(edits) => remap(highlights, &edits, true, |span| &mut span.range),
                None => highlights.clear(),
            }
            *highlights_at = buffer.version;
        }
    }

    pub fn title(&self) -> String {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("未命名")
            .to_string()
    }

    pub fn is_dirty(&self) -> bool {
        self.persistence.dirty
    }

    pub fn is_large_readonly(&self) -> bool {
        matches!(self.body, DocumentBody::LargeReadOnly(_))
    }

    pub fn status_label(&self) -> String {
        let ext = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("TXT")
            .to_ascii_uppercase();
        if self.editing_office {
            return format!("{ext}     正文编辑");
        }
        if let Some(kind) = self.preview_kind {
            if self.showing_preview {
                let mode = if kind == PreviewKind::Markdown {
                    "可编辑预览"
                } else if kind == PreviewKind::Html && self.interactive_html {
                    "交互预览"
                } else {
                    "预览"
                };
                return format!("{ext}     {mode}");
            }
        }
        match &self.body {
            DocumentBody::Text { buffer, .. } => {
                let (line, col) = buffer.cursor_line_col();
                format!(
                    "行 {line}，列 {col}     UTF-8 {}     {ext}",
                    self.persistence.line_ending.label()
                )
            }
            DocumentBody::LargeReadOnly(view) => {
                let mb = view.byte_len() as f64 / (1024.0 * 1024.0);
                format!(
                    "大文件只读（{:.1} MB · {} 行）     UTF-8     {ext}",
                    mb,
                    view.line_count()
                )
            }
            DocumentBody::FilePreview => format!("{ext}     预览"),
        }
    }

    pub fn load_from_disk(id: u64, path: PathBuf) -> Result<Self, String> {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        let preview_kind = PreviewKind::from_path(&canonical);
        if let Some(kind) = preview_kind {
            if kind.uses_file_preview() {
                return Ok(Self {
                    id,
                    path: canonical.clone(),
                    preview_kind: Some(kind),
                    showing_preview: true,
                    interactive_html: false,
                    editing_office: false,
                    persistence: DocumentPersistence::new_preview_only(canonical),
                    body: DocumentBody::FilePreview,
                });
            }
        }

        let meta = fs::metadata(&canonical).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("目标不是普通文件".into());
        }

        // Open UTF-8 text files directly into full editable Rope without artificial size caps;
        // large file sizes are left under the user's control.
        let raw = fs::read(&canonical).map_err(|e| e.to_string())?;
        let decoded =
            crate::core::text_file::DecodedText::decode_bytes(&raw).map_err(|e| e.to_string())?;
        let grammar = Grammar::from_path(&canonical);
        let showing_preview = preview_kind == Some(PreviewKind::Markdown);
        let persistence = DocumentPersistence::new(
            canonical.clone(),
            decoded.has_bom,
            decoded.line_ending,
            &raw,
        );
        Ok(Self {
            id,
            path: canonical,
            preview_kind,
            showing_preview,
            interactive_html: false,
            editing_office: false,
            persistence,
            body: DocumentBody::Text {
                buffer: TextBuffer::new(&decoded.text),
                grammar,
                highlights: Vec::new(),
                highlight_version: u64::MAX,
                highlights_at: 0,
            },
        })
    }

    /// Load UTF-8 source on demand for HTML files (which open in preview mode first)
    /// or promote a >10 MB read-only log into a full Rope editor when the user explicitly agrees.
    pub fn ensure_text_loaded(&mut self) -> Result<(), String> {
        if matches!(self.body, DocumentBody::Text { .. }) {
            return Ok(());
        }
        let raw = fs::read(&self.path).map_err(|e| e.to_string())?;
        let decoded =
            crate::core::text_file::DecodedText::decode_bytes(&raw).map_err(|e| e.to_string())?;
        self.persistence.reset_baseline(&decoded, &raw);
        let grammar = Grammar::from_path(&self.path);
        self.body = DocumentBody::Text {
            buffer: TextBuffer::new(&decoded.text),
            grammar,
            highlights: Vec::new(),
            highlight_version: u64::MAX,
            highlights_at: 0,
        };
        Ok(())
    }

    pub fn text_buffer(&self) -> Option<&TextBuffer> {
        match &self.body {
            DocumentBody::Text { buffer, .. } => Some(buffer),
            _ => None,
        }
    }

    pub fn text_buffer_mut(&mut self) -> Option<&mut TextBuffer> {
        match &mut self.body {
            DocumentBody::Text { buffer, .. } => Some(buffer),
            _ => None,
        }
    }

    pub fn can_relocate_to(&self, next: &Path) -> bool {
        let next_kind = PreviewKind::from_path(next);
        if next_kind != self.preview_kind {
            return false;
        }
        if let Some(kind) = next_kind {
            if kind.is_editable(&self.path) != kind.is_editable(next) {
                return false;
            }
        }
        true
    }

    pub fn relocate(&mut self, next: PathBuf) {
        self.path = next.clone();
        self.persistence.relocate(next.clone());
        if let DocumentBody::Text {
            grammar,
            highlights,
            highlight_version,
            ..
        } = &mut self.body
        {
            *grammar = Grammar::from_path(&next);
            highlights.clear();
            *highlight_version = u64::MAX;
        }
    }

    pub fn reload_from_disk(&mut self) -> Result<(), String> {
        if let DocumentBody::Text {
            buffer,
            highlights,
            highlight_version,
            ..
        } = &mut self.body
        {
            let raw = fs::read(&self.path).map_err(|e| e.to_string())?;
            let decoded = DecodedText::decode_bytes(&raw).map_err(|e| e.to_string())?;
            let cursor = buffer.cursor;
            // Keep versions increasing so in-flight results for the old text are never adopted.
            let next_version = buffer.version + 1;
            *buffer = TextBuffer::new(&decoded.text);
            buffer.version = next_version;
            buffer.set_cursor(cursor, false);
            self.persistence.reset_baseline(&decoded, &raw);
            highlights.clear();
            *highlight_version = u64::MAX;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct DocumentStore {
    next_id: u64,
    pub documents: Vec<OpenDocument>,
    pub active_id: Option<u64>,
}

impl DocumentStore {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            documents: Vec::new(),
            active_id: None,
        }
    }

    pub fn active(&self) -> Option<&OpenDocument> {
        let id = self.active_id?;
        self.documents.iter().find(|d| d.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut OpenDocument> {
        let id = self.active_id?;
        self.documents.iter_mut().find(|d| d.id == id)
    }

    pub fn has_dirty(&self) -> bool {
        self.documents.iter().any(|d| d.is_dirty())
    }

    pub fn get(&self, id: u64) -> Option<&OpenDocument> {
        self.documents.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut OpenDocument> {
        self.documents.iter_mut().find(|d| d.id == id)
    }

    pub fn find_by_path(&self, path: &Path) -> Option<u64> {
        let key = platform_path_key(path);
        self.documents
            .iter()
            .find(|d| platform_path_key(&d.path) == key)
            .map(|d| d.id)
    }

    pub fn open_or_focus(&mut self, path: PathBuf) -> Result<u64, String> {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        if let Some(existing) = self.find_by_path(&canonical) {
            self.active_id = Some(existing);
            return Ok(existing);
        }
        let id = self.next_id;
        self.next_id += 1;
        let doc = OpenDocument::load_from_disk(id, canonical)?;
        self.documents.push(doc);
        self.active_id = Some(id);
        Ok(id)
    }

    /// Insert an asynchronously loaded document (deduping if the user already opened it).
    pub fn insert_loaded(&mut self, mut doc: OpenDocument) -> u64 {
        if let Some(existing) = self.find_by_path(&doc.path) {
            self.active_id = Some(existing);
            return existing;
        }
        let id = self.next_id;
        self.next_id += 1;
        doc.id = id;
        self.documents.push(doc);
        self.active_id = Some(id);
        id
    }

    pub fn open_in_memory(&mut self, path: PathBuf, content: &str, ending: LineEnding) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let grammar = Grammar::from_path(&path);
        let preview_kind = PreviewKind::from_path(&path);
        let persistence = DocumentPersistence::new(path.clone(), false, ending, content.as_bytes());
        self.documents.push(OpenDocument {
            id,
            path,
            preview_kind,
            showing_preview: preview_kind == Some(PreviewKind::Markdown),
            interactive_html: false,
            editing_office: false,
            persistence,
            body: DocumentBody::Text {
                buffer: TextBuffer::new(content),
                grammar,
                highlights: Vec::new(),
                highlight_version: u64::MAX,
                highlights_at: 0,
            },
        });
        self.active_id = Some(id);
        id
    }

    pub fn select(&mut self, id: u64) -> bool {
        if self.documents.iter().any(|d| d.id == id) {
            self.active_id = Some(id);
            true
        } else {
            false
        }
    }

    pub fn close(&mut self, id: u64) -> bool {
        let Some(idx) = self.documents.iter().position(|d| d.id == id) else {
            return false;
        };
        self.documents.remove(idx);
        if self.active_id == Some(id) {
            self.active_id = if self.documents.is_empty() {
                None
            } else {
                Some(self.documents[idx.min(self.documents.len() - 1)].id)
            };
        }
        true
    }

    pub fn close_all(&mut self) {
        self.documents.clear();
        self.active_id = None;
    }

    /// Relocate or close open tabs under `old_prefix` after a rename or delete.
    pub fn relocate_prefix(&mut self, old_prefix: &Path, new_prefix: Option<&Path>) {
        let old_key = normalized_key(old_prefix, cfg!(windows));
        let old_dir_prefix = format!("{old_key}/");
        let prev_active_idx = self
            .active_id
            .and_then(|id| self.documents.iter().position(|d| d.id == id))
            .unwrap_or(0);

        let old_stripped = PathBuf::from(strip_verbatim_prefix(&old_prefix.to_string_lossy()));
        let old_comp_count = old_stripped.components().count();

        let mut i = 0;
        while i < self.documents.len() {
            let doc_key = normalized_key(&self.documents[i].path, cfg!(windows));
            let matched = doc_key == old_key || doc_key.starts_with(&old_dir_prefix);
            if !matched {
                i += 1;
                continue;
            }
            let relocated = new_prefix.map(|dst| {
                if doc_key == old_key {
                    dst.to_path_buf()
                } else {
                    // Preserve original filename case on Windows by stripping path components
                    // from the original un-lowercased path instead of slicing `doc_key`.
                    let doc_stripped = PathBuf::from(strip_verbatim_prefix(
                        &self.documents[i].path.to_string_lossy(),
                    ));
                    let rel: PathBuf = doc_stripped.components().skip(old_comp_count).collect();
                    if rel.as_os_str().is_empty() {
                        dst.join(&doc_key[old_dir_prefix.len()..])
                    } else {
                        dst.join(rel)
                    }
                }
            });
            match relocated {
                Some(next_path) if self.documents[i].can_relocate_to(&next_path) => {
                    self.documents[i].relocate(next_path);
                    i += 1;
                }
                _ => {
                    self.documents.remove(i);
                }
            }
        }

        if let Some(active) = self.active_id {
            if !self.documents.iter().any(|d| d.id == active) {
                self.active_id = if self.documents.is_empty() {
                    None
                } else {
                    Some(self.documents[prev_active_idx.min(self.documents.len() - 1)].id)
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relocate_updates_or_closes_when_preview_kind_changes() {
        let mut store = DocumentStore::new();
        let a = store.open_in_memory(PathBuf::from("/proj/src/a.rs"), "fn a() {}", LineEnding::Lf);
        let b = store.open_in_memory(PathBuf::from("/proj/src/b.md"), "# hi", LineEnding::Lf);
        assert_eq!(store.active_id, Some(b));

        // Renaming folder keeps both docs open with updated paths AND preserves original case.
        let mut store_case = DocumentStore::new();
        store_case.open_in_memory(PathBuf::from("/proj/Src/MyWidget.rs"), "", LineEnding::Lf);
        store_case.relocate_prefix(Path::new("/proj/Src"), Some(Path::new("/proj/Lib")));
        assert_eq!(
            store_case.documents[0].path,
            PathBuf::from("/proj/Lib/MyWidget.rs")
        );

        store.relocate_prefix(Path::new("/proj/src"), Some(Path::new("/proj/lib")));
        assert_eq!(store.documents.len(), 2);
        assert_eq!(store.documents[0].path, PathBuf::from("/proj/lib/a.rs"));
        assert_eq!(store.documents[1].path, PathBuf::from("/proj/lib/b.md"));

        // Renaming .rs -> .md changes PreviewKind, so Rain closes the tab cleanly.
        store.relocate_prefix(
            Path::new("/proj/lib/a.rs"),
            Some(Path::new("/proj/lib/a.md")),
        );
        assert_eq!(store.documents.len(), 1);
        assert_eq!(store.documents[0].id, b);
        assert_ne!(a, b);
    }
}
