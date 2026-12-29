//! HTML chunking, strict static/interactive CSP builders, symlink-contained local asset policy,
//! and dark-themed Markdown document markup.
//! Mirrors `Sources/AppCore/Preview/PreviewHTML.swift`, `LocalAssetSchemeHandler.swift`,
//! `Sources/Rain/Preview/HTMLPageHandler.swift`, and `MarkdownPreview.swift`.

use crate::core::theme::{colors, css_hex};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub const HTML_CHUNK_SIZE: usize = 256 * 1024;

pub const ALLOWED_ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp", "ico", "css", "woff", "woff2",
    "ttf", "otf",
];

pub const STATIC_CSP: &str = "default-src 'none'; style-src 'unsafe-inline' rio-local: http://rio-local.localhost; img-src data: rio-local: http://rio-local.localhost; media-src data:; font-src data: rio-local: http://rio-local.localhost; base-uri 'none'; form-action 'none'";

pub const INTERACTIVE_CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; media-src data: blob:; font-src data:; base-uri 'none'; form-action 'none'";

pub const OFFICE_EDITOR_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'";

pub fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn csp_meta(policy: &str) -> String {
    format!(r#"<meta http-equiv="Content-Security-Policy" content="{policy}">"#)
}

pub fn html_prefix(interactive: bool) -> Vec<u8> {
    let policy = if interactive {
        INTERACTIVE_CSP
    } else {
        STATIC_CSP
    };
    format!(
        r#"<!doctype html><meta charset="utf-8">{}"#,
        csp_meta(policy)
    )
    .into_bytes()
}

pub fn html_document(policy: &str, head: &str, body: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8">{}{}</head><body>{}</body></html>"#,
        csp_meta(policy),
        head,
        body
    )
}

/// Chunked UTF-8-safe reader for large HTML documents (256 KiB per chunk).
pub struct HtmlStream {
    source: Option<String>,
    offset: usize,
    file: Option<File>,
    file_path: PathBuf,
}

impl HtmlStream {
    pub fn new(file_path: PathBuf, source: Option<String>) -> Self {
        Self {
            source,
            offset: 0,
            file: None,
            file_path,
        }
    }

    pub fn next_chunk(&mut self) -> io::Result<Option<Vec<u8>>> {
        if let Some(ref src) = self.source {
            if self.offset >= src.len() {
                return Ok(None);
            }
            let mut end = (self.offset + HTML_CHUNK_SIZE).min(src.len());
            while end > self.offset && !src.is_char_boundary(end) {
                end -= 1;
            }
            let chunk = src.as_bytes()[self.offset..end].to_vec();
            self.offset = end;
            return Ok(Some(chunk));
        }

        let file = match &mut self.file {
            Some(f) => f,
            None => {
                let meta = fs::symlink_metadata(&self.file_path)?;
                if !meta.is_file() || meta.file_type().is_symlink() {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "refusing to preview non-regular or symlink HTML file",
                    ));
                }
                self.file.insert(File::open(&self.file_path)?)
            }
        };
        let mut buf = vec![0u8; HTML_CHUNK_SIZE];
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(None);
        }
        buf.truncate(n);
        Ok(Some(buf))
    }
}

/// Resolve a relative URL path under `root`, rejecting `..` escapes, symlinks escaping root,
/// and non-allowlisted extensions.
pub fn resolve_contained_asset(
    request_path: &str,
    root: &Path,
    allowed_extensions: &[&str],
) -> Option<PathBuf> {
    let resolved_root = fs::canonicalize(root).ok()?;
    let rel = request_path.trim_start_matches('/');
    if rel.is_empty() || rel.contains('\0') {
        return None;
    }
    let candidate = resolved_root.join(rel);
    let resolved_file = fs::canonicalize(candidate).ok()?;
    if !resolved_file.starts_with(&resolved_root) || !resolved_file.is_file() {
        return None;
    }
    let ext = resolved_file
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    if !allowed_extensions.contains(&ext.as_str()) {
        return None;
    }
    Some(resolved_file)
}

pub fn mime_type_for_extension(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// Build the dark-themed editable Markdown HTML host page consumed by `MarkdownEditor/editor.js`.
pub fn markdown_host_html(source: &str, version: u64) -> String {
    let encoded = BASE64.encode(source.as_bytes());
    let bg = css_hex(colors::BG);
    let fg = css_hex(colors::FG);
    let accent = css_hex(colors::ACCENT);
    let border = css_hex(colors::BORDER);
    let bar = css_hex(colors::BAR);
    let raised = css_hex(colors::RAISED);

    let body = format!(
        r#"<style>
:root {{ color-scheme:dark; --accent:{accent}; --rule:{border}; --inset:{bar}; --raised:{raised} }}
body {{ max-width:860px; margin:auto; padding:20px 36px 60px; background:{bg}; color:{fg};
       font:16px/1.75 "Segoe UI Variable",system-ui,sans-serif; overflow-wrap:anywhere }}
h1,h2,h3,h4 {{ line-height:1.35; color:#f0f3f7; margin:1.25em 0 .6em }}
h1:first-child,h2:first-child {{ margin-top:.2em }}
h1,h2 {{ padding-bottom:.36em; border-bottom:1px solid var(--rule) }}
h1 {{ font-size:1.85em }} h2 {{ font-size:1.45em }}
code,pre {{ font:14.5px/1.65 "Cascadia Mono",Consolas,monospace; background:var(--raised); border-radius:5px }}
code {{ padding:2px 5px; color:#9ecbff }} pre {{ padding:14px 18px; overflow:auto; background:var(--inset) }}
pre code {{ padding:0; color:#e6ebf2; background:transparent }}
table {{ display:block; overflow:auto; border-collapse:collapse }}
th,td {{ border:1px solid var(--rule); padding:6px 15px }} th,tr:nth-child(even) {{ background:var(--raised) }}
img {{ max-width:100% }} blockquote {{ border-left:3px solid var(--accent); padding-left:16px; margin-left:0; color:#bac2d0 }}
a {{ color:var(--accent) }} hr {{ border:0; border-top:1px solid var(--rule) }} input {{ accent-color:var(--accent) }}
.ProseMirror {{ outline:none; white-space:pre-wrap; white-space:break-spaces; caret-color:var(--accent); min-height:calc(100vh - 90px); overflow-wrap:anywhere }}
.ProseMirror > :first-child {{ margin-top:0 }}
.ProseMirror li > p {{ margin:.1em 0 }}
.ProseMirror pre {{ white-space:pre }}
.ProseMirror-selectednode {{ outline:2px solid var(--accent) }}
.ProseMirror:has(>p:only-child>br:only-child) p:before {{ content:"点击开始编辑…"; pointer-events:none; position:absolute; color:#8d95a3 }}
</style>
<div hidden id="rain-source" data-version="{version}">{encoded}</div>"#
    );
    html_document(STATIC_CSP, "", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_interactive_html_allows_embedded_scripts() {
        let plain = String::from_utf8(html_prefix(false)).unwrap();
        let interactive = String::from_utf8(html_prefix(true)).unwrap();
        assert!(plain.contains("default-src 'none'"));
        assert!(!plain.contains("script-src 'unsafe-inline'"));
        assert!(plain.contains("rio-local:"));

        assert!(interactive.contains("default-src 'none'"));
        assert!(interactive.contains("script-src 'unsafe-inline'"));
        assert!(interactive.contains("media-src data: blob:"));
        assert!(!interactive.contains("rio-local:"));
        assert!(!interactive.contains("https:"));
    }

    #[test]
    fn html_chunks_preserve_utf8_across_boundaries() {
        let text = format!("{}🌧️中文", "a".repeat(HTML_CHUNK_SIZE - 1));
        let mut stream = HtmlStream::new(PathBuf::from("unused.html"), Some(text.clone()));
        let mut bytes = Vec::new();
        let mut chunks = 0;
        while let Some(chunk) = stream.next_chunk().unwrap() {
            assert!(chunk.len() <= HTML_CHUNK_SIZE);
            assert!(std::str::from_utf8(&chunk).is_ok());
            bytes.extend_from_slice(&chunk);
            chunks += 1;
        }
        assert_eq!(chunks, 2);
        assert_eq!(bytes, text.as_bytes());
    }
}
