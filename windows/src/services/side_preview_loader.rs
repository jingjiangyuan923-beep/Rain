//! Off-UI loading of the terminal side preview: Markdown text or image bytes.
//!
//! Runs on a background executor. Image types are sniffed from magic bytes here so the UI
//! layer only maps [`ImageKind`] to its renderer's format and never touches the file system.

use crate::core::formats::FileFormats;
use crate::core::text_file::read_utf8_file;
use std::path::Path;

/// Largest Markdown file shown in the side preview.
pub const MAX_MARKDOWN_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Tiff,
    Ico,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SidePreviewContent {
    Markdown(String),
    Image { kind: ImageKind, bytes: Vec<u8> },
}

/// Detect a raster image format from its leading bytes.
pub fn sniff_image(bytes: &[u8]) -> Option<ImageKind> {
    let kind = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageKind::Png
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ImageKind::Jpeg
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        ImageKind::Gif
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ImageKind::Webp
    } else if bytes.starts_with(b"BM") {
        ImageKind::Bmp
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        ImageKind::Tiff
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        ImageKind::Ico
    } else {
        return None;
    };
    Some(kind)
}

/// Load `path` for the side preview. Errors are user-facing Chinese messages.
pub fn load_side_preview(path: &Path) -> Result<SidePreviewContent, String> {
    if !path.is_file() {
        return Err("找不到文件".into());
    }
    if FileFormats::is_markdown(path) {
        return read_utf8_file(path, Some(MAX_MARKDOWN_BYTES as _))
            .map(SidePreviewContent::Markdown)
            .map_err(|e| e.to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let kind = sniff_image(&bytes).ok_or("暂不支持此图片格式")?;
    Ok(SidePreviewContent::Image { kind, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A uniquely named file in the system temp directory, removed on drop.
    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, bytes: &[u8]) -> Self {
            let path = std::env::temp_dir()
                .join(format!("rio-side-preview-{}-{name}", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn sniffs_common_raster_formats() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\nrest"), Some(ImageKind::Png));
        assert_eq!(
            sniff_image(&[0xff, 0xd8, 0xff, 0xe0]),
            Some(ImageKind::Jpeg)
        );
        assert_eq!(sniff_image(b"GIF89a...."), Some(ImageKind::Gif));
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
        assert_eq!(sniff_image(b"BM\0\0"), Some(ImageKind::Bmp));
        assert_eq!(sniff_image(b"MM\0*\0"), Some(ImageKind::Tiff));
        assert_eq!(sniff_image(&[0, 0, 1, 0, 1]), Some(ImageKind::Ico));
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(sniff_image(b""), None);
    }

    #[test]
    fn loads_markdown_and_images() {
        let md = TempFile::new("note.md", "# 标题\n".as_bytes());
        assert_eq!(
            load_side_preview(&md.0),
            Ok(SidePreviewContent::Markdown("# 标题\n".into()))
        );
        let png = TempFile::new("pic.png", b"\x89PNG\r\n\x1a\n\0");
        assert!(matches!(
            load_side_preview(&png.0),
            Ok(SidePreviewContent::Image {
                kind: ImageKind::Png,
                ..
            })
        ));
    }

    #[test]
    fn reports_missing_and_unsupported_files() {
        let missing = std::env::temp_dir().join("rio-side-preview-missing-file.png");
        assert_eq!(load_side_preview(&missing), Err("找不到文件".into()));
        let text = TempFile::new("fake.png", b"not an image");
        assert_eq!(load_side_preview(&text.0), Err("暂不支持此图片格式".into()));
    }
}
