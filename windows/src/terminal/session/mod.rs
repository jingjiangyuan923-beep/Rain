//! Interactive terminal session backed by:
//! - Windows 11 inbox ConPTY (`CreatePseudoConsole`) + Windows Job Object (`KILL_ON_JOB_CLOSE`)
//! - Unix PTY (`openpty`) on macOS for local UI/terminal development
//! - `alacritty_terminal` VT100/xterm state machine with 10,000-line scrollback and
//!   synchronized-update (`CSI ? 2026 h` / `CSI ? 2026 l`) timeout recovery.

#[cfg(windows)]
mod conpty;
mod directory;
mod reader;
mod snapshot;
#[cfg(unix)]
mod unix_pty;

pub use snapshot::{resolve_ansi_color, RenderCell, TermCursorShape, TerminalSnapshot};

use crate::core::path_util::ShellKind;
use crate::core::wake::WakeSignal;
use crate::terminal::env::{
    refresh_windows_path_in_env, sanitized_shell_env, ShellLaunchSpec, TERMINAL_SCROLLBACK_LINES,
};
use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;
use parking_lot::Mutex;
use snapshot::{clean_osc_title, copy_grid_lines, extract_snapshot};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone, Default)]
pub(super) struct RioTermListener {
    pub title: Arc<Mutex<Option<String>>>,
    pub directory: Arc<Mutex<Option<PathBuf>>>,
    pub dirty: Arc<AtomicBool>,
    pub sync_pending: Arc<AtomicBool>,
    pub write_back: Arc<Mutex<Vec<u8>>>,
    pub wake: WakeSignal,
}

impl RioTermListener {
    /// Flag new content for the next snapshot and wake the UI pump.
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Release);
        self.wake.notify();
    }
}

impl EventListener for RioTermListener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::Title(t) => {
                *self.title.lock() = Some(t);
                self.mark_dirty();
            }
            TermEvent::ResetTitle => {
                *self.title.lock() = None;
                self.mark_dirty();
            }
            TermEvent::Wakeup => {
                self.mark_dirty();
            }
            TermEvent::PtyWrite(text) => {
                self.write_back.lock().extend_from_slice(text.as_bytes());
            }
            _ => {}
        }
    }
}

/// Coupled VT parser and terminal grid so synchronized updates (BSU/ESU) can be timed out
/// cleanly by the UI pump even while the blocking PTY reader thread is idle on `ReadFile`.
pub(super) struct TermEngine {
    pub term: Term<RioTermListener>,
    pub parser: Processor,
}

impl TermEngine {
    pub fn new(cols: usize, rows: usize, listener: RioTermListener) -> Self {
        let cfg = TermConfig {
            scrolling_history: TERMINAL_SCROLLBACK_LINES,
            // Steady bar by default, like Rain; shells may still switch shape via DECSCUSR.
            default_cursor_style: alacritty_terminal::vte::ansi::CursorStyle {
                shape: alacritty_terminal::vte::ansi::CursorShape::Beam,
                blinking: false,
            },
            ..Default::default()
        };
        let size = GridSize { cols, rows };
        Self {
            term: Term::new(cfg, &size, listener),
            parser: Processor::new(),
        }
    }

    /// Feed raw PTY bytes into the VT parser, flushing any already-expired synchronized update.
    /// Returns `(rendered_outside_sync, has_pending_sync)`.
    pub fn advance_bytes(&mut self, bytes: &[u8], now: Instant) -> (bool, bool) {
        let prev_sync = self.parser.sync_bytes_count();
        self.parser.advance(&mut self.term, bytes);
        let mut rendered = self.parser.sync_bytes_count() < prev_sync + bytes.len();
        if self
            .parser
            .sync_timeout()
            .sync_timeout()
            .is_some_and(|deadline| now >= deadline)
        {
            self.parser.stop_sync(&mut self.term);
            rendered = true;
        }
        let pending_sync = self.parser.sync_timeout().sync_timeout().is_some();
        (rendered, pending_sync)
    }

    /// Force-flush an active BSU synchronized update once its timeout expires so a misbehaving
    /// TUI app that omits ESU (`CSI ? 2026 l`) can never freeze terminal output.
    pub fn poll_sync_timeout(&mut self, now: Instant) -> (bool, bool) {
        match self.parser.sync_timeout().sync_timeout() {
            Some(deadline) if now >= deadline => {
                self.parser.stop_sync(&mut self.term);
                let still_pending = self.parser.sync_timeout().sync_timeout().is_some();
                (true, still_pending)
            }
            Some(_) => (false, true),
            None => (false, false),
        }
    }

    pub fn stop_sync_if_pending(&mut self) {
        if self.parser.sync_timeout().sync_timeout().is_some() {
            self.parser.stop_sync(&mut self.term);
        }
    }
}

pub(super) trait PtyBackend {
    fn write_bytes(&mut self, data: &[u8]);
    fn resize(&mut self, cols: u16, rows: u16);
    fn has_active_child(&self) -> bool;
    fn terminate(&mut self);
}

pub(super) struct PtySpawnParams<'a> {
    pub launch: &'a ShellLaunchSpec,
    pub working_dir: &'a Path,
    pub env: &'a HashMap<String, String>,
    pub cols: u16,
    pub rows: u16,
    pub engine: Arc<Mutex<TermEngine>>,
    pub listener: RioTermListener,
    pub exited: Arc<AtomicBool>,
}

pub struct TerminalSession {
    pub id: u64,
    pub number: usize,
    pub shell_kind: ShellKind,
    pub default_name: String,
    pub launch: ShellLaunchSpec,
    pub working_dir: PathBuf,
    engine: Arc<Mutex<TermEngine>>,
    listener: RioTermListener,
    exited: Arc<AtomicBool>,
    last_size: (u16, u16),
    backend: Box<dyn PtyBackend + Send>,
}

impl TerminalSession {
    pub fn spawn(
        id: u64,
        number: usize,
        working_dir: PathBuf,
        spec: Option<ShellLaunchSpec>,
        cols: u16,
        rows: u16,
        wake: WakeSignal,
    ) -> Result<Self, String> {
        let launch = spec.unwrap_or_else(ShellLaunchSpec::discover_default);
        let cols = cols.max(10);
        let rows = rows.max(4);
        let listener = RioTermListener {
            wake,
            ..Default::default()
        };
        let engine = Arc::new(Mutex::new(TermEngine::new(
            cols as usize,
            rows as usize,
            listener.clone(),
        )));
        let exited = Arc::new(AtomicBool::new(false));

        let mut base_env: HashMap<String, String> = std::env::vars().collect();
        let cwd_str = working_dir.to_string_lossy().into_owned();
        base_env = sanitized_shell_env(&base_env, &cwd_str);
        for (k, v) in &launch.extra_env {
            base_env.insert(k.clone(), v.clone());
        }
        refresh_windows_path_in_env(&mut base_env);

        let params = PtySpawnParams {
            launch: &launch,
            working_dir: &working_dir,
            env: &base_env,
            cols,
            rows,
            engine: engine.clone(),
            listener: listener.clone(),
            exited: exited.clone(),
        };
        #[cfg(windows)]
        let backend = conpty::spawn_platform_pty(params)?;
        #[cfg(unix)]
        let backend = unix_pty::spawn_platform_pty(params)?;

        Ok(Self {
            id,
            number,
            shell_kind: launch.kind,
            default_name: launch.display_name.clone(),
            launch,
            working_dir,
            engine,
            listener,
            exited,
            last_size: (cols, rows),
            backend,
        })
    }

    pub fn current_directory(&self) -> PathBuf {
        self.listener
            .directory
            .lock()
            .clone()
            .unwrap_or_else(|| self.working_dir.clone())
    }

    pub fn last_size(&self) -> (u16, u16) {
        self.last_size
    }

    pub fn display_title(&self) -> String {
        if let Some(ref osc_title) = *self.listener.title.lock() {
            if let Some(clean) = clean_osc_title(osc_title) {
                return clean.to_string();
            }
        }
        format!("{} {}", self.default_name, self.number)
    }

    pub fn write_input(&mut self, bytes: &[u8]) {
        self.flush_write_back();
        if !bytes.is_empty() {
            self.backend.write_bytes(bytes);
        }
    }

    pub fn paste_text(&mut self, text: &str) {
        let bracketed = self
            .engine
            .lock()
            .term
            .mode()
            .contains(TermMode::BRACKETED_PASTE);
        if bracketed {
            // Strip embedded bracketed-paste control sequences to prevent escape injection.
            let sanitized = text.replace("\x1b[201~", "").replace("\x1b[200~", "");
            self.write_input(b"\x1b[200~");
            self.write_input(sanitized.as_bytes());
            self.write_input(b"\x1b[201~");
        } else {
            self.write_input(text.as_bytes());
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(10);
        let rows = rows.max(4);
        if self.last_size == (cols, rows) {
            return;
        }
        self.last_size = (cols, rows);
        let size = GridSize {
            cols: cols as usize,
            rows: rows as usize,
        };
        self.engine.lock().term.resize(size);
        self.backend.resize(cols, rows);
        self.listener.mark_dirty();
    }

    /// Scroll history lines (positive = scroll up into history, negative = scroll down).
    /// Applies Rain's 2x scrollback speed when not in alt-screen / mouse-capture apps.
    pub fn scroll_lines(&mut self, delta_lines: i32) {
        let mut eng = self.engine.lock();
        let mode = *eng.term.mode();
        let multiplier = if mode.contains(TermMode::ALT_SCREEN)
            || mode.intersects(
                TermMode::MOUSE_REPORT_CLICK
                    | TermMode::MOUSE_DRAG
                    | TermMode::MOUSE_MOTION
                    | TermMode::SGR_MOUSE,
            ) {
            1
        } else {
            2
        };
        eng.term
            .scroll_display(Scroll::Delta(delta_lines * multiplier));
        self.listener.mark_dirty();
    }

    pub fn scroll_to_bottom(&mut self) {
        self.engine.lock().term.scroll_display(Scroll::Bottom);
        self.listener.mark_dirty();
    }

    pub fn has_pending_sync(&self) -> bool {
        self.listener.sync_pending.load(Ordering::Acquire)
    }

    pub fn take_dirty(&self) -> bool {
        if self.has_pending_sync() {
            let (flushed, still_pending) = self.engine.lock().poll_sync_timeout(Instant::now());
            self.listener
                .sync_pending
                .store(still_pending, Ordering::Release);
            if flushed {
                self.listener.mark_dirty();
            }
        }
        self.listener.dirty.swap(false, Ordering::AcqRel)
    }

    pub fn is_exited(&self) -> bool {
        self.exited.load(Ordering::Acquire)
    }

    pub fn has_running_task(&self) -> bool {
        !self.is_exited() && self.backend.has_active_child()
    }

    pub fn terminate(&mut self) {
        self.backend.terminate();
        self.exited.store(true, Ordering::Release);
    }

    fn flush_write_back(&mut self) {
        let pending = {
            let mut wb = self.listener.write_back.lock();
            if wb.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut *wb))
            }
        };
        if let Some(bytes) = pending {
            self.backend.write_bytes(&bytes);
        }
    }

    pub fn snapshot(&mut self) -> TerminalSnapshot {
        self.flush_write_back();
        let eng = self.engine.lock();
        let title = self.listener.title.lock().clone();
        extract_snapshot(&eng.term, title, self.is_exited())
    }

    /// Extract plain text from a grid rectangle (`start_row..=end_row`) for clipboard copy.
    pub fn copy_lines_text(&self, start_row: usize, end_row: usize) -> String {
        let eng = self.engine.lock();
        copy_grid_lines(&eng.term, start_row, end_row)
    }

    /// Copy all currently visible lines from the terminal viewport.
    pub fn copy_visible_text(&self) -> String {
        let eng = self.engine.lock();
        let rows = eng.term.screen_lines();
        if rows == 0 {
            return String::new();
        }
        let raw = copy_grid_lines(&eng.term, 0, rows.saturating_sub(1));
        raw.trim_end_matches('\n').to_string()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn synchronized_update_buffers_until_esu_or_flushes_on_timeout() {
        let listener = RioTermListener::default();
        let mut engine = TermEngine::new(40, 6, listener);
        let now = Instant::now();

        // Start BSU (`CSI ? 2026 h`) and send partial content without ESU (`CSI ? 2026 l`).
        let (_, pending) = engine.advance_bytes(b"\x1b[?2026hSyncFrame", now);
        assert!(pending);
        assert_eq!(copy_grid_lines(&engine.term, 0, 0), "");

        // Before the 150ms sync deadline, polling timeout leaves the buffer intact.
        let (flushed_early, still_pending) =
            engine.poll_sync_timeout(now + Duration::from_millis(10));
        assert!(!flushed_early);
        assert!(still_pending);
        assert_eq!(copy_grid_lines(&engine.term, 0, 0), "");

        // Once the sync timeout elapses, polling flushes the buffered frame so output never freezes.
        let (flushed, pending_after) = engine.poll_sync_timeout(now + Duration::from_secs(1));
        assert!(flushed);
        assert!(!pending_after);
        assert_eq!(copy_grid_lines(&engine.term, 0, 0), "SyncFrame");

        // Standard BSU..ESU pair flushes immediately on ESU without waiting for timeout.
        let (_, pending_pair) =
            engine.advance_bytes(b"\r\n\x1b[?2026hAtomicLine\x1b[?2026l", Instant::now());
        assert!(!pending_pair);
        assert_eq!(copy_grid_lines(&engine.term, 1, 1), "AtomicLine");
    }
}
