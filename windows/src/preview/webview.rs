//! On-demand WebView2 (Windows 11) / WKWebView (macOS dev) child window host via `wry`.
//!
//! Strictly adheres to Rio's core invariant:
//! - Pure code workspaces NEVER initialize WebView2 (zero browser processes/memory).
//! - Created lazily only when viewing Markdown / Office (DOCX/PPTX) / HTML / PDF / Video.
//! - Destroyed immediately when closing the last preview tab or switching back to source mode.
//! - Injects `WEBKIT_TO_WEBVIEW2_SHIM` so macOS's `MarkdownEditor/editor.js` and
//!   `OfficeEditor/main.js` run unmodified without touching macOS code.

#![cfg(feature = "ui")]

use crate::core::formats::{FileFormats, PreviewKind};
use crate::core::prefs::Preferences;
use crate::preview::bridge::{
    load_bundled_script, parse_bridge_message, BridgeEvent, WEBKIT_TO_WEBVIEW2_SHIM,
};
use crate::preview::office::{prepare_xlsx_preview_html, OfficeSession};
use crate::preview::policy::{
    html_prefix, markdown_host_html, mime_type_for_extension, resolve_contained_asset,
    ALLOWED_ASSET_EXTENSIONS,
};
use crossbeam_channel::{unbounded, Receiver, Sender};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::http::{Response, StatusCode};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const MAX_VIDEO_RANGE_CHUNK: u64 = 2 * 1024 * 1024; // 2 MiB streaming window per Range request

fn build_response(
    status: StatusCode,
    content_type: Option<&str>,
    body: Cow<'static, [u8]>,
) -> Response<Cow<'static, [u8]>> {
    let mut b = Response::builder().status(status);
    if let Some(ct) = content_type {
        b = b.header("Content-Type", ct);
    }
    b.body(body)
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewTarget {
    pub doc_id: u64,
    pub terminal_preview: bool,
    pub path: PathBuf,
    pub kind: PreviewKind,
    pub interactive_html: bool,
    pub revision: u64,
}

pub struct PreviewWebHost {
    webview: WebView,
    _web_context: WebContext,
    pub target: PreviewTarget,
    pub zoom: f64,
    pub events_rx: Receiver<BridgeEvent>,
    _events_tx: Sender<BridgeEvent>,
    pub office_session: Option<OfficeSession>,
}

struct RawHandleWrapper(RawWindowHandle);

impl HasWindowHandle for RawHandleWrapper {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // Safety: the parent GPUI window outlives the child WebView owned by workspace state.
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
    }
}

impl PreviewWebHost {
    /// Lazily create a child WebView2 (Win11) / WKWebView (macOS) positioned over `bounds`.
    pub fn create(
        parent_handle: RawWindowHandle,
        bounds: (f64, f64, f64, f64),
        target: PreviewTarget,
        source_text: Option<&str>,
    ) -> Result<Self, String> {
        let (tx, rx) = unbounded::<BridgeEvent>();
        let tx_ipc = tx.clone();

        let rect = Rect {
            position: LogicalPosition::new(bounds.0, bounds.1).into(),
            size: LogicalSize::new(bounds.2.max(1.0), bounds.3.max(1.0)).into(),
        };

        let data_dir = Preferences::webview_data_dir();
        if let Some(ref dir) = data_dir {
            let _ = fs::create_dir_all(dir);
        }
        let mut web_context = WebContext::new(data_dir);

        let mut office_session = None;
        let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
            .with_bounds(rect)
            .with_background_color((0x1d, 0x1f, 0x23, 0xff));

        let local_doc_url = if cfg!(windows) {
            "http://rio-local.localhost/__rio_doc__.html"
        } else {
            "rio-local://localhost/__rio_doc__.html"
        };

        match target.kind {
            PreviewKind::Markdown => {
                let script = load_bundled_script("Markdown", "editor.js").ok_or_else(|| {
                    "缺少 Markdown 编辑脚本 (assets/Markdown/editor.js)".to_string()
                })?;
                // Render with the bundled parser, then detach the editable DOM and its handlers.
                let script = if target.terminal_preview {
                    builder = builder.with_focused(false).with_visible(false);
                    format!("{READONLY_SETUP}\n{script}\n{READONLY_FINISH}")
                } else {
                    script
                };
                let root_dir = target
                    .path
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("."));
                let html_bytes = Arc::new(
                    markdown_host_html(source_text.unwrap_or(""), target.revision).into_bytes(),
                );
                builder = builder
                    .with_initialization_script(WEBKIT_TO_WEBVIEW2_SHIM)
                    .with_initialization_script(wrap_on_dom_ready(&script))
                    .with_ipc_handler(move |req| {
                        if let Some(ev) = parse_bridge_message(req.body()) {
                            let _ = tx_ipc.send(ev);
                        }
                    })
                    .with_custom_protocol("rio-local".into(), move |_id, request| {
                        let req_path = request.uri().path();
                        if req_path == "/__rio_doc__.html" {
                            return build_response(
                                StatusCode::OK,
                                Some("text/html; charset=utf-8"),
                                Cow::Owned(html_bytes.as_ref().clone()),
                            );
                        }
                        serve_local_asset(req_path, &root_dir)
                    })
                    .with_url(local_doc_url);
            }
            PreviewKind::Office => {
                // Serve Office HTML via rio-local custom protocol so documents >2 MB bypass
                // WebView2's `NavigateToString` (`with_html`) 2 MB IPC payload limit.
                if FileFormats::is_spreadsheet_preview(&target.path) {
                    let html_bytes =
                        Arc::new(prepare_xlsx_preview_html(&target.path)?.into_bytes());
                    builder = builder
                        .with_custom_protocol("rio-local".into(), move |_id, request| {
                            if request.uri().path() == "/__rio_doc__.html" {
                                return build_response(
                                    StatusCode::OK,
                                    Some("text/html; charset=utf-8"),
                                    Cow::Owned(html_bytes.as_ref().clone()),
                                );
                            }
                            build_response(
                                StatusCode::FORBIDDEN,
                                None,
                                Cow::Borrowed(&b"Forbidden"[..]),
                            )
                        })
                        .with_url(local_doc_url);
                } else {
                    let script = load_bundled_script("Office", "main.js").ok_or_else(|| {
                        "缺少 Office 编辑脚本 (assets/Office/main.js)".to_string()
                    })?;
                    let mut session = OfficeSession::new(target.path.clone());
                    let html_bytes = Arc::new(session.prepare_host_html()?.into_bytes());
                    office_session = Some(session);
                    builder = builder
                        .with_initialization_script(WEBKIT_TO_WEBVIEW2_SHIM)
                        .with_initialization_script(wrap_on_dom_ready(&script))
                        .with_ipc_handler(move |req| {
                            if let Some(ev) = parse_bridge_message(req.body()) {
                                let _ = tx_ipc.send(ev);
                            }
                        })
                        .with_custom_protocol("rio-local".into(), move |_id, request| {
                            if request.uri().path() == "/__rio_doc__.html" {
                                return build_response(
                                    StatusCode::OK,
                                    Some("text/html; charset=utf-8"),
                                    Cow::Owned(html_bytes.as_ref().clone()),
                                );
                            }
                            build_response(
                                StatusCode::FORBIDDEN,
                                None,
                                Cow::Borrowed(&b"Forbidden"[..]),
                            )
                        })
                        .with_url(local_doc_url);
                }
            }
            PreviewKind::Html => {
                let prefix = html_prefix(target.interactive_html);
                let body = match source_text {
                    Some(s) => s.as_bytes().to_vec(),
                    None => fs::read(&target.path).map_err(|e| e.to_string())?,
                };
                let mut full_bytes = Vec::with_capacity(prefix.len() + body.len());
                full_bytes.extend_from_slice(&prefix);
                full_bytes.extend_from_slice(&body);
                let full_bytes = Arc::new(full_bytes);
                if !target.interactive_html {
                    let root_dir = target
                        .path
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."));
                    // Serve static HTML via rio-local origin so relative CSS/images/fonts work AND >2 MB HTML bypasses NavigateToString limit.
                    builder = builder
                        .with_custom_protocol("rio-local".into(), move |_id, request| {
                            let req_path = request.uri().path();
                            if req_path == "/__rio_doc__.html" {
                                return build_response(
                                    StatusCode::OK,
                                    Some("text/html; charset=utf-8"),
                                    Cow::Owned(full_bytes.as_ref().clone()),
                                );
                            }
                            serve_local_asset(req_path, &root_dir)
                        })
                        .with_url(local_doc_url);
                } else {
                    // Interactive HTML intentionally registers NO host IPC bridge and NO local asset reader.
                    builder = builder
                        .with_custom_protocol("rio-local".into(), move |_id, request| {
                            if request.uri().path() == "/__rio_doc__.html" {
                                return build_response(
                                    StatusCode::OK,
                                    Some("text/html; charset=utf-8"),
                                    Cow::Owned(full_bytes.as_ref().clone()),
                                );
                            }
                            build_response(
                                StatusCode::FORBIDDEN,
                                None,
                                Cow::Borrowed(&b"Forbidden"[..]),
                            )
                        })
                        .with_url(local_doc_url);
                }
            }
            PreviewKind::Pdf => {
                let file_url = path_to_file_url(&target.path);
                builder = builder.with_url(&file_url);
            }
            PreviewKind::Video => {
                let video_path = target.path.clone();
                let ext = video_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("mp4")
                    .to_string();
                let mime = mime_type_for_extension(&ext);
                let player_html: &'static [u8] = br#"<!doctype html><html><head><meta charset="utf-8"><style>
                    html,body{margin:0;width:100%;height:100%;background:#1d1f23;display:flex;align-items:center;justify-content:center;overflow:hidden}
                    video{max-width:100%;max-height:100%;outline:none}
                    </style></head><body><video controls preload="metadata" src="/__rio_video__"></video></body></html>"#;
                builder = builder
                    .with_custom_protocol("rio-local".into(), move |_id, request| {
                        match request.uri().path() {
                            "/__rio_doc__.html" => build_response(
                                StatusCode::OK,
                                Some("text/html; charset=utf-8"),
                                Cow::Borrowed(player_html),
                            ),
                            "/__rio_video__" => {
                                let range_hdr =
                                    request.headers().get("range").and_then(|v| v.to_str().ok());
                                serve_video_range(&video_path, mime, range_hdr)
                            }
                            _ => build_response(
                                StatusCode::FORBIDDEN,
                                None,
                                Cow::Borrowed(&b"Forbidden"[..]),
                            ),
                        }
                    })
                    .with_url(local_doc_url);
            }
            PreviewKind::Image => {
                return Err("图片由 GPUI 原生解码预览，无需启动 WebView2".into());
            }
        }

        let wrapper = RawHandleWrapper(parent_handle);
        let webview = builder.build_as_child(&wrapper).map_err(|e| {
            format!("初始化 WebView2 预览失败（请确认 Win11 WebView2 Runtime 可用）：{e}")
        })?;

        Ok(Self {
            webview,
            _web_context: web_context,
            target,
            zoom: 1.0,
            events_rx: rx,
            _events_tx: tx,
            office_session,
        })
    }

    pub fn set_bounds(&self, x: f64, y: f64, width: f64, height: f64) {
        let rect = Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(width.max(1.0), height.max(1.0)).into(),
        };
        let _ = self.webview.set_bounds(rect);
    }

    pub fn toggle_terminal_source(&self) {
        if self.target.terminal_preview {
            let _ = self.webview.evaluate_script("window.rioToggleSource?.()");
        }
    }

    pub fn set_visible(&self, visible: bool) {
        let _ = self.webview.set_visible(visible);
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(0.3, 4.0);
        let _ = self.webview.zoom(self.zoom);
    }

    pub fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        let _ = self.webview.zoom(1.0);
    }

    pub fn run_editor_command(&self, command: &str) {
        let escaped = serde_json::to_string(command).unwrap_or_else(|_| "\"\"".into());
        let js = format!("window.rainCommand && window.rainCommand({escaped});");
        let _ = self.webview.evaluate_script(&js);
    }

    pub fn flush_office(&self, force: bool) {
        let js = format!(
            "window.flushRain && window.flushRain({});",
            if force { "true" } else { "false" }
        );
        let _ = self.webview.evaluate_script(&js);
    }

    pub fn pause_media(&self) {
        let _ = self
            .webview
            .evaluate_script("document.querySelectorAll('video,audio').forEach(m => m.pause());");
    }

    pub fn drain_events(&mut self) -> Vec<BridgeEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events_rx.try_recv() {
            if let BridgeEvent::OfficeEvent(ref payload) = ev {
                if let Some(ref mut session) = self.office_session {
                    session.handle_message(payload);
                }
            }
            out.push(ev);
        }
        out
    }
}

const READONLY_SETUP: &str = r#"
const rioText = new TextDecoder().decode(Uint8Array.from(atob(document.getElementById('rain-source').textContent), c=>c.charCodeAt(0)));
"#;

const READONLY_FINISH: &str = r#"
const rioContent = document.querySelector('.ProseMirror')?.cloneNode(true);
const rioSource = document.createElement('pre');
rioSource.style.whiteSpace = 'pre-wrap';
rioSource.textContent = rioText;
if (rioContent) {
    rioContent.setAttribute('contenteditable','false');
    rioContent.setAttribute('aria-label','Markdown 只读预览');
    rioContent.querySelectorAll('input').forEach(el=>el.disabled=true);
    rioContent.querySelectorAll('a').forEach(el=>el.removeAttribute('href'));
    document.body.replaceChildren(rioContent);
} else {
    document.body.replaceChildren(rioSource);
}
delete window.rainCommand;
window.rioToggleSource = () => {
    if (rioContent) document.body.replaceChildren(rioSource.isConnected ? rioContent : rioSource);
};
window.addEventListener('keydown', e=>{
    if (!e.ctrlKey) return;
    const key=e.key.toLowerCase();
    const action=e.shiftKey && (key==='b' || key==='w') ? 'close' : e.altKey && key==='r' ? 'reload' : e.altKey && key==='v' ? 'source' : null;
    if (!action) return;
    e.preventDefault();
    window.webkit.messageHandlers.rainChange.postMessage({action});
});
"#;

fn wrap_on_dom_ready(script: &str) -> String {
    format!(
        "(function() {{\n  function __rioRun() {{\n{script}\n  }}\n  if (document.readyState === 'loading') {{\n    window.addEventListener('DOMContentLoaded', __rioRun, {{ once: true }});\n  }} else {{\n    __rioRun();\n  }}\n}})();"
    )
}

/// Stream video files in bounded chunks using HTTP Range (`206 Partial Content`)
/// instead of reading entire multi-hundred-MB files into RAM.
fn serve_video_range(
    path: &Path,
    mime: &str,
    range_header: Option<&str>,
) -> Response<Cow<'static, [u8]>> {
    let Ok(mut file) = File::open(path) else {
        return build_response(
            StatusCode::NOT_FOUND,
            None,
            Cow::Borrowed(&b"Not Found"[..]),
        );
    };
    let Ok(meta) = file.metadata() else {
        return build_response(
            StatusCode::NOT_FOUND,
            None,
            Cow::Borrowed(&b"Not Found"[..]),
        );
    };
    let total_len = meta.len();
    if total_len == 0 {
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header("Content-Length", "0")
            .body(Cow::Borrowed(&b""[..]))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])));
    }

    let (start, end, is_partial) =
        if let Some(raw) = range_header.and_then(|h| h.strip_prefix("bytes=")) {
            let first_range = raw.split(',').next().unwrap_or("").trim();
            let mut parts = first_range.splitn(2, '-');
            let start_str = parts.next().unwrap_or("").trim();
            let end_str = parts.next().unwrap_or("").trim();
            let (s, e) = if start_str.is_empty() {
                // Suffix range: bytes=-N
                let suffix = end_str.parse::<u64>().unwrap_or(0).min(total_len);
                (total_len.saturating_sub(suffix), total_len - 1)
            } else {
                let s = start_str.parse::<u64>().unwrap_or(0);
                let e = if end_str.is_empty() {
                    (s + MAX_VIDEO_RANGE_CHUNK - 1).min(total_len - 1)
                } else {
                    end_str
                        .parse::<u64>()
                        .unwrap_or(total_len - 1)
                        .min(s + MAX_VIDEO_RANGE_CHUNK - 1)
                        .min(total_len - 1)
                };
                (s, e)
            };
            if s >= total_len || s > e {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("Content-Range", format!("bytes */{total_len}"))
                    .body(Cow::Borrowed(&b""[..]))
                    .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])));
            }
            (s, e, true)
        } else if total_len > MAX_VIDEO_RANGE_CHUNK {
            // Large video without explicit Range header: return first 2 MiB as 206 so player switches to range requests.
            (0, MAX_VIDEO_RANGE_CHUNK - 1, true)
        } else {
            (0, total_len - 1, false)
        };

    let chunk_len = (end - start + 1) as usize;
    let mut buf = vec![0u8; chunk_len];
    if file.seek(SeekFrom::Start(start)).is_err() {
        return build_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            None,
            Cow::Borrowed(&b"Seek Error"[..]),
        );
    }
    let mut read_total = 0usize;
    while read_total < chunk_len {
        match file.read(&mut buf[read_total..]) {
            Ok(0) => break,
            Ok(n) => read_total += n,
            Err(_) => {
                return build_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    None,
                    Cow::Borrowed(&b"Read Error"[..]),
                );
            }
        }
    }
    buf.truncate(read_total);
    let actual_end = start + read_total.saturating_sub(1) as u64;

    if is_partial {
        Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header(
                "Content-Range",
                format!("bytes {start}-{actual_end}/{total_len}"),
            )
            .header("Content-Length", read_total.to_string())
            .body(Cow::Owned(buf))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
    } else {
        Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header("Content-Length", read_total.to_string())
            .body(Cow::Owned(buf))
            .unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
    }
}

fn serve_local_asset(req_path: &str, root: &Path) -> Response<Cow<'static, [u8]>> {
    let decoded = percent_decode(req_path);
    if let Some(file) = resolve_contained_asset(&decoded, root, ALLOWED_ASSET_EXTENSIONS) {
        if let Ok(bytes) = fs::read(&file) {
            let ext = file
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            let mime = mime_type_for_extension(ext);
            return build_response(StatusCode::OK, Some(mime), Cow::Owned(bytes));
        }
    }
    build_response(
        StatusCode::FORBIDDEN,
        None,
        Cow::Borrowed(&b"Forbidden"[..]),
    )
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn path_to_file_url(path: &Path) -> String {
    let s =
        crate::core::path_util::strip_verbatim_prefix(&path.to_string_lossy()).replace('\\', "/");
    let encoded: String = s
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}
