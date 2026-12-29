//! Windows 11 inbox ConPTY (`CreatePseudoConsole`) + Windows Job Object (`KILL_ON_JOB_CLOSE`)
//! process tree lifecycle and non-blocking ALPC teardown.

use super::reader::spawn_pty_reader_thread;
use super::{PtyBackend, PtySpawnParams};
use parking_lot::Mutex;
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::sync::Arc;
use std::thread;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Console::{
    ClosePseudoConsole, CreatePseudoConsole, ResizePseudoConsole, COORD, HPCON,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, ResumeThread,
    TerminateProcess, UpdateProcThreadAttribute, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTUPINFOEXW, STARTUPINFOW,
};

struct SendHpc(isize);
// Safety: `HPCON` is closed exclusively on the detached teardown thread once `closed = true`.
unsafe impl Send for SendHpc {}

struct WinConPty {
    hpc: HPCON,
    writer: Arc<Mutex<Option<File>>>,
    job: HANDLE,
    process: HANDLE,
    closed: bool,
}

// Safety: Win32 handles owned exclusively by `WinConPty` are thread-safe to move across threads.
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
        if self.closed {
            return false;
        }
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let ok = unsafe {
            QueryInformationJobObject(
                Some(self.job),
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut c_void,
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

pub(super) fn spawn_platform_pty(
    params: PtySpawnParams<'_>,
) -> Result<Box<dyn PtyBackend + Send>, String> {
    let PtySpawnParams {
        launch,
        working_dir,
        env,
        cols,
        rows,
        engine,
        listener,
        exited,
    } = params;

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

        let si = STARTUPINFOEXW {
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
        env_pairs.sort_by_key(|a| a.0.to_ascii_uppercase());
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
            &si.StartupInfo,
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

        let writer = Arc::new(Mutex::new(Some(File::from_raw_handle(pty_in_write.0))));
        let reader = File::from_raw_handle(pty_out_read.0);
        spawn_pty_reader_thread(reader, writer.clone(), engine, listener, exited);

        Ok(Box::new(WinConPty {
            hpc,
            writer,
            job,
            process: pi.hProcess,
            closed: false,
        }))
    }
}
