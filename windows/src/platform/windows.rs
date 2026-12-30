//! Windows 11 native platform integrations:
//! - DWM dark titlebar, `#1a1c20` caption tint, border color, and native rounded corners
//! - `ReadDirectoryChangesW` debounced recursive directory watcher with overflow fallback
//! - Explorer reveal (`explorer /select,`), default app open, and Recycle Bin deletion

#![cfg(windows)]

use crate::core::theme::colors;
use crossbeam_channel::{bounded, Receiver};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, HANDLE, HWND, LPARAM, POINT, WAIT_EVENT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
    FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects, INFINITE,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, IsIconic, IsZoomed, LoadImageW, PostMessageW, SendMessageW,
    ShowWindowAsync, WindowFromPoint, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_SHARED, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_MAXIMIZE, SW_RESTORE, WM_CLOSE, WM_SETICON,
};

fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    (b << 16) | (g << 8) | r
}

/// Apply Windows 11 native dark mode, caption color (`#1a1c20`), border color (`#303339`),
/// and standard rounded corners to the GPUI window HWND.
pub fn apply_win11_window_chrome(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let dark = BOOL(1);
    let caption = rgb_to_colorref(colors::BAR);
    let border = rgb_to_colorref(colors::BORDER);
    let corner = DWMWCP_ROUND;

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption as *const _ as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            std::mem::size_of_val(&corner) as u32,
        );

        // Apply embedded Rio.ico (resource ID 1) to window titlebar, taskbar, and Alt-Tab switcher.
        if let Ok(hmod) = GetModuleHandleW(None) {
            let res_id = PCWSTR(std::ptr::without_provenance::<u16>(1));
            let big_w = GetSystemMetrics(SM_CXICON).max(32);
            let big_h = GetSystemMetrics(SM_CYICON).max(32);
            if let Ok(hicon_big) = LoadImageW(
                Some(hmod.into()),
                res_id,
                IMAGE_ICON,
                big_w,
                big_h,
                LR_SHARED,
            ) {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(hicon_big.0 as isize)),
                );
            }
            let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
            let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
            if let Ok(hicon_sm) =
                LoadImageW(Some(hmod.into()), res_id, IMAGE_ICON, sm_w, sm_h, LR_SHARED)
            {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(hicon_sm.0 as isize)),
                );
            }
        }
    }
}

/// Explicitly return Win32 keyboard focus to the GPUI parent HWND (e.g., when dismissing
/// or clicking away from a child WebView2 HWND into modals, explorer, editor, or terminal).
pub fn focus_win11_window(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = SetFocus(Some(hwnd));
    }
}

/// Returns whether the top-level Win32 window is currently maximized (`IsZoomed`).
pub fn is_win11_maximized(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe { IsZoomed(hwnd).as_bool() }
}

/// Returns whether the top-level Win32 window is currently minimized (`IsIconic`).
pub fn is_win11_minimized(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe { IsIconic(hwnd).as_bool() }
}

/// Toggle maximize/restore asynchronously via `ShowWindowAsync` so GPUI's `WndProc` is never
/// re-entered synchronously from inside a GPUI `.on_click` handler.
pub fn toggle_win11_maximize(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let cmd = if IsZoomed(hwnd).as_bool() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        let _ = ShowWindowAsync(hwnd, cmd);
    }
}

/// Request a clean native `WM_CLOSE` asynchronously (triggers `on_window_should_close`).
pub fn request_win11_close(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Returns whether the live OS cursor is currently over `hwnd_raw`.
/// Works around GPUI 0.3.0's `WM_MOUSELEAVE` resetting `window.is_window_hovered()` when the
/// pointer crosses from `HTCLIENT` into non-client caption controls (`HTMINBUTTON`/`HTMAXBUTTON`/
/// `HTCLOSE`), while still returning `false` as soon as the cursor leaves or is occluded.
pub fn is_cursor_over_win11_window(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            WindowFromPoint(pt) == hwnd
        } else {
            false
        }
    }
}

/// Runs a modal OLE drag of `paths` so they can be dropped onto the desktop or File Explorer.
/// Only copying is offered, so a drop never moves files out of the project.
/// Must run on the UI thread (GPUI initializes OLE there) and outside GPUI event dispatch.
pub fn start_shell_drag(hwnd_raw: isize, paths: &[PathBuf]) -> Result<(), String> {
    use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
    use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY};
    use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        BHID_DataObject, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
        SHParseDisplayName,
    };

    let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
    let result = (|| -> windows::core::Result<()> {
        for p in paths {
            let name = crate::core::path_util::shell_drag_path(p);
            let wide: Vec<u16> = name.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            unsafe {
                SHParseDisplayName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>, &mut pidl, 0, None)?
            };
            pidls.push(pidl);
        }
        let ids: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const ITEMIDLIST).collect();
        unsafe {
            let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&ids)?;
            let data: IDataObject = items.BindToHandler(None::<&IBindCtx>, &BHID_DataObject)?;
            // GPUI captured the mouse on button-down; the OLE drag loop needs it released.
            let _ = ReleaseCapture();
            SHDoDragDrop(
                Some(HWND(hwnd_raw as *mut c_void)),
                &data,
                None::<&IDropSource>,
                DROPEFFECT_COPY,
            )?;
        }
        Ok(())
    })();
    for p in pidls {
        unsafe { CoTaskMemFree(Some(p as *const c_void)) };
    }
    result.map_err(|e| e.message())
}

#[derive(Debug, Clone)]
pub enum FsWatchEvent {
    Paths(Vec<PathBuf>),
    FullRescan,
}

/// RAII Win32 HANDLE wrapper safe to share across threads (e.g. manual-reset Event handle).
struct SafeHandle(isize);

impl SafeHandle {
    fn new(handle: HANDLE) -> Self {
        Self(handle.0 as isize)
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }
}

impl Drop for SafeHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.0 as *mut c_void));
            }
        }
    }
}

pub struct DirectoryWatcher {
    stop: Arc<AtomicBool>,
    stop_event: Arc<SafeHandle>,
    pub rx: Receiver<FsWatchEvent>,
}

impl DirectoryWatcher {
    pub fn start(root: PathBuf) -> Option<Self> {
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        let dir_handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )
            .ok()?
        };
        let dir_safe = SafeHandle::new(dir_handle);

        let stop_ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()).ok()? };
        let stop_event = Arc::new(SafeHandle::new(stop_ev));

        let io_ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()).ok()? };
        let io_event = SafeHandle::new(io_ev);

        let (tx, rx) = bounded(64);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let stop_ev_bg = stop_event.clone();

        thread::spawn(move || {
            let mut buffer = vec![0u8; 64 * 1024];
            let filter = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_SIZE;
            let header_size = std::mem::size_of::<FILE_NOTIFY_INFORMATION>();
            let name_field_offset = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);

            while !stop_bg.load(Ordering::Acquire) {
                unsafe {
                    let _ = ResetEvent(io_event.raw());
                }
                let mut ov = OVERLAPPED {
                    hEvent: io_event.raw(),
                    ..Default::default()
                };

                let issued = unsafe {
                    ReadDirectoryChangesW(
                        dir_safe.raw(),
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as u32,
                        true,
                        filter,
                        None,
                        Some(&mut ov),
                        None,
                    )
                };
                if let Err(e) = issued {
                    if e.code() != ERROR_IO_PENDING.to_hresult() {
                        let _ = tx.try_send(FsWatchEvent::FullRescan);
                        break;
                    }
                }

                let handles = [stop_ev_bg.raw(), io_event.raw()];
                let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                if wait == WAIT_OBJECT_0 || stop_bg.load(Ordering::Acquire) {
                    // Cancel pending overlapped I/O on the sole owning thread and wait for the
                    // kernel to stop referencing `ov` and `buffer` before unwinding the stack.
                    unsafe {
                        let _ = CancelIoEx(dir_safe.raw(), Some(&ov));
                        let mut dummy = 0u32;
                        let _ = GetOverlappedResult(dir_safe.raw(), &ov, &mut dummy, true);
                    }
                    break;
                }
                if wait != WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                    unsafe {
                        let _ = CancelIoEx(dir_safe.raw(), Some(&ov));
                        let mut dummy = 0u32;
                        let _ = GetOverlappedResult(dir_safe.raw(), &ov, &mut dummy, true);
                    }
                    break;
                }

                let mut bytes_returned = 0u32;
                let ok =
                    unsafe { GetOverlappedResult(dir_safe.raw(), &ov, &mut bytes_returned, false) };
                if ok.is_err() {
                    let _ = tx.try_send(FsWatchEvent::FullRescan);
                    break;
                }
                if bytes_returned == 0 {
                    // Kernel notification buffer overflow: signal full rescan.
                    let _ = tx.try_send(FsWatchEvent::FullRescan);
                    continue;
                }

                let total = (bytes_returned as usize).min(buffer.len());
                let mut changed = Vec::new();
                let mut offset = 0usize;
                while offset + header_size <= total {
                    let info = unsafe {
                        &*(buffer.as_ptr().add(offset) as *const FILE_NOTIFY_INFORMATION)
                    };
                    let name_bytes = info.FileNameLength as usize;
                    if offset + name_field_offset + name_bytes > total {
                        break;
                    }
                    let name_len = name_bytes / 2;
                    let name_slice =
                        unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), name_len) };
                    let rel = String::from_utf16_lossy(name_slice);
                    changed.push(root.join(rel));
                    let next = info.NextEntryOffset as usize;
                    if next == 0 || offset.saturating_add(next) <= offset {
                        break;
                    }
                    offset += next;
                }
                if !changed.is_empty() {
                    let _ = tx.try_send(FsWatchEvent::Paths(changed));
                }
            }
            // `dir_safe`, `io_event`, and `stop_ev_bg` close cleanly via Drop on worker exit.
        });

        Some(Self {
            stop,
            stop_event,
            rx,
        })
    }
}

impl Drop for DirectoryWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        unsafe {
            let _ = SetEvent(self.stop_event.raw());
        }
    }
}

pub fn reveal_in_file_manager(path: &Path) {
    let arg = format!("/select,{}", path.display());
    let _ = Command::new("explorer.exe").arg(arg).spawn();
}

pub fn open_with_default_app(path: &Path) -> Result<(), String> {
    #[cfg(feature = "ui")]
    {
        open::that_detached(path).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "ui"))]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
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
