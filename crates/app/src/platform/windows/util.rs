//! Small helpers shared by the Windows modules.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// NUL-terminated UTF-16 for Win32 `W` functions.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// The foreground window with its thread and process ids.
pub fn foreground() -> Option<(HWND, u32, u32)> {
    // SAFETY: plain Win32 queries with valid out-pointers.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, &mut pid);
        (tid != 0).then_some((hwnd, tid, pid))
    }
}
