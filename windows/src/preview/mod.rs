//! On-demand WebView2 document & media preview subsystem (Markdown, Office, HTML, PDF, Video).

pub mod bridge;
pub mod office;
pub mod policy;
#[cfg(feature = "ui")]
pub mod webview;
