//! Persistent user preferences stored in `%APPDATA%\Rain\preferences.json` (Windows)
//! or `~/Library/Application Support/RainWin/preferences.json` (macOS dev).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Preferences {
    pub last_folder: Option<PathBuf>,
    #[serde(default)]
    pub stock_codes: String,
    /// Preferred default terminal shell ("auto", "sh", "git-bash", "wsl", "powershell", "cmd").
    #[serde(default)]
    pub default_shell: String,
}

impl Preferences {
    pub fn config_dir() -> Option<PathBuf> {
        let base = dirs::config_dir()?;
        Some(base.join("Rio"))
    }

    pub fn backup_root() -> Option<PathBuf> {
        let base = dirs::data_local_dir().or_else(dirs::config_dir)?;
        Some(base.join("Rio").join("Backups"))
    }

    pub fn webview_data_dir() -> Option<PathBuf> {
        let base = dirs::data_local_dir().or_else(dirs::config_dir)?;
        Some(base.join("Rio").join("WebView2"))
    }

    pub fn log_dir() -> Option<PathBuf> {
        let base = dirs::data_local_dir().or_else(dirs::config_dir)?;
        Some(base.join("Rio").join("logs"))
    }

    pub fn shell_dir() -> Option<PathBuf> {
        let base = dirs::data_local_dir().or_else(dirs::config_dir)?;
        Some(base.join("Rio").join("Shell"))
    }

    fn prefs_path() -> Option<PathBuf> {
        Some(Self::config_dir()?.join("preferences.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::prefs_path() else {
            return Self::default();
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::prefs_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
