//! Embedded crisp 16x16 monochrome vector SVG icons (GPUI GPU alpha-mask rendered)
//! and cached Rio app icon badge for zero external asset dependencies.

#![cfg(feature = "ui")]

use crate::core::theme::FileIconKind;
use gpui::{prelude::*, px, rgb, svg, AssetSource, Image, ImageFormat, SharedString, Svg};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    // Window controls (Win11 Fluent proportions)
    WinMinimize,
    WinMaximize,
    WinRestore,
    WinClose,

    // Layout & chrome controls
    PanelLeft,
    PanelBottom,
    SplitHorizontal,
    SplitVertical,
    Search,
    Plus,
    Refresh,
    Close,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Folder,
    FolderOpen,
    NewWindow,
    Terminal,
    GitBranch,
    ZoomIn,
    ZoomOut,
    FitView,
    ExternalLink,

    // File type icons (matching Rain SF Symbols visual language)
    FileCode,
    FileBraces,
    FileDoc,
    FileSlides,
    FileSheet,
    FilePdf,
    FileMarkdown,
    FileText,
    FileImage,
    FileVideo,
    FileGeneric,
}

impl Icon {
    pub fn from_file_kind(kind: FileIconKind) -> Self {
        match kind {
            FileIconKind::Code => Self::FileCode,
            FileIconKind::Braces => Self::FileBraces,
            FileIconKind::Doc => Self::FileDoc,
            FileIconKind::Slides => Self::FileSlides,
            FileIconKind::Sheet => Self::FileSheet,
            FileIconKind::Pdf => Self::FilePdf,
            FileIconKind::Markdown => Self::FileMarkdown,
            FileIconKind::Text => Self::FileText,
            FileIconKind::Image => Self::FileImage,
            FileIconKind::Video => Self::FileVideo,
            FileIconKind::Terminal => Self::Terminal,
            FileIconKind::Generic => Self::FileGeneric,
        }
    }

    pub fn asset_path(self) -> &'static str {
        match self {
            Self::WinMinimize => "icons/win-minimize.svg",
            Self::WinMaximize => "icons/win-maximize.svg",
            Self::WinRestore => "icons/win-restore.svg",
            Self::WinClose => "icons/win-close.svg",
            Self::PanelLeft => "icons/panel-left.svg",
            Self::PanelBottom => "icons/panel-bottom.svg",
            Self::SplitHorizontal => "icons/split-horizontal.svg",
            Self::SplitVertical => "icons/split-vertical.svg",
            Self::Search => "icons/search.svg",
            Self::Plus => "icons/plus.svg",
            Self::Refresh => "icons/refresh.svg",
            Self::Close => "icons/close.svg",
            Self::ChevronRight => "icons/chevron-right.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::ChevronUp => "icons/chevron-up.svg",
            Self::Folder => "icons/folder.svg",
            Self::FolderOpen => "icons/folder-open.svg",
            Self::NewWindow => "icons/new-window.svg",
            Self::Terminal => "icons/terminal.svg",
            Self::GitBranch => "icons/git-branch.svg",
            Self::ZoomIn => "icons/zoom-in.svg",
            Self::ZoomOut => "icons/zoom-out.svg",
            Self::FitView => "icons/fit-view.svg",
            Self::ExternalLink => "icons/external-link.svg",
            Self::FileCode => "icons/file-code.svg",
            Self::FileBraces => "icons/file-braces.svg",
            Self::FileDoc => "icons/file-doc.svg",
            Self::FileSlides => "icons/file-slides.svg",
            Self::FileSheet => "icons/file-sheet.svg",
            Self::FilePdf => "icons/file-pdf.svg",
            Self::FileMarkdown => "icons/file-markdown.svg",
            Self::FileText => "icons/file-text.svg",
            Self::FileImage => "icons/file-image.svg",
            Self::FileVideo => "icons/file-video.svg",
            Self::FileGeneric => "icons/file-generic.svg",
        }
    }

    pub fn from_asset_path(path: &str) -> Option<Self> {
        Some(match path {
            "icons/win-minimize.svg" => Self::WinMinimize,
            "icons/win-maximize.svg" => Self::WinMaximize,
            "icons/win-restore.svg" => Self::WinRestore,
            "icons/win-close.svg" => Self::WinClose,
            "icons/panel-left.svg" => Self::PanelLeft,
            "icons/panel-bottom.svg" => Self::PanelBottom,
            "icons/split-horizontal.svg" => Self::SplitHorizontal,
            "icons/split-vertical.svg" => Self::SplitVertical,
            "icons/search.svg" => Self::Search,
            "icons/plus.svg" => Self::Plus,
            "icons/refresh.svg" => Self::Refresh,
            "icons/close.svg" => Self::Close,
            "icons/chevron-right.svg" => Self::ChevronRight,
            "icons/chevron-down.svg" => Self::ChevronDown,
            "icons/chevron-up.svg" => Self::ChevronUp,
            "icons/folder.svg" => Self::Folder,
            "icons/folder-open.svg" => Self::FolderOpen,
            "icons/new-window.svg" => Self::NewWindow,
            "icons/terminal.svg" => Self::Terminal,
            "icons/git-branch.svg" => Self::GitBranch,
            "icons/zoom-in.svg" => Self::ZoomIn,
            "icons/zoom-out.svg" => Self::ZoomOut,
            "icons/fit-view.svg" => Self::FitView,
            "icons/external-link.svg" => Self::ExternalLink,
            "icons/file-code.svg" => Self::FileCode,
            "icons/file-braces.svg" => Self::FileBraces,
            "icons/file-doc.svg" => Self::FileDoc,
            "icons/file-slides.svg" => Self::FileSlides,
            "icons/file-sheet.svg" => Self::FileSheet,
            "icons/file-pdf.svg" => Self::FilePdf,
            "icons/file-markdown.svg" => Self::FileMarkdown,
            "icons/file-text.svg" => Self::FileText,
            "icons/file-image.svg" => Self::FileImage,
            "icons/file-video.svg" => Self::FileVideo,
            "icons/file-generic.svg" => Self::FileGeneric,
            _ => return None,
        })
    }

    pub fn svg_bytes(self) -> &'static [u8] {
        match self {
            // Native Windows 11 1px crisp caption glyphs
            Self::WinMinimize => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><line x1="3" y1="8" x2="13" y2="8" stroke="black" stroke-width="1.15" stroke-linecap="round"/></svg>"#,
            Self::WinMaximize => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="3.5" y="3.5" width="9" height="9" rx="1" fill="none" stroke="black" stroke-width="1.15"/></svg>"#,
            Self::WinRestore => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="3" y="5" width="7.8" height="7.8" rx="1" fill="none" stroke="black" stroke-width="1.15"/><path d="M5.2 5V4a1 1 0 0 1 1-1h5.8a1 1 0 0 1 1 1v5.8a1 1 0 0 1-1 1H11" fill="none" stroke="black" stroke-width="1.15" stroke-linecap="round"/></svg>"#,
            Self::WinClose => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.8 3.8L12.2 12.2M12.2 3.8L3.8 12.2" stroke="black" stroke-width="1.2" stroke-linecap="round"/></svg>"#,

            // Layout & Toolbar controls
            Self::PanelLeft => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.5" width="12" height="11" rx="2" fill="none" stroke="black" stroke-width="1.35"/><line x1="6" y1="2.8" x2="6" y2="13.2" stroke="black" stroke-width="1.35"/><rect x="3.2" y="4.2" width="1.7" height="7.6" rx="0.6" fill="black"/></svg>"#,
            Self::PanelBottom => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.5" width="12" height="11" rx="2" fill="none" stroke="black" stroke-width="1.35"/><line x1="2.3" y1="9.6" x2="13.7" y2="9.6" stroke="black" stroke-width="1.35"/><rect x="3.5" y="10.8" width="9" height="1.5" rx="0.5" fill="black"/></svg>"#,
            Self::SplitHorizontal => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.5" width="12" height="11" rx="2" fill="none" stroke="black" stroke-width="1.35"/><line x1="8" y1="2.8" x2="8" y2="13.2" stroke="black" stroke-width="1.35"/></svg>"#,
            Self::SplitVertical => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.5" width="12" height="11" rx="2" fill="none" stroke="black" stroke-width="1.35"/><line x1="2" y1="8" x2="14" y2="8" stroke="black" stroke-width="1.35"/></svg>"#,
            Self::Search => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.3" fill="none" stroke="black" stroke-width="1.4"/><line x1="10.2" y1="10.2" x2="13.6" y2="13.6" stroke="black" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
            Self::Plus => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 3.2v9.6M3.2 8h9.6" stroke="black" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
            Self::Refresh => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M13 8a5 5 0 1 1-1.35-3.42" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round"/><path d="M12.8 2.6v2.7h-2.7" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::Close => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4.5 4.5L11.5 11.5M11.5 4.5L4.5 11.5" stroke="black" stroke-width="1.45" stroke-linecap="round"/></svg>"#,
            Self::ChevronRight => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6 3.8L10.3 8L6 12.2" fill="none" stroke="black" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::ChevronDown => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.8 6L8 10.3L12.2 6" fill="none" stroke="black" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::ChevronUp => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.8 10L8 5.7L12.2 10" fill="none" stroke="black" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::Folder => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.7a1.2 1.2 0 0 1 .95.48l.7.92c.2.25.5.4.82.4h3.83A1.5 1.5 0 0 1 14 6.3v5.2a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5v-7z" fill="none" stroke="black" stroke-width="1.35" stroke-linejoin="round"/></svg>"#,
            Self::FolderOpen => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6a1.2 1.2 0 0 1 .95.48l.65.85c.2.25.5.4.82.4h3.98A1.3 1.3 0 0 1 13.8 6v1.2H3.6a1.2 1.2 0 0 0-1.15.86L2 11.2V4.5z" fill="none" stroke="black" stroke-width="1.3" stroke-linejoin="round"/><path d="M2.1 11.8l1-4.1a1 1 0 0 1 .97-.76h9.65a.9.9 0 0 1 .88 1.1l-.96 4a1.3 1.3 0 0 1-1.26.96H3.2a1.1 1.1 0 0 1-1.1-1.2z" fill="none" stroke="black" stroke-width="1.3" stroke-linejoin="round"/></svg>"#,
            Self::NewWindow => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8.5 13H3.5A1.5 1.5 0 0 1 2 11.5v-7A1.5 1.5 0 0 1 3.5 3h9A1.5 1.5 0 0 1 14 4.5v3.3" fill="none" stroke="black" stroke-width="1.35" stroke-linecap="round"/><line x1="2.3" y1="6" x2="13.7" y2="6" stroke="black" stroke-width="1.25"/><path d="M12.2 9.5v4.4M10 11.7h4.4" stroke="black" stroke-width="1.4" stroke-linecap="round"/></svg>"#,
            Self::Terminal => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1.8" y="2.6" width="12.4" height="10.8" rx="2" fill="none" stroke="black" stroke-width="1.35"/><path d="M4.6 6.2L7 8.2L4.6 10.2" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><line x1="8.2" y1="10.3" x2="11.2" y2="10.3" stroke="black" stroke-width="1.4" stroke-linecap="round"/></svg>"#,
            Self::GitBranch => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="4.5" cy="3.8" r="1.6" fill="none" stroke="black" stroke-width="1.35"/><circle cx="4.5" cy="12.2" r="1.6" fill="none" stroke="black" stroke-width="1.35"/><circle cx="11.5" cy="5.5" r="1.6" fill="none" stroke="black" stroke-width="1.35"/><line x1="4.5" y1="5.4" x2="4.5" y2="10.6" stroke="black" stroke-width="1.35"/><path d="M11.5 7.1c0 2.6-2.2 3.3-7 3.5" fill="none" stroke="black" stroke-width="1.35" stroke-linecap="round"/></svg>"#,
            Self::ZoomIn => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.3" fill="none" stroke="black" stroke-width="1.35"/><line x1="10.2" y1="10.2" x2="13.5" y2="13.5" stroke="black" stroke-width="1.45" stroke-linecap="round"/><path d="M7 5v4M5 7h4" stroke="black" stroke-width="1.3" stroke-linecap="round"/></svg>"#,
            Self::ZoomOut => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4.3" fill="none" stroke="black" stroke-width="1.35"/><line x1="10.2" y1="10.2" x2="13.5" y2="13.5" stroke="black" stroke-width="1.45" stroke-linecap="round"/><line x1="5" y1="7" x2="9" y2="7" stroke="black" stroke-width="1.3" stroke-linecap="round"/></svg>"#,
            Self::FitView => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2.5 5.5V3.5a1 1 0 0 1 1-1h2M10.5 2.5h2a1 1 0 0 1 1 1v2M13.5 10.5v2a1 1 0 0 1-1 1h-2M5.5 13.5h-2a1 1 0 0 1-1-1v-2" fill="none" stroke="black" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::ExternalLink => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M9.5 2.5h4v4M13.3 2.7L7.8 8.2" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M12.5 9.2v3a1.3 1.3 0 0 1-1.3 1.3H3.8a1.3 1.3 0 0 1-1.3-1.3V4.8a1.3 1.3 0 0 1 1.3-1.3h3" fill="none" stroke="black" stroke-width="1.35" stroke-linecap="round"/></svg>"#,

            // File type vector icons (crisp, cohesive Rain SF-Symbols look)
            Self::FileCode => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M5.2 4.6L2 8l3.2 3.4M10.8 4.6L14 8l-3.2 3.4M9.1 3.3L6.9 12.7" fill="none" stroke="black" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::FileBraces => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6 3.2c-1.2 0-1.6.6-1.6 1.6v1.6c0 .9-.5 1.4-1.3 1.6.8.2 1.3.7 1.3 1.6v1.6c0 1 .4 1.6 1.6 1.6M10 3.2c1.2 0 1.6.6 1.6 1.6v1.6c0 .9.5 1.4 1.3 1.6-.8.2-1.3.7-1.3 1.6v1.6c0 1-.4 1.6-1.6 1.6" fill="none" stroke="black" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::FileDoc => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.5 2.2h5.8L12.8 5.7v8.1a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1z" fill="none" stroke="black" stroke-width="1.35" stroke-linejoin="round"/><path d="M9.1 2.4v3.4h3.5" fill="none" stroke="black" stroke-width="1.25" stroke-linejoin="round"/><path d="M5.2 8.2h5.2M5.2 10.6h5.2M5.2 12.6h3.2" stroke="black" stroke-width="1.3" stroke-linecap="round"/></svg>"#,
            Self::FileSlides => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.6" width="12" height="8.4" rx="1.4" fill="none" stroke="black" stroke-width="1.35"/><path d="M8 11v2.8M5.2 13.8h5.6" stroke="black" stroke-width="1.35" stroke-linecap="round"/><path d="M5 6.8h2.6v2.1H5z" fill="black"/><line x1="9.2" y1="6.6" x2="11.5" y2="6.6" stroke="black" stroke-width="1.25" stroke-linecap="round"/><line x1="9.2" y1="8.7" x2="11.5" y2="8.7" stroke="black" stroke-width="1.25" stroke-linecap="round"/></svg>"#,
            Self::FileSheet => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2.2" y="2.5" width="11.6" height="11" rx="1.5" fill="none" stroke="black" stroke-width="1.35"/><line x1="2.4" y1="6.2" x2="13.6" y2="6.2" stroke="black" stroke-width="1.25"/><line x1="2.4" y1="9.8" x2="13.6" y2="9.8" stroke="black" stroke-width="1.25"/><line x1="6.5" y1="2.7" x2="6.5" y2="13.3" stroke="black" stroke-width="1.25"/></svg>"#,
            Self::FilePdf => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.5 2.2h5.8L12.8 5.7v8.1a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1z" fill="none" stroke="black" stroke-width="1.35" stroke-linejoin="round"/><path d="M9.1 2.4v3.4h3.5" fill="none" stroke="black" stroke-width="1.25" stroke-linejoin="round"/><rect x="4.8" y="8.2" width="6.2" height="3.6" rx="0.8" fill="black"/></svg>"#,
            Self::FileMarkdown => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1.8" y="3.2" width="12.4" height="9.6" rx="1.8" fill="none" stroke="black" stroke-width="1.35"/><path d="M4.2 10.3V5.9l1.9 2.3L8 5.9v4.4M10.8 5.9v4.2M9.5 8.8l1.3 1.4 1.3-1.4" fill="none" stroke="black" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::FileText => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.5 2.2h5.8L12.8 5.7v8.1a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1z" fill="none" stroke="black" stroke-width="1.35" stroke-linejoin="round"/><path d="M5.2 7.5h5.2M5.2 10h5.2M5.2 12.3h3" stroke="black" stroke-width="1.25" stroke-linecap="round"/></svg>"#,
            Self::FileImage => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2" y="2.6" width="12" height="10.8" rx="1.8" fill="none" stroke="black" stroke-width="1.35"/><circle cx="5.5" cy="5.8" r="1.1" fill="black"/><path d="M2.6 11.4l3-3.1 2.2 2.2 2.3-2.5 3.3 3.4" fill="none" stroke="black" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
            Self::FileVideo => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="1.8" y="3" width="12.4" height="10" rx="1.8" fill="none" stroke="black" stroke-width="1.35"/><path d="M6.6 5.9l3.8 2.1-3.8 2.1V5.9z" fill="black"/></svg>"#,
            Self::FileGeneric => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.5 2.2h5.8L12.8 5.7v8.1a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V3.2a1 1 0 0 1 1-1z" fill="none" stroke="black" stroke-width="1.35" stroke-linejoin="round"/><path d="M9.1 2.4v3.4h3.5" fill="none" stroke="black" stroke-width="1.25" stroke-linejoin="round"/></svg>"#,
        }
    }
}

/// Zero-allocation static SVG AssetSource so GPUI caches rendered icon masks by static path
/// instead of re-hashing and allocating `Arc<[u8]>` + `String` on every frame.
pub struct RioAssetSource;

impl AssetSource for RioAssetSource {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(Icon::from_asset_path(path).map(|k| Cow::Borrowed(k.svg_bytes())))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Render a razor-sharp GPU-cached vector SVG icon tinted to `color_rgb`.
pub fn icon(kind: Icon, size_px: f32, color_rgb: u32) -> Svg {
    svg()
        .path(SharedString::new_static(kind.asset_path()))
        .size(px(size_px))
        .flex_shrink_0()
        .text_color(rgb(color_rgb))
}

/// Embedded sumi-e Rio squircle badge image (decoded once and reused across titlebar & welcome).
pub fn rio_badge_image() -> Arc<Image> {
    static BADGE: OnceLock<Arc<Image>> = OnceLock::new();
    BADGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../packaging/RioIcon-badge.png").to_vec(),
            ))
        })
        .clone()
}
