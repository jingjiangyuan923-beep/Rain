//! Non-Windows (macOS) platform shim allowing Rio's GPUI UI and core tests to run natively on Mac.

#![cfg(not(windows))]

use crossbeam_channel::{bounded, Receiver};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn apply_win11_window_chrome(_hwnd_raw: isize) {}

#[derive(Debug, Clone)]
pub enum FsWatchEvent {
    Paths(Vec<PathBuf>),
    FullRescan,
}

pub struct DirectoryWatcher {
    pub rx: Receiver<FsWatchEvent>,
}

impl DirectoryWatcher {
    pub fn start(_root: PathBuf) -> Option<Self> {
        let (_tx, rx) = bounded(1);
        Some(Self { rx })
    }
}

pub fn reveal_in_file_manager(path: &Path) {
    let _ = Command::new("open").arg("-R").arg(path).spawn();
}

pub fn open_with_default_app(path: &Path) -> Result<(), String> {
    #[cfg(feature = "ui")]
    {
        open::that(path).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "ui"))]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

pub fn move_to_trash(path: &Path) -> Result<(), String> {
    #[cfg(feature = "ui")]
    {
        trash::delete(path).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "ui"))]
    {
        let _ = path;
        Err("trash requires ui feature".into())
    }
}
