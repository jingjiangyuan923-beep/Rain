//! Rio library crate: cross-platform core models, syntax engine, background services,
//! text editor, integrated terminal, document preview, Win11 platform layer, and GPUI UI.

pub mod core;
pub mod editor;
pub mod platform;
pub mod preview;
pub mod services;
pub mod syntax;
pub mod terminal;
#[cfg(feature = "ui")]
pub mod ui;
