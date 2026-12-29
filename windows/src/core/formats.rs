//! File format classification and preview loading policy.
//! Mirrors `Sources/AppCore/IO/FileFormats.swift` and `Sources/Rain/Preview/PreviewContent.swift`.

use std::path::Path;

pub struct FileFormats;

impl FileFormats {
    pub const MARKDOWN_EXTENSIONS: &'static [&'static str] = &["md", "markdown", "mdown", "mkd"];
    pub const IMAGE_EXTENSIONS: &'static [&'static str] = &[
        "png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "avif", "bmp", "tiff", "tif", "heic",
        "heif", "ico", "icns",
    ];
    pub const WEB_IMAGE_EXTENSIONS: &'static [&'static str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "tiff", "tif", "heic", "heif",
    ];
    pub const HTML_EXTENSIONS: &'static [&'static str] = &["html", "htm"];
    pub const OFFICE_EXTENSIONS: &'static [&'static str] =
        &["doc", "docx", "ppt", "pptx", "xls", "xlsx"];
    pub const EDITABLE_OFFICE_EXTENSIONS: &'static [&'static str] = &["docx", "pptx"];
    pub const PDF_EXTENSIONS: &'static [&'static str] = &["pdf"];
    pub const VIDEO_EXTENSIONS: &'static [&'static str] = &["mp4", "m4v", "mov", "webm"];

    fn ext(path: &Path) -> Option<String> {
        // Reject trailing-slash directory-like paths.
        let s = path.to_string_lossy();
        if s.ends_with('/') || s.ends_with('\\') {
            return None;
        }
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
    }

    pub fn is_markdown(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::MARKDOWN_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_image(path: &Path, web_only: bool) -> bool {
        let list = if web_only {
            Self::WEB_IMAGE_EXTENSIONS
        } else {
            Self::IMAGE_EXTENSIONS
        };
        Self::ext(path)
            .map(|e| list.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_html(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::HTML_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_office(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::OFFICE_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_editable_office(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::EDITABLE_OFFICE_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_spreadsheet_preview(path: &Path) -> bool {
        Self::ext(path).as_deref() == Some("xlsx")
    }

    pub fn is_pdf(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::PDF_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }

    pub fn is_video(path: &Path) -> bool {
        Self::ext(path)
            .map(|e| Self::VIDEO_EXTENSIONS.contains(&e.as_str()))
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Office,
    Pdf,
    Image,
    Html,
    Markdown,
    Video,
}

impl PreviewKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        if FileFormats::is_office(path) {
            Some(Self::Office)
        } else if FileFormats::is_pdf(path) {
            Some(Self::Pdf)
        } else if FileFormats::is_image(path, false) {
            Some(Self::Image)
        } else if FileFormats::is_html(path) {
            Some(Self::Html)
        } else if FileFormats::is_markdown(path) {
            Some(Self::Markdown)
        } else if FileFormats::is_video(path) {
            Some(Self::Video)
        } else {
            None
        }
    }

    /// True when the backing file is UTF-8 text edited via the source editor.
    pub fn is_text_backed(self) -> bool {
        matches!(self, Self::Markdown | Self::Html)
    }

    /// True when the document opens directly in preview mode without pre-loading full text.
    pub fn uses_file_preview(self) -> bool {
        self != Self::Markdown
    }

    /// True when the user can toggle between edit and preview modes.
    pub fn is_editable(self, path: &Path) -> bool {
        match self {
            Self::Markdown | Self::Html => true,
            Self::Office => FileFormats::is_editable_office(path),
            Self::Pdf | Self::Image | Self::Video => false,
        }
    }

    /// True when previewing this kind requires on-demand WebView2 on Windows 11.
    /// Images are decoded natively by GPUI without starting WebView2.
    pub fn needs_webview(self, path: &Path) -> bool {
        match self {
            Self::Markdown | Self::Html | Self::Pdf | Self::Video => true,
            Self::Office => {
                FileFormats::is_editable_office(path) || FileFormats::is_spreadsheet_preview(path)
            }
            Self::Image => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_and_editing_policies() {
        assert_eq!(
            PreviewKind::from_path(Path::new("C:\\project\\activity.HTML")),
            Some(PreviewKind::Html)
        );
        assert!(PreviewKind::Html.uses_file_preview());
        assert!(PreviewKind::Html.is_text_backed());
        assert!(!PreviewKind::Markdown.uses_file_preview());
        assert!(PreviewKind::Markdown.is_text_backed());
        assert_eq!(PreviewKind::from_path(Path::new("main.rs")), None);

        for name in ["movie.mp4", "movie.MOV", "movie.m4v", "clip.webm"] {
            let k = PreviewKind::from_path(Path::new(name));
            assert_eq!(k, Some(PreviewKind::Video));
            assert!(!k.unwrap().is_text_backed());
            assert!(k.unwrap().uses_file_preview());
        }

        assert!(PreviewKind::Office.is_editable(Path::new("report.docx")));
        assert!(PreviewKind::Office.is_editable(Path::new("deck.PPTX")));
        assert!(!PreviewKind::Office.is_editable(Path::new("legacy.doc")));
        assert!(!PreviewKind::Office.is_editable(Path::new("sheet.xlsx")));
        assert!(PreviewKind::Office.needs_webview(Path::new("sheet.xlsx")));
        assert!(!PreviewKind::Office.needs_webview(Path::new("legacy.xls")));
        assert!(!PreviewKind::Image.needs_webview(Path::new("pic.png")));
    }
}
