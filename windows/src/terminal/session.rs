//! Interactive terminal session backed by:
//! - Windows 11 inbox ConPTY (`CreatePseudoConsole`) + Windows Job Object (`KILL_ON_JOB_CLOSE`)
//! - Unix PTY (`openpty`) on macOS for local UI/terminal development
//! - `alacritty_terminal` VT100/xterm state machine with 5,000-line scrollback.

use crate::core::path_util::ShellKind;
use crate::core::theme::colors;
use crate::terminal::env::{
    refresh_windows_path_in_env, sanitized_shell_env, ShellLaunchSpec, TERMINAL_SCROLLBACK_LINES,
};
use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags as CellFlags;
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color as AnsiColor, NamedColor, Processor};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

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

#[derive(Debug, Clone)]
pub struct RenderCell {
    pub ch: char,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub underline: bool,
    pub wide_spacer: bool,
}

#[derive(Debug, Clone)]
pub struct TerminalSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_visible: bool,
    pub display_offset: usize,
    pub alt_screen: bool,
    pub mouse_mode: bool,
    pub app_cursor: bool,
    pub lines: Vec<Vec<RenderCell>>,
    pub title: Option<String>,
    pub exited: bool,
}

#[derive(Clone, Default)]
struct RioTermListener {
    title: Arc<Mutex<Option<String>>>,
    dirty: Arc<AtomicBool>,
    write_back: Arc<Mutex<Vec<u8>>>,
}

impl EventListener for RioTermListener {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::Title(t) => {
                *self.title.lock() = Some(t);
                self.dirty.store(true, Ordering::Release);
            }
            TermEvent::ResetTitle => {
                *self.title.lock() = None;
                self.dirty.store(true, Ordering::Release);
            }
            TermEvent::Wakeup => {
                self.dirty.store(true, Ordering::Release);
            }
            TermEvent::PtyWrite(text) => {
                self.write_back.lock().extend_from_slice(text.as_bytes());
            }
            _ => {}
        }
    }
}

pub struct TerminalSession {
    pub id: u64,
    pub number: usize,
    pub shell_kind: ShellKind,
    pub default_name: String,
    pub custom_name: Option<String>,
    pub working_dir: PathBuf,
    term: Arc<Mutex<Term<RioTermListener>>>,
    listener: RioTermListener,
    exited: Arc<AtomicBool>,
    last_size: (u16, u16),
    backend: Box<dyn PtyBackend + Send>,
}

trait PtyBackend {
    fn write_bytes(&mut self, data: &[u8]);
    fn resize(&mut self, cols: u16, rows: u16);
    fn has_active_child(&self) -> bool;
    fn terminate(&mut self);
}

impl TerminalSession {
    pub fn spawn(
        id: u64,
        number: usize,
        working_dir: PathBuf,
        spec: Option<ShellLaunchSpec>,
        cols: u16,
        rows: u16,
    ) -> Result<Self, String> {
        let launch = spec.unwrap_or_else(ShellLaunchSpec::discover_default);
        let cols = cols.max(10);
        let rows = rows.max(4);
        let listener = RioTermListener::default();
        let mut cfg = TermConfig::default();
        cfg.scrolling_history = TERMINAL_SCROLLBACK_LINES;
        let size = GridSize {
            cols: cols as usize,
            rows: rows as usize,
        };
        let term = Arc::new(Mutex::new(Term::new(cfg, &size, listener.clone())));
        let exited = Arc::new(AtomicBool::new(false));

        let mut base_env: HashMap<String, String> = std::env::vars().collect();
        let cwd_str = working_dir.to_string_lossy().into_owned();
        base_env = sanitized_shell_env(&base_env, &cwd_str);
        for (k, v) in &launch.extra_env {
            base_env.insert(k.clone(), v.clone());
        }
        refresh_windows_path_in_env(&mut base_env);

        let backend = spawn_platform_pty(
            &launch,
            &working_dir,
            &base_env,
            cols,
            rows,
            term.clone(),
            listener.clone(),
            exited.clone(),
        )?;

        Ok(Self {
            id,
            number,
            shell_kind: launch.kind,
            default_name: launch.display_name,
            custom_name: None,
            working_dir,
            term,
            listener,
            exited,
            last_size: (cols, rows),
            backend,
        })
    }

    pub fn last_size(&self) -> (u16, u16) {
        self.last_size
    }

    pub fn display_title(&self) -> String {
        if let Some(ref custom) = self.custom_name {
            if !custom.trim().is_empty() {
                return custom.clone();
            }
        }
        if let Some(ref osc_title) = *self.listener.title.lock() {
            let trimmed = osc_title.trim();
            let lower = trimmed.to_ascii_lowercase();
            let is_raw_shell_exe = lower.ends_with(".exe")
                || lower.ends_with(".exe -i")
                || (lower.contains(":\\") && lower.contains("busybox"))
                || lower == "windows powershell"
                || lower == "command prompt";
            if !trimmed.is_empty() && trimmed.len() <= 48 && !is_raw_shell_exe {
                return trimmed.to_string();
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
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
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
        self.term.lock().resize(size);
        self.backend.resize(cols, rows);
    }

    /// Scroll history lines (positive = scroll up into history, negative = scroll down).
    /// Applies Rain's 2x scrollback speed when not in alt-screen / mouse-capture apps.
    pub fn scroll_lines(&mut self, delta_lines: i32) {
        let mut term = self.term.lock();
        let mode = *term.mode();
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
        term.scroll_display(Scroll::Delta(delta_lines * multiplier));
        self.listener.dirty.store(true, Ordering::Release);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.term.lock().scroll_display(Scroll::Bottom);
        self.listener.dirty.store(true, Ordering::Release);
    }

    /// Forward an SGR mouse-wheel event (button 64 = up, 65 = down) when a TUI app enables mouse tracking.
    pub fn send_mouse_wheel(&mut self, up: bool, col_1based: usize, row_1based: usize) {
        let btn = if up { 64 } else { 65 };
        let col = col_1based.max(1);
        let row = row_1based.max(1);
        let seq = format!("\x1b[<{btn};{col};{row}M");
        self.write_input(seq.as_bytes());
    }

    pub fn take_dirty(&self) -> bool {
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
        let term = self.term.lock();
        let content = term.renderable_content();
        let cols = term.columns();
        let rows = term.screen_lines();
        let display_offset = content.display_offset;
        let mode = content.mode;
        let cursor = content.cursor;

        let mut lines = vec![
            vec![
                RenderCell {
                    ch: ' ',
                    fg: colors::FG,
                    bg: None,
                    bold: false,
                    underline: false,
                    wide_spacer: false,
                };
                cols
            ];
            rows
        ];

        for indexed in content.display_iter {
            let line_idx = indexed.point.line.0 + display_offset as i32;
            let col_idx = indexed.point.column.0;
            if line_idx < 0 || line_idx >= rows as i32 || col_idx >= cols {
                continue;
            }
            let cell = indexed.cell;
            let flags = cell.flags;
            let mut fg = resolve_ansi_color(cell.fg, true);
            let mut bg = match cell.bg {
                AnsiColor::Named(NamedColor::Background) => None,
                other => Some(resolve_ansi_color(other, false)),
            };
            if flags.contains(CellFlags::INVERSE) {
                let actual_bg = bg.unwrap_or(colors::BG);
                bg = Some(fg);
                fg = actual_bg;
            }
            lines[line_idx as usize][col_idx] = RenderCell {
                ch: cell.c,
                fg,
                bg,
                bold: flags.contains(CellFlags::BOLD),
                underline: flags.contains(CellFlags::UNDERLINE),
                wide_spacer: flags.contains(CellFlags::WIDE_CHAR_SPACER),
            };
        }

        let cursor_row_i32 = cursor.point.line.0 + display_offset as i32;
        let cursor_visible = mode.contains(TermMode::SHOW_CURSOR)
            && cursor_row_i32 >= 0
            && (cursor_row_i32 as usize) < rows;

        TerminalSnapshot {
            cols,
            rows,
            cursor_col: cursor.point.column.0.min(cols.saturating_sub(1)),
            cursor_row: cursor_row_i32.clamp(0, rows.saturating_sub(1) as i32) as usize,
            cursor_visible,
            display_offset,
            alt_screen: mode.contains(TermMode::ALT_SCREEN),
            mouse_mode: mode.intersects(
                TermMode::MOUSE_REPORT_CLICK
                    | TermMode::MOUSE_DRAG
                    | TermMode::MOUSE_MOTION
                    | TermMode::SGR_MOUSE,
            ),
            app_cursor: mode.contains(TermMode::APP_CURSOR),
            lines,
            title: self.listener.title.lock().clone(),
            exited: self.is_exited(),
        }
    }

    /// Extract plain text from a grid rectangle (start_row..=end_row) for Ctrl+C copy.
    pub fn copy_lines_text(&self, start_row: usize, end_row: usize) -> String {
        let term = self.term.lock();
        let grid = term.grid();
        let rows = term.screen_lines();
        let cols = term.columns();
        if rows == 0 || cols == 0 || start_row >= rows {
            return String::new();
        }
        let end_row = end_row.min(rows - 1);
        if start_row > end_row {
            return String::new();
        }
        let offset = grid.display_offset() as i32;
        let mut out = Vec::with_capacity(end_row - start_row + 1);
        for r in start_row..=end_row {
            let line = Line(r as i32 - offset);
            let mut s = String::new();
            for c in 0..cols {
                let cell = &grid[line][Column(c)];
                if !cell.flags.contains(CellFlags::WIDE_CHAR_SPACER) {
                    s.push(cell.c);
                }
            }
            out.push(s.trim_end().to_string());
        }
        out.join("\n")
    }

    /// Copy all currently visible non-empty lines from the terminal viewport.
    pub fn copy_visible_text(&self) -> String {
        let rows = self.term.lock().screen_lines();
        if rows == 0 {
            return String::new();
        }
        let raw = self.copy_lines_text(0, rows.saturating_sub(1));
        raw.trim_end_matches('\n').to_string()
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.terminate();
    }
}

pub fn resolve_ansi_color(color: AnsiColor, is_fg: bool) -> u32 {
    match color {
        AnsiColor::Spec(rgb) => ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | (rgb.b as u32),
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::BrightForeground => colors::FG,
            NamedColor::Background => colors::BG,
            NamedColor::Black => 0x242830,
            NamedColor::Red => 0xf08088,
            NamedColor::Green => 0x87ce91,
            NamedColor::Yellow => 0xe9bd78,
            NamedColor::Blue => 0x79baff,
            NamedColor::Magenta => 0xc79af4,
            NamedColor::Cyan => 0x70d0d9,
            NamedColor::White => 0xdce0e5,
            NamedColor::BrightBlack => 0x5c6675,
            NamedColor::BrightRed => 0xff949b,
            NamedColor::BrightGreen => 0x9ee0a7,
            NamedColor::BrightYellow => 0xf4cf8e,
            NamedColor::BrightBlue => 0x97cbff,
            NamedColor::BrightMagenta => 0xd9b3ff,
            NamedColor::BrightCyan => 0x8be4ec,
            NamedColor::BrightWhite => 0xf4f6f9,
            NamedColor::DimForeground => colors::MUTED,
            _ => {
                if is_fg {
                    colors::FG
                } else {
                    colors::BG
                }
            }
        },
        AnsiColor::Indexed(idx) => indexed_256_color(idx),
    }
}

fn indexed_256_color(idx: u8) -> u32 {
    const ANSI16: [u32; 16] = [
        0x242830, 0xf08088, 0x87ce91, 0xe9bd78, 0x79baff, 0xc79af4, 0x70d0d9, 0xdce0e5,
        0x5c6675, 0xff949b, 0x9ee0a7, 0xf4cf8e, 0x97cbff, 0xd9b3ff, 0x8be4ec, 0xf4f6f9,
    ];
    if idx < 16 {
        return ANSI16[idx as usize];
    }
    if idx >= 232 {
        let g = (8 + (idx - 232) as u32 * 10) & 0xff;
        return (g << 16) | (g << 8) | g;
    }
    let n = idx - 16;
    let r = n / 36;
    let g = (n % 36) / 6;
    let b = n % 6;
    let map = |v: u8| -> u32 { if v == 0 { 0 } else { 55 + v as u32 * 40 } };
    (map(r) << 16) | (map(g) << 8) | map(b)
}

// ============================================================================
// Windows 11 Inbox ConPTY + Job Object Backend
// ============================================================================
#[cfg(windows)]
fn spawn_platform_pty(
    launch: &ShellLaunchSpec,
    working_dir: &Path,
    env: &HashMap<String, String>,
    cols: u16,
    rows: u16,
    term: Arc<Mutex<Term<RioTermListener>>>,
    listener: RioTermListener,
    exited: Arc<AtomicBool>,
) -> Result<Box<dyn PtyBackend + Send>, String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Console::{
        ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON,
    };
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows::Win32::System::Pipes::CreatePipe;
    use windows::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        ResumeThread, TerminateProcess, UpdateProcThreadAttribute, CREATE_SUSPENDED,
        CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTUPINFOEXW, STARTUPINFOW,
    };

    struct SendHpc(isize);
    unsafe impl Send for SendHpc {}

    struct WinConPty {
        hpc: HPCON,
        writer: Arc<Mutex<Option<std::fs::File>>>,
        job: HANDLE,
        process: HANDLE,
        closed: bool,
    }

    // Safety: Win32 handles owned exclusively by WinConPty are thread-safe to move between threads.
    unsafe impl Send for WinConPty {}

    impl PtyBackend for WinConPty {
        fn write_bytes(&mut self, data: &[u8]) {
            if !self.closed {
                if let Some(ref mut w) = *self.writer.lock() {
                    let _ = w.write_all(data);
                    let _ = w.flush();
                }
            }
        }

        fn resize(&mut self, cols: u16, rows: u16) {
            if !self.closed {
                let coord = COORD {
                    X: cols as i16,
                    Y: rows as i16,
                };
                unsafe {
                    let _ = ResizePseudoConsole(self.hpc, coord);
                }
            }
        }

        fn has_active_child(&self) -> bool {
            use windows::Win32::System::JobObjects::{
                JobObjectBasicAccountingInformation, QueryInformationJobObject,
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
            };
            if self.closed {
                return false;
            }
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            let ok = unsafe {
                QueryInformationJobObject(
                    Some(self.job),
                    JobObjectBasicAccountingInformation,
                    &mut info as *mut _ as *mut std::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    None,
                )
            };
            // ActiveProcesses == 1 means only the idle shell itself is running; > 1 means a child task is active.
            ok.is_ok() && info.ActiveProcesses > 1
        }

        fn terminate(&mut self) {
            if self.closed {
                return;
            }
            self.closed = true;
            // 1. Close input pipe handle FIRST so conhost sees EOF immediately.
            let _ = self.writer.lock().take();
            // 2. Kill BOTH the job tree AND the direct shell process (fallback if nested job
            //    assignment was forbidden by an outer sandbox/job object).
            unsafe {
                let _ = TerminateJobObject(self.job, 1);
                let _ = TerminateProcess(self.process, 1);
                let _ = CloseHandle(self.process);
                let _ = CloseHandle(self.job);
            }
            // 3. Offload ClosePseudoConsole to a detached thread: it waits synchronously on ALPC
            //    (Wait LpcReply) until conhost.exe drains and exits, which must NEVER stall UI close.
            let hpc_raw = SendHpc(self.hpc.0);
            let _ = thread::Builder::new()
                .name("rio-conpty-close".into())
                .spawn(move || unsafe {
                    let h = hpc_raw;
                    ClosePseudoConsole(HPCON(h.0));
                });
        }
    }

    impl Drop for WinConPty {
        fn drop(&mut self) {
            self.terminate();
        }
    }

    unsafe {
        let mut pty_in_read = HANDLE::default();
        let mut pty_in_write = HANDLE::default();
        let mut pty_out_read = HANDLE::default();
        let mut pty_out_write = HANDLE::default();

        CreatePipe(&mut pty_in_read, &mut pty_in_write, None, 0)
            .map_err(|e| format!("CreatePipe(in) failed: {e}"))?;
        CreatePipe(&mut pty_out_read, &mut pty_out_write, None, 0)
            .map_err(|e| format!("CreatePipe(out) failed: {e}"))?;

        let size = COORD {
            X: cols as i16,
            Y: rows as i16,
        };
        let hpc = CreatePseudoConsole(size, pty_in_read, pty_out_write, 0)
            .map_err(|e| format!("CreatePseudoConsole failed: {e}"))?;

        // Close pipe ends owned by ConPTY itself.
        let _ = CloseHandle(pty_in_read);
        let _ = CloseHandle(pty_out_write);

        // Configure StartupInfoEx with PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE.
        let mut attr_size: usize = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut attr_size);
        let mut attr_buf = vec![0u8; attr_size.max(64)];
        let attr_list = LPPROC_THREAD_ATTRIBUTE_LIST(attr_buf.as_mut_ptr() as *mut c_void);
        InitializeProcThreadAttributeList(Some(attr_list), 1, None, &mut attr_size)
            .map_err(|e| format!("InitializeProcThreadAttributeList failed: {e}"))?;
        UpdateProcThreadAttribute(
            attr_list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            Some(hpc.0 as *const c_void),
            std::mem::size_of::<HPCON>(),
            None,
            None,
        )
        .map_err(|e| format!("UpdateProcThreadAttribute failed: {e}"))?;

        let mut si = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOEXW>() as u32,
                ..Default::default()
            },
            lpAttributeList: attr_list,
        };

        let mut cmdline = format!("\"{}\"", launch.program.to_string_lossy());
        for arg in &launch.args {
            cmdline.push(' ');
            cmdline.push_str(arg);
        }
        let mut cmdline_wide: Vec<u16> = std::ffi::OsStr::new(&cmdline)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let cwd_wide: Vec<u16> = working_dir
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();

        // Build UTF-16 double-NUL-terminated environment block.
        let mut env_pairs: Vec<(&String, &String)> = env.iter().collect();
        env_pairs.sort_by(|a, b| a.0.to_ascii_uppercase().cmp(&b.0.to_ascii_uppercase()));
        let mut env_block: Vec<u16> = Vec::new();
        for (k, v) in env_pairs {
            let entry = format!("{k}={v}");
            env_block.extend(std::ffi::OsStr::new(&entry).encode_wide());
            env_block.push(0);
        }
        env_block.push(0);

        let mut pi = PROCESS_INFORMATION::default();
        let created = CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(cmdline_wide.as_mut_ptr())),
            None,
            None,
            false,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
            Some(env_block.as_ptr() as *const c_void),
            PCWSTR(cwd_wide.as_ptr()),
            &mut si.StartupInfo,
            &mut pi,
        );
        DeleteProcThreadAttributeList(attr_list);

        if let Err(e) = created {
            ClosePseudoConsole(hpc);
            let _ = CloseHandle(pty_in_write);
            let _ = CloseHandle(pty_out_read);
            return Err(format!("CreateProcessW failed: {e}"));
        }

        // Attach suspended child shell to a Job Object BEFORE resuming it so no grandchildren
        // can escape the job tree before assignment.
        let job = match CreateJobObjectW(None, PCWSTR::null()) {
            Ok(j) => j,
            Err(e) => {
                let _ = TerminateProcess(pi.hProcess, 1);
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
                ClosePseudoConsole(hpc);
                let _ = CloseHandle(pty_in_write);
                let _ = CloseHandle(pty_out_read);
                return Err(format!("CreateJobObjectW failed: {e}"));
            }
        };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        let _ = AssignProcessToJobObject(job, pi.hProcess);
        let _ = ResumeThread(pi.hThread);
        let _ = CloseHandle(pi.hThread);

        let writer = Arc::new(Mutex::new(Some(std::fs::File::from_raw_handle(
            pty_in_write.0,
        ))));
        let writer_bg = writer.clone();
        let mut reader = std::fs::File::from_raw_handle(pty_out_read.0);

        thread::spawn(move || {
            use std::io::Read;
            let mut parser: Processor = Processor::new();
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        {
                            let mut locked = term.lock();
                            parser.advance(&mut *locked, &buf[..n]);
                        }
                        // Flush terminal DSR/DA1/OSC responses immediately on the reader thread.
                        let pending = {
                            let mut wb = listener.write_back.lock();
                            if wb.is_empty() {
                                None
                            } else {
                                Some(std::mem::take(&mut *wb))
                            }
                        };
                        if let Some(reply) = pending {
                            if let Some(ref mut w) = *writer_bg.lock() {
                                let _ = w.write_all(&reply);
                                let _ = w.flush();
                            }
                        }
                        listener.dirty.store(true, Ordering::Release);
                    }
                }
            }
            exited.store(true, Ordering::Release);
            listener.dirty.store(true, Ordering::Release);
        });

        Ok(Box::new(WinConPty {
            hpc,
            writer,
            job,
            process: pi.hProcess,
            closed: false,
        }))
    }
}

// ============================================================================
// Unix PTY Dev Fallback (macOS local GPUI UI debugging)
// ============================================================================
#[cfg(unix)]
fn spawn_platform_pty(
    launch: &ShellLaunchSpec,
    working_dir: &Path,
    env: &HashMap<String, String>,
    cols: u16,
    rows: u16,
    term: Arc<Mutex<Term<RioTermListener>>>,
    listener: RioTermListener,
    exited: Arc<AtomicBool>,
) -> Result<Box<dyn PtyBackend + Send>, String> {
    use std::ffi::CString;
    use std::os::fd::FromRawFd;

    struct UnixPty {
        master_fd: i32,
        writer: Arc<Mutex<Option<std::fs::File>>>,
        child_pid: libc::pid_t,
        closed: bool,
    }

    impl PtyBackend for UnixPty {
        fn write_bytes(&mut self, data: &[u8]) {
            if !self.closed {
                if let Some(ref mut w) = *self.writer.lock() {
                    let _ = w.write_all(data);
                    let _ = w.flush();
                }
            }
        }

        fn resize(&mut self, cols: u16, rows: u16) {
            if !self.closed {
                let ws = libc::winsize {
                    ws_row: rows,
                    ws_col: cols,
                    ws_xpixel: 0,
                    ws_ypixel: 0,
                };
                unsafe {
                    libc::ioctl(self.master_fd, libc::TIOCSWINSZ, &ws);
                }
            }
        }

        fn has_active_child(&self) -> bool {
            if self.closed || self.child_pid <= 0 {
                return false;
            }
            unsafe { libc::kill(self.child_pid, 0) == 0 }
        }

        fn terminate(&mut self) {
            if self.closed {
                return;
            }
            self.closed = true;
            let _ = self.writer.lock().take();
            if self.child_pid > 0 {
                unsafe {
                    libc::kill(-self.child_pid, libc::SIGHUP);
                    libc::kill(self.child_pid, libc::SIGTERM);
                }
            }
        }
    }

    impl Drop for UnixPty {
        fn drop(&mut self) {
            self.terminate();
        }
    }

    unsafe {
        let mut master: libc::c_int = -1;
        let mut slave: libc::c_int = -1;
        let mut ws = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        if libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws) != 0 {
            return Err("openpty failed".into());
        }

        let pid = libc::fork();
        if pid < 0 {
            libc::close(master);
            libc::close(slave);
            return Err("fork failed".into());
        }

        if pid == 0 {
            libc::close(master);
            libc::setsid();
            libc::ioctl(slave, libc::TIOCSCTTY as _, 0);
            libc::dup2(slave, 0);
            libc::dup2(slave, 1);
            libc::dup2(slave, 2);
            if slave > 2 {
                libc::close(slave);
            }
            let _ = std::env::set_current_dir(working_dir);
            for (k, v) in env {
                std::env::set_var(k, v);
            }
            let prog = CString::new(launch.program.to_string_lossy().as_bytes())
                .unwrap_or_else(|_| CString::new("/bin/zsh").unwrap());
            let mut argv_c = vec![prog.clone()];
            for a in &launch.args {
                if let Ok(ca) = CString::new(a.as_bytes()) {
                    argv_c.push(ca);
                }
            }
            let mut argv_ptrs: Vec<*const libc::c_char> =
                argv_c.iter().map(|s| s.as_ptr()).collect();
            argv_ptrs.push(std::ptr::null());
            libc::execvp(prog.as_ptr(), argv_ptrs.as_ptr());
            libc::_exit(127);
        }

        libc::close(slave);
        let read_fd = libc::dup(master);
        let writer = Arc::new(Mutex::new(Some(std::fs::File::from_raw_fd(master))));
        let writer_bg = writer.clone();
        let mut reader = std::fs::File::from_raw_fd(read_fd);

        thread::spawn(move || {
            use std::io::Read;
            let mut parser: Processor = Processor::new();
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        {
                            let mut locked = term.lock();
                            parser.advance(&mut *locked, &buf[..n]);
                        }
                        let pending = {
                            let mut wb = listener.write_back.lock();
                            if wb.is_empty() {
                                None
                            } else {
                                Some(std::mem::take(&mut *wb))
                            }
                        };
                        if let Some(reply) = pending {
                            if let Some(ref mut w) = *writer_bg.lock() {
                                let _ = w.write_all(&reply);
                                let _ = w.flush();
                            }
                        }
                        listener.dirty.store(true, Ordering::Release);
                    }
                }
            }
            exited.store(true, Ordering::Release);
            listener.dirty.store(true, Ordering::Release);
        });

        Ok(Box::new(UnixPty {
            master_fd: master,
            writer,
            child_pid: pid,
            closed: false,
        }))
    }
}
