//! Platform integration facade dispatching to native Win32/DWM on Windows and a dev shim elsewhere.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
pub use fallback::*;
