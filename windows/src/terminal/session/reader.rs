//! Shared PTY output reader loop coordinating `TermEngine` parsing, immediate DSR/DA1/OSC
//! write-back replies, and synchronized-update (`CSI ? 2026 h`) state tracking.

use super::{RioTermListener, TermEngine};
use parking_lot::Mutex;
use std::fs::File;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

pub(super) fn spawn_pty_reader_thread(
    mut reader: File,
    writer_bg: Arc<Mutex<Option<File>>>,
    engine: Arc<Mutex<TermEngine>>,
    listener: RioTermListener,
    exited: Arc<AtomicBool>,
) {
    let _ = thread::Builder::new()
        .name("rio-pty-reader".into())
        .spawn(move || {
            let mut buf = [0u8; 8192];
            let mut parser = alacritty_terminal::vte::Parser::new();
            let mut reports = super::directory::DirectoryReports::default();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        parser.advance(&mut reports, &buf[..n]);
                        if let Some(path) = reports.0.take() {
                            *listener.directory.lock() = Some(path);
                        }
                        let (rendered, pending_sync) =
                            engine.lock().advance_bytes(&buf[..n], Instant::now());
                        listener.sync_pending.store(pending_sync, Ordering::Release);

                        // Flush terminal DSR/DA1/OSC responses immediately on the reader thread.
                        let pending_reply = {
                            let mut wb = listener.write_back.lock();
                            if wb.is_empty() {
                                None
                            } else {
                                Some(std::mem::take(&mut *wb))
                            }
                        };
                        if let Some(reply) = pending_reply {
                            if let Some(ref mut w) = *writer_bg.lock() {
                                let _ = w.write_all(&reply);
                                let _ = w.flush();
                            }
                        }
                        if rendered {
                            listener.dirty.store(true, Ordering::Release);
                        }
                    }
                }
            }
            // Flush any unfinished synchronized update before marking the shell exited.
            engine.lock().stop_sync_if_pending();
            listener.sync_pending.store(false, Ordering::Release);
            exited.store(true, Ordering::Release);
            listener.dirty.store(true, Ordering::Release);
        });
}
