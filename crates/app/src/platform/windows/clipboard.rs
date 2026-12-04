//! Win32 clipboard with save/restore of every memory-backed format, so a
//! temporary swap is invisible to the user. Our temporary text is excluded
//! from Clipboard History, cloud sync and clipboard managers.

use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

use super::util::wide;

const CF_UNICODETEXT: u32 = 13;

/// Owner window for clipboard writes (the command-listener window).
static OWNER: AtomicIsize = AtomicIsize::new(0);

pub(super) fn set_owner(hwnd: HWND) {
    OWNER.store(hwnd as isize, Ordering::SeqCst);
}

pub struct Snapshot(Vec<(u32, Vec<u8>)>);

/// Formats whose handle is *not* an HGLOBAL (GDI objects, metafiles, owner
/// display, private ranges). Bitmaps survive anyway via CF_DIB / CF_DIBV5.
fn is_memory_format(fmt: u32) -> bool {
    !matches!(fmt, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E | 0x200..=0x3FF)
}

/// RAII open clipboard; retries briefly because other apps hold it open.
struct Open;

impl Open {
    fn new() -> Option<Self> {
        let owner = OWNER.load(Ordering::SeqCst) as HWND;
        for _ in 0..40 {
            // SAFETY: owner is our window or null.
            if unsafe { OpenClipboard(owner) } != 0 {
                return Some(Open);
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        unsafe { CloseClipboard() };
    }
}

pub fn change_count() -> u64 {
    // SAFETY: trivial query.
    unsafe { GetClipboardSequenceNumber() as u64 }
}

/// Copy the bytes behind an HGLOBAL.
unsafe fn read_global(h: HANDLE) -> Option<Vec<u8>> {
    if h.is_null() {
        return None;
    }
    // SAFETY (caller): `h` is an HGLOBAL owned by the open clipboard.
    unsafe {
        let size = GlobalSize(h);
        let p = GlobalLock(h) as *const u8;
        if p.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(p, size).to_vec();
        GlobalUnlock(h);
        Some(bytes)
    }
}

/// Put bytes on the (open, emptied) clipboard under `fmt`.
unsafe fn write_global(fmt: u32, bytes: &[u8]) -> bool {
    // SAFETY (caller): the clipboard is open and owned by us.
    unsafe {
        let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        GlobalUnlock(h);
        if SetClipboardData(fmt, h).is_null() {
            GlobalFree(h); // ownership not transferred
            return false;
        }
        true
    }
}

pub fn snapshot() -> Snapshot {
    let mut items = Vec::new();
    let Some(_open) = Open::new() else {
        return Snapshot(items);
    };
    let mut fmt = 0u32;
    loop {
        // SAFETY: the clipboard is open.
        fmt = unsafe { EnumClipboardFormats(fmt) };
        if fmt == 0 {
            break;
        }
        if is_memory_format(fmt) {
            // SAFETY: the clipboard is open; the handle stays owned by it.
            if let Some(bytes) = unsafe { read_global(GetClipboardData(fmt)) } {
                items.push((fmt, bytes));
            }
        }
    }
    Snapshot(items)
}

pub fn restore(s: Snapshot) {
    let Some(_open) = Open::new() else { return };
    // SAFETY: the clipboard is open.
    unsafe {
        EmptyClipboard();
        for (fmt, bytes) in &s.0 {
            write_global(*fmt, bytes);
        }
    }
}

/// Replace the clipboard with `text`; returns the new sequence number.
pub fn set_text(text: &str) -> u64 {
    {
        let Some(_open) = Open::new() else {
            return change_count();
        };
        let utf16: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let zero = 0u32.to_le_bytes();
        // SAFETY: the clipboard is open.
        unsafe {
            EmptyClipboard();
            write_global(CF_UNICODETEXT, &utf16);
            // Keep the temporary text out of history / cloud / managers.
            for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
                write_global(RegisterClipboardFormatW(wide(name).as_ptr()), &zero);
            }
            write_global(
                RegisterClipboardFormatW(wide("ExcludeClipboardContentFromMonitorProcessing").as_ptr()),
                &zero,
            );
        }
    }
    change_count()
}

pub fn get_text() -> Option<String> {
    let _open = Open::new()?;
    // SAFETY: the clipboard is open.
    let bytes = unsafe { read_global(GetClipboardData(CF_UNICODETEXT)) }?;
    let units: Vec<u16> =
        bytes.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}
