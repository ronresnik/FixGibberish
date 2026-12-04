//! Permissions (none needed on Windows), autostart, single instance, the
//! local command channel and caret lookup.
//!
//! Commands from `gibberishfix send …` / `gibberishfix://…` travel over
//! `WM_COPYDATA` to a message-only window: local to the desktop session, no
//! sockets, and Windows' UIPI blocks lower-integrity senders.

use std::ptr;
use std::sync::OnceLock;
use std::thread;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW, GetGUIThreadInfo, GetMessageW, RegisterClassW,
    SendMessageTimeoutW, TranslateMessage, GUITHREADINFO, HWND_MESSAGE, MSG, SMTO_ABORTIFHUNG, WM_COPYDATA, WNDCLASSW,
};

use super::util::{foreground, wide};
use crate::command::{Command, URL_SCHEME};
use crate::config::APP_NAME;
use crate::shared::Rect;

const IPC_CLASS: &str = "GibberishFixCommandWindow";
/// `COPYDATASTRUCT::dwData` tag for our messages.
const IPC_MAGIC: usize = 0x4C46_4344; // "LFCD"
const IPC_MAX_LEN: usize = 64;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

// ----- permissions -----------------------------------------------------------

pub fn can_monitor() -> bool {
    true
}

pub fn can_inject() -> bool {
    true
}

pub fn request_permissions() {}

pub fn open_permission_settings() {}

pub fn frontmost_pid() -> Option<i32> {
    foreground().map(|f| f.2 as i32)
}

// ----- registry helpers --------------------------------------------------------

fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.display().to_string())
}

fn reg_get(subkey: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(subkey), wide(value));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer and size describe the same allocation.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    buf.truncate((size as usize / 2).saturating_sub(1));
    Some(String::from_utf16_lossy(&buf))
}

fn reg_set(subkey: &str, value: Option<&str>, data: &str) -> Result<(), String> {
    let k = wide(subkey);
    let v = value.map(wide);
    let d = wide(data);
    // SAFETY: valid NUL-terminated strings; size includes the terminator.
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
            REG_SZ,
            d.as_ptr().cast(),
            (d.len() * 2) as u32,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("registry write failed ({rc})"))
    }
}

// ----- launch at login (HKCU Run key) ------------------------------------------

pub fn login_item_supported() -> bool {
    true
}

pub fn login_item_enabled() -> bool {
    reg_get(RUN_KEY, APP_NAME).is_some()
}

pub fn set_login_item(enable: bool) -> Result<(), String> {
    if enable {
        let exe = exe_path().ok_or("cannot locate the executable")?;
        reg_set(RUN_KEY, Some(APP_NAME), &format!("\"{exe}\""))
    } else {
        let (k, v) = (wide(RUN_KEY), wide(APP_NAME));
        // SAFETY: valid NUL-terminated strings.
        let rc = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr()) };
        if rc == 0 || rc == 2 {
            Ok(()) // deleted, or was not there
        } else {
            Err(format!("registry delete failed ({rc})"))
        }
    }
}

/// Register `gibberishfix://` for the current user so Raycast-style launchers,
/// PowerToys Run, AutoHotkey, Stream Deck or a browser link can trigger us.
fn register_url_scheme() {
    let Some(exe) = exe_path() else { return };
    let base = format!(r"Software\Classes\{URL_SCHEME}");
    let _ = reg_set(&base, None, &format!("URL:{APP_NAME}"));
    let _ = reg_set(&base, Some("URL Protocol"), "");
    let _ = reg_set(&format!(r"{base}\shell\open\command"), None, &format!("\"{exe}\" \"%1\""));
}

// ----- single instance & commands -------------------------------------------

pub fn claim_single_instance() -> bool {
    let name = wide(format!(r"Local\{APP_NAME}-SingleInstance"));
    // SAFETY: valid name; the handle is intentionally kept for the process
    // lifetime (the OS frees it on exit).
    unsafe {
        let h = CreateMutexW(ptr::null(), 0, name.as_ptr());
        !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn send_to_running_app(cmd: Command) -> Result<(), String> {
    let class = wide(IPC_CLASS);
    let name = cmd.name();
    // SAFETY: valid strings; the COPYDATASTRUCT outlives the synchronous call.
    unsafe {
        let hwnd = FindWindowExW(HWND_MESSAGE, ptr::null_mut(), class.as_ptr(), ptr::null());
        if hwnd.is_null() {
            return Err(format!("{APP_NAME} is not running"));
        }
        let cds = COPYDATASTRUCT { dwData: IPC_MAGIC, cbData: name.len() as u32, lpData: name.as_ptr() as *mut _ };
        let mut result = 0usize;
        let ok =
            SendMessageTimeoutW(hwnd, WM_COPYDATA, 0, &cds as *const _ as LPARAM, SMTO_ABORTIFHUNG, 2000, &mut result);
        if ok == 0 || result == 0 {
            return Err(format!("{APP_NAME} did not accept the command"));
        }
    }
    Ok(())
}

type CommandHandler = Box<dyn Fn(Command) + Send + Sync>;
static ON_COMMAND: OnceLock<CommandHandler> = OnceLock::new();

unsafe extern "system" fn ipc_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA && lparam != 0 {
        // SAFETY: for WM_COPYDATA, lparam points to a COPYDATASTRUCT that is
        // valid for the duration of this call. We validate before reading.
        let cds = unsafe { &*(lparam as *const COPYDATASTRUCT) };
        let len = cds.cbData as usize;
        if cds.dwData != IPC_MAGIC || len == 0 || len > IPC_MAX_LEN || cds.lpData.is_null() {
            return 0;
        }
        let bytes = unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, len) };
        let cmd = std::str::from_utf8(bytes).ok().and_then(Command::from_name);
        return match (cmd, ON_COMMAND.get()) {
            (Some(cmd), Some(handler)) => {
                handler(cmd);
                1
            }
            _ => 0,
        };
    }
    // SAFETY: default handling for everything else.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn start_command_listener(on_command: CommandHandler) {
    if ON_COMMAND.set(on_command).is_err() {
        return;
    }
    register_url_scheme();
    let spawned = thread::Builder::new().name("lf-ipc".into()).spawn(|| {
        let class = wide(IPC_CLASS);
        // SAFETY: standard window-class registration and message loop on the
        // thread that owns the window.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(ipc_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if hwnd.is_null() {
                eprintln!("{APP_NAME}: cannot create the command window");
                return;
            }
            super::clipboard::set_owner(hwnd);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("{APP_NAME}: cannot start the command listener: {e}");
    }
}

/// Release builds use the GUI subsystem; reconnect to the parent console so
/// CLI output is visible.
pub fn attach_console() {
    // SAFETY: harmless if there is no parent console.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

// ----- caret position --------------------------------------------------------

/// The system caret's rectangle (screen pixels), for apps that use one.
pub fn caret_rect() -> Option<Rect> {
    let (_, tid, _) = foreground()?;
    // SAFETY: cbSize is set; out-pointers are valid.
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(tid, &mut info) == 0 || info.hwndCaret.is_null() {
            return None;
        }
        let r = info.rcCaret;
        if r.right <= r.left && r.bottom <= r.top {
            return None;
        }
        let mut p = POINT { x: r.left, y: r.top };
        if ClientToScreen(info.hwndCaret, &mut p) == 0 {
            return None;
        }
        Some(Rect {
            x: p.x as f64,
            y: p.y as f64,
            w: (r.right - r.left).max(1) as f64,
            h: (r.bottom - r.top).max(1) as f64,
        })
    }
}
