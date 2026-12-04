//! Switch the foreground window's keyboard layout.

use std::ptr;

use gibberishfix_core::Layout;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_INPUTLANGCHANGEREQUEST};

use super::util::foreground;

const LANG_ENGLISH: usize = 0x09;
const LANG_HEBREW: usize = 0x0D;
const LANG_RUSSIAN: usize = 0x19;
const EN_US: usize = 0x0409;

fn lang_id(hkl: HKL) -> usize {
    hkl as usize & 0xFFFF
}

fn matches(hkl: HKL, layout: Layout) -> bool {
    let primary = lang_id(hkl) & 0x3FF;
    match layout {
        Layout::English => primary == LANG_ENGLISH,
        Layout::Hebrew => primary == LANG_HEBREW,
        Layout::Russian => primary == LANG_RUSSIAN,
    }
}

pub fn select_layout(layout: Layout) -> Result<(), String> {
    let Some((hwnd, tid, _)) = foreground() else {
        return Ok(());
    };
    // SAFETY: plain queries with correctly sized buffers.
    let installed: Vec<HKL> = unsafe {
        if matches(GetKeyboardLayout(tid), layout) {
            return Ok(());
        }
        let n = GetKeyboardLayoutList(0, ptr::null_mut());
        let mut list = vec![ptr::null_mut(); n.max(0) as usize];
        let n = GetKeyboardLayoutList(list.len() as i32, list.as_mut_ptr());
        list.truncate(n.max(0) as usize);
        list
    };
    let best = installed
        .iter()
        .copied()
        .filter(|&h| matches(h, layout))
        // Prefer English (US) among the English variants.
        .max_by_key(|&h| lang_id(h) == EN_US);
    let Some(hkl) = best else {
        return Err(format!(
            "Add the {layout} keyboard in Settings → Time & language → Language & region to switch automatically"
        ));
    };
    // SAFETY: posting a standard message to a window handle.
    unsafe { PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0, hkl as isize) };
    Ok(())
}
