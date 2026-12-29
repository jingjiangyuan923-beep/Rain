//! Rain dark theme palette, typography metrics, and file icon styling.
//! Colors mirror `Sources/Rain/UI/Chrome.swift` and `Sources/RainSyntax/HighlightQuery.swift`.

use std::path::Path;

use crate::core::formats::{FileFormats, PreviewKind};

pub mod colors {
    pub const BG: u32 = 0x1d1f23;
    pub const BAR: u32 = 0x1a1c20;
    pub const SIDE: u32 = BAR;
    pub const CONSOLE: u32 = BG;
    pub const BORDER: u32 = 0x303339;
    pub const FG: u32 = 0xdce0e5;
    pub const SECONDARY_TEXT: u32 = 0xbfc5ce;
    pub const MUTED: u32 = 0xa4abb6;
    pub const DIM: u32 = 0x858e9c;
    pub const ACCENT: u32 = 0x91b6f0;
    pub const SELECTED: u32 = 0x2c394c;
    pub const TEXT_SELECTION: u32 = 0x344b67;
    pub const RAISED: u32 = 0x2a2e35;
    pub const WARNING: u32 = 0xefb986;

    // Git badge colors (match Sources/Rain/Project/Git.swift)
    pub const GIT_ADDED: u32 = 0x87ce91;
    pub const GIT_MODIFIED: u32 = 0xe9bd78;
    pub const GIT_RENAMED: u32 = 0x82bdff;
    pub const GIT_CONFLICT: u32 = 0xff8188;

    // Syntax highlight colors (match Sources/RainSyntax/HighlightQuery.swift)
    pub const SYN_PROPERTY: u32 = 0x86c7ff;
    pub const SYN_BUILTIN: u32 = 0x70d0d9;
    pub const SYN_EMBEDDED: u32 = 0xe2e6ed;
    pub const SYN_OPERATOR: u32 = 0x7ddbcf;
    pub const SYN_KEYWORD: u32 = 0xc79af4;
    pub const SYN_TYPE: u32 = 0xf2cc88;
    pub const SYN_NUMBER: u32 = 0xf4b77f;
    pub const SYN_FUNCTION: u32 = 0x79baff;
    pub const SYN_COMMENT: u32 = 0x8e99a8;
    pub const SYN_STRING: u32 = 0xa2d48b;
    pub const SYN_TAG: u32 = 0xf08088;
}

pub mod font_size {
    pub const CODE: f32 = 16.0;
    pub const GUTTER: f32 = 13.5;
    pub const TERMINAL: f32 = 15.0;
    pub const TREE: f32 = 14.0;
    pub const UI: f32 = 14.5;
    pub const TAB: f32 = 13.5;
    pub const HEADER: f32 = 13.0;
    pub const STATUS: f32 = 12.0;
    pub const NOTICE: f32 = 15.0;
}

pub mod fonts {
    #[cfg(windows)]
    pub const UI_FAMILY: &str = "Segoe UI Variable";
    #[cfg(not(windows))]
    pub const UI_FAMILY: &str = ".SystemUIFont";

    #[cfg(windows)]
    pub const MONO_FAMILY: &str = "Cascadia Mono";
    #[cfg(not(windows))]
    pub const MONO_FAMILY: &str = "Menlo";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileIconKind {
    Code,
    Braces,
    Doc,
    Slides,
    Sheet,
    Pdf,
    Markdown,
    Text,
    Image,
    Video,
    Terminal,
    Generic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStyle {
    pub glyph: &'static str,
    pub icon: FileIconKind,
    pub rgb: u32,
}

pub fn file_style(path: &Path) -> FileStyle {
    if FileFormats::is_image(path, false) {
        return FileStyle {
            glyph: "IMG",
            icon: FileIconKind::Image,
            rgb: 0xc19aed,
        };
    }
    if PreviewKind::from_path(path) == Some(PreviewKind::Video) {
        return FileStyle {
            glyph: "VID",
            icon: FileIconKind::Video,
            rgb: 0xb3a1d9,
        };
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "swift" => FileStyle {
            glyph: "SW",
            icon: FileIconKind::Code,
            rgb: 0xff926d,
        },
        "ts" | "tsx" | "py" | "go" | "css" => FileStyle {
            glyph: "<>",
            icon: FileIconKind::Code,
            rgb: 0x76b8ff,
        },
        "js" | "jsx" | "json" | "yaml" | "yml" | "toml" => FileStyle {
            glyph: "{}",
            icon: FileIconKind::Braces,
            rgb: 0xe5bf77,
        },
        "html" | "htm" | "rs" | "java" | "cpp" | "c" => FileStyle {
            glyph: "<>",
            icon: FileIconKind::Code,
            rgb: 0xe9947a,
        },
        "pdf" => FileStyle {
            glyph: "PDF",
            icon: FileIconKind::Pdf,
            rgb: 0xfa837b,
        },
        "ppt" | "pptx" => FileStyle {
            glyph: "PPT",
            icon: FileIconKind::Slides,
            rgb: 0xf89a6e,
        },
        "doc" | "docx" => FileStyle {
            glyph: "DOC",
            icon: FileIconKind::Doc,
            rgb: 0x74abff,
        },
        "xls" | "xlsx" | "csv" => FileStyle {
            glyph: "XLS",
            icon: FileIconKind::Sheet,
            rgb: 0x87ce91,
        },
        "md" | "markdown" | "mdown" | "mkd" => FileStyle {
            glyph: "MD",
            icon: FileIconKind::Markdown,
            rgb: 0x87b6ec,
        },
        "txt" | "log" => FileStyle {
            glyph: "TXT",
            icon: FileIconKind::Text,
            rgb: 0x9aa4b4,
        },
        "svg" => FileStyle {
            glyph: "SVG",
            icon: FileIconKind::Image,
            rgb: 0xc19aed,
        },
        "sh" | "zsh" | "ps1" | "bat" | "cmd" => FileStyle {
            glyph: ">_",
            icon: FileIconKind::Terminal,
            rgb: colors::ACCENT,
        },
        _ => FileStyle {
            glyph: "·",
            icon: FileIconKind::Generic,
            rgb: colors::MUTED,
        },
    }
}

pub fn css_hex(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0x00ff_ffff)
}
