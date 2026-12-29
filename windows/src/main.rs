//! Rio executable entry point: installs the panic crash logger and launches the GPUI app.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use rio::core::prefs::Preferences;
use rio::ui::workspace::open_new_rio_window;
use std::io::Write;
use std::path::PathBuf;

fn install_crash_logger() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "<unknown>".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let entry =
            format!("=== Rio panic ===\nlocation: {loc}\nmessage: {payload}\nbacktrace:\n{bt}\n\n");
        eprintln!("{entry}");
        if let Some(dir) = Preferences::log_dir() {
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("crash.log"))
            {
                let _ = f.write_all(entry.as_bytes());
            }
        }
    }));
}

fn main() {
    install_crash_logger();
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);
    gpui_platform::application()
        .with_assets(rio::ui::icons::RioAssetSource)
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut gpui::App| {
            open_new_rio_window(initial_path, cx);
            cx.activate(true);
        });
}
