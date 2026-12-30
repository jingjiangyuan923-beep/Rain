//! Rain dark theme palette, typography metrics, and file icon styling.
//! Colors mirror `Sources/Rain/UI/Chrome.swift` and `Sources/RainSyntax/HighlightQuery.swift`.

use std::path::Path;

use crate::core::formats::{FileFormats, PreviewKind};

pub mod colors {
    pub const BG: u32 = 0x1d1f23;
    pub const BAR: u32 = 0x1a1c20;
    pub const SIDE: u32 = BAR;
    /// Terminal background, slightly lifted from the editor (matches `NSColor.terminalBackground`).
    pub const CONSOLE: u32 = 0x22262e;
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
    /// White at 6% opacity as `0xRRGGBBAA` for `gpui::rgba` (matches `NSColor.hover`).
    pub const HOVER: u32 = 0xffff_ff0f;

    // Terminal colors (match Sources/AppCore/UI/Colors.swift)
    pub const TERMINAL_FG: u32 = 0xe1e6ee;
    pub const TERMINAL_CURSOR: u32 = 0x71dec6;
    pub const TERMINAL_SELECTION: u32 = TEXT_SELECTION;

    /// ANSI 0-15 shared by both terminals (mirrors `TerminalPalette.ansi` in AppCore).
    /// Bright black is tuned to at least 4.5:1 against `CONSOLE`.
    pub const ANSI16: [u32; 16] = [
        0x242830, 0xf08088, 0x87ce91, 0xe9bd78, 0x79baff, 0xc79af4, 0x70d0d9, 0xdce0e5, 0x838d9d,
        0xff949b, 0x9ee0a7, 0xf4cf8e, 0x97cbff, 0xd9b3ff, 0x8be4ec, 0xf4f6f9,
    ];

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

/// Derived row metrics. Each height is a whole logical pixel that also lands on whole device
/// pixels at the common Windows scale factors (100%-250% in 25% steps), so rows never blur.
pub mod metrics {
    /// Terminal row height: `font_size::TERMINAL` (15) x 1.3 = 19.5, rounded up to 20.
    pub const TERMINAL_LINE_HEIGHT: f32 = 20.0;
}

/// Half period of a blinking cursor, as on Windows (`GetCaretBlinkTime` default).
pub const CURSOR_BLINK_HALF_PERIOD_MS: u128 = 530;

/// Whether a blinking cursor is in its visible half `elapsed` after the blink restarted.
pub fn cursor_blink_on(elapsed: std::time::Duration) -> bool {
    (elapsed.as_millis() / CURSOR_BLINK_HALF_PERIOD_MS).is_multiple_of(2)
}

/// Corner radii. UI code uses these instead of literal `px(..)` values.
pub mod radius {
    pub const XS: f32 = 2.0;
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 5.0;
    pub const LG: f32 = 6.0;
    pub const XL: f32 = 10.0;
}

/// Padding, margin and gap steps. UI code uses these instead of literal `px(..)` values.
pub mod space {
    pub const HAIR: f32 = 1.0;
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 10.0;
    pub const XL: f32 = 12.0;
    pub const XXL: f32 = 14.0;
    pub const XXXL: f32 = 16.0;
    pub const HUGE: f32 = 20.0;
}

/// Time until a blinking cursor next changes phase.
pub fn time_to_next_blink_flip(elapsed: std::time::Duration) -> std::time::Duration {
    let into = (elapsed.as_millis() % CURSOR_BLINK_HALF_PERIOD_MS) as u64;
    std::time::Duration::from_millis(CURSOR_BLINK_HALF_PERIOD_MS as u64 - into)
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

#[cfg(test)]
mod metrics_tests {
    use super::{cursor_blink_on, font_size, metrics, radius, space, time_to_next_blink_flip};

    #[test]
    fn next_blink_flip_lands_on_the_half_period_boundary() {
        assert_eq!(
            time_to_next_blink_flip(Duration::ZERO),
            Duration::from_millis(530)
        );
        assert_eq!(
            time_to_next_blink_flip(Duration::from_millis(500)),
            Duration::from_millis(30)
        );
        assert_eq!(
            time_to_next_blink_flip(Duration::from_millis(530)),
            Duration::from_millis(530)
        );
    }

    #[test]
    fn radius_and_space_scales_increase_strictly() {
        let radii = [radius::XS, radius::SM, radius::MD, radius::LG, radius::XL];
        let steps = [
            space::HAIR,
            space::XXS,
            space::XS,
            space::SM,
            space::MD,
            space::LG,
            space::XL,
            space::XXL,
            space::XXXL,
            space::HUGE,
        ];
        assert!(radii.windows(2).all(|w| w[0] < w[1]));
        assert!(steps.windows(2).all(|w| w[0] < w[1]));
    }
    use std::time::Duration;

    #[test]
    fn cursor_blink_starts_visible_and_alternates() {
        assert!(cursor_blink_on(Duration::ZERO));
        assert!(cursor_blink_on(Duration::from_millis(529)));
        assert!(!cursor_blink_on(Duration::from_millis(530)));
        assert!(cursor_blink_on(Duration::from_millis(1060)));
    }

    #[test]
    fn terminal_line_height_is_whole_device_pixels_at_common_scales() {
        let h = metrics::TERMINAL_LINE_HEIGHT;
        assert!(h >= font_size::TERMINAL * 1.3);
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5] {
            let device = h * scale;
            assert_eq!(device, device.round(), "{h}px at {scale}x");
        }
    }
}
