//! WebView2 <-> WebKit message bridge shim and offline JS editor asset loading.
//!
//! Instead of modifying macOS's `MarkdownEditor/editor.js` or `OfficeEditor/main.js`,
//! Rio injects this lightweight shim before document scripts run so calls to
//! `window.webkit.messageHandlers.<channel>.postMessage(payload)` transparently
//! forward to WebView2's `window.chrome.webview.postMessage({ channel, payload })`
//! (or wry's `window.ipc.postMessage`).

use std::fs;
use std::path::{Path, PathBuf};

/// Initialization script injected via WebView2 / wry before the page scripts run.
/// Keeps `MarkdownEditor/editor.js` and `OfficeEditor/main.js` 100% unmodified.
pub const WEBKIT_TO_WEBVIEW2_SHIM: &str = r#"
(function() {
  if (window.webkit && window.webkit.messageHandlers) return;
  function forward(channel, payload) {
    var msg = JSON.stringify({ channel: channel, payload: payload });
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(msg);
    } else if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === 'function') {
      window.chrome.webview.postMessage(msg);
    }
  }
  window.webkit = {
    messageHandlers: {
      rainChange: { postMessage: function(payload) { forward('rainChange', payload); } },
      rainOffice: { postMessage: function(payload) { forward('rainOffice', payload); } }
    }
  };
})();
"#;

#[derive(Debug, Clone, PartialEq)]
pub enum BridgeEvent {
    MarkdownChange(serde_json::Value),
    OfficeEvent(serde_json::Value),
}

pub fn parse_bridge_message(raw_json: &str) -> Option<BridgeEvent> {
    let v: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    let channel = v.get("channel")?.as_str()?;
    let payload = v.get("payload")?.clone();
    match channel {
        "rainChange" => Some(BridgeEvent::MarkdownChange(payload)),
        "rainOffice" => Some(BridgeEvent::OfficeEvent(payload)),
        _ => None,
    }
}

/// Locate bundled Markdown/Office JS assets at runtime:
/// 1) Adjacent to `Rio.exe` under `assets/Markdown/editor.js` or `assets/Office/main.js` (packaged build);
/// 2) Read-only fallback to the repository's prebuilt `Sources/Rain/Assets/...` during local dev.
pub fn load_bundled_script(subdir: &str, filename: &str) -> Option<String> {
    for base in asset_search_roots() {
        let candidate = base.join(subdir).join(filename);
        if let Ok(text) = fs::read_to_string(&candidate) {
            return Some(text);
        }
    }
    None
}

fn asset_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("assets"));
        }
    }
    // Repo-relative read-only fallback when running via `cargo run --manifest-path windows/Cargo.toml`.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo_root) = manifest_dir.parent() {
        roots.push(repo_root.join("Sources").join("Rain").join("Assets"));
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_forwarded_markdown_and_office_messages() {
        let md =
            parse_bridge_message(r#"{"channel":"rainChange","payload":{"version":1,"text":"hi"}}"#);
        assert!(matches!(md, Some(BridgeEvent::MarkdownChange(_))));

        let office = parse_bridge_message(r#"{"channel":"rainOffice","payload":{"ready":true}}"#);
        assert!(matches!(office, Some(BridgeEvent::OfficeEvent(_))));

        assert_eq!(
            parse_bridge_message(r#"{"channel":"unknown","payload":{}}"#),
            None
        );
    }

    #[test]
    fn finds_prebuilt_editor_scripts_in_repo() {
        assert!(load_bundled_script("Markdown", "editor.js").is_some());
        assert!(load_bundled_script("Office", "main.js").is_some());
    }
}
