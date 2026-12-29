//! Unix PTY (`openpty`) development fallback used for local GPUI UI debugging on macOS.

use super::reader::spawn_pty_reader_thread;
use super::{PtyBackend, PtySpawnParams};
use parking_lot::Mutex;
use std::ffi::CString;
use std::fs::File;
use std::io::Write;
use std::os::fd::FromRawFd;
use std::sync::Arc;

struct UnixPty {
    master_fd: i32,
    writer: Arc<Mutex<Option<File>>>,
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
        let mut master: libc::c_int = -1;
        let mut slave: libc::c_int = -1;
        let mut ws = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        if libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut ws,
        ) != 0
        {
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
                .unwrap_or_else(|_| c"/bin/zsh".to_owned());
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
        let writer = Arc::new(Mutex::new(Some(File::from_raw_fd(master))));
        let reader = File::from_raw_fd(read_fd);
        spawn_pty_reader_thread(reader, writer.clone(), engine, listener, exited);

        Ok(Box::new(UnixPty {
            master_fd: master,
            writer,
            child_pid: pid,
            closed: false,
        }))
    }
}
