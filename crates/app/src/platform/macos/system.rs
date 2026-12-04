//! Permissions, login item, single instance, caret position, misc.
#![allow(unused_unsafe)]

use std::ffi::c_void;
use std::process::Command as Process;

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::string::CFString;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSBundle;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use super::ffi::{self, *};
use crate::command::Command;
use crate::shared::Rect;

pub fn can_monitor() -> bool {
    ffi::listen_access()
}

pub fn can_inject() -> bool {
    ffi::post_access()
}

/// Show the system permission prompts for whatever is still missing.
pub fn request_permissions() {
    // SAFETY: no preconditions; each shows a system prompt at most once.
    unsafe {
        if !CGPreflightListenEventAccess() {
            CGRequestListenEventAccess();
        }
        if !CGPreflightPostEventAccess() {
            CGRequestPostEventAccess();
        }
    }
}

pub fn open_permission_settings() {
    let pane = if !can_inject() { "Privacy_Accessibility" } else { "Privacy_ListenEvent" };
    open_url(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"));
}

pub fn open_url(url: &str) {
    let _ = Process::new("/usr/bin/open").arg(url).spawn();
}

/// PID of the frontmost app. Main thread.
pub fn frontmost_pid() -> Option<i32> {
    unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }.map(|a| unsafe { a.processIdentifier() })
}

// ----- login item ------------------------------------------------------------

fn is_app_bundle() -> bool {
    let bundle = unsafe { NSBundle::mainBundle() };
    unsafe { bundle.bundleIdentifier() }.is_some() && unsafe { bundle.bundlePath() }.to_string().ends_with(".app")
}

pub fn login_item_supported() -> bool {
    is_app_bundle()
}

pub fn login_item_enabled() -> bool {
    is_app_bundle() && unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled
}

pub fn set_login_item(enable: bool) -> Result<(), String> {
    if !is_app_bundle() {
        return Err("Only available when running GibberishFix.app".into());
    }
    let service = unsafe { SMAppService::mainAppService() };
    let result = unsafe {
        if enable {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    result.map_err(|e| e.localizedDescription().to_string())
}

// ----- single instance & external commands ----------------------------------

/// Take an exclusive lock for the lifetime of the process.
pub fn claim_single_instance() -> bool {
    use std::os::fd::AsRawFd;
    let Some(dir) = dirs::config_dir().map(|d| d.join(crate::config::APP_NAME)) else {
        return true;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return true;
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock")) else {
        return true;
    };
    // SAFETY: valid fd; LOCK_NB makes this non-blocking.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if locked {
        // Keep the fd (and so the lock) until the process exits.
        std::mem::forget(file);
    }
    locked
}

/// Deliver a command to the running app via its URL scheme.
pub fn send_to_running_app(cmd: Command) -> Result<(), String> {
    let status =
        Process::new("/usr/bin/open").args(["-g", &cmd.url()]).status().map_err(|e| format!("cannot run open: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("GibberishFix.app is not installed (the gibberishfix:// URL is not registered)".into())
    }
}

/// On macOS commands arrive as `gibberishfix://` URLs through the event loop.
pub fn start_command_listener(_on_command: Box<dyn Fn(Command) + Send + Sync>) {}

pub fn attach_console() {}

// ----- caret position (Accessibility) ----------------------------------------

/// The text caret's rectangle in the focused app, if the app exposes it.
pub fn caret_rect() -> Option<Rect> {
    if !can_inject() {
        return None;
    }
    // SAFETY: AX calls with valid CF objects; every Copy/Create result is
    // owned by a CFType wrapper and released on drop. A short messaging
    // timeout keeps a hung app from blocking our UI thread.
    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return None;
        }
        let system = CFType::wrap_under_create_rule(system as CFTypeRef);
        AXUIElementSetMessagingTimeout(system.as_CFTypeRef() as _, 0.08);

        let focused = copy_attr(system.as_CFTypeRef(), "AXFocusedUIElement")?;
        AXUIElementSetMessagingTimeout(focused.as_CFTypeRef() as _, 0.08);
        let range = copy_attr(focused.as_CFTypeRef(), "AXSelectedTextRange")?;

        let mut out: CFTypeRef = std::ptr::null();
        let attr = CFString::from_static_string("AXBoundsForRange");
        let err = AXUIElementCopyParameterizedAttributeValue(
            focused.as_CFTypeRef() as _,
            attr.as_concrete_TypeRef(),
            range.as_CFTypeRef(),
            &mut out,
        );
        if err != AX_ERROR_SUCCESS || out.is_null() {
            return None;
        }
        let bounds = CFType::wrap_under_create_rule(out);
        let mut r = [0f64; 4]; // CGRect: x, y, w, h
        if !AXValueGetValue(bounds.as_CFTypeRef(), AX_VALUE_CGRECT, r.as_mut_ptr() as *mut c_void) {
            return None;
        }
        let [x, y, w, h] = r;
        // Some apps answer with garbage (0,0 or zero height).
        if !(x.is_finite() && y.is_finite() && h.is_finite()) || h <= 0.0 || (x == 0.0 && y == 0.0) {
            return None;
        }
        Some(Rect { x, y, w: w.max(1.0), h })
    }
}

unsafe fn copy_attr(element: CFTypeRef, name: &'static str) -> Option<CFType> {
    let mut out: CFTypeRef = std::ptr::null();
    let attr = CFString::from_static_string(name);
    // SAFETY: caller passes a live AXUIElement.
    let err = unsafe { AXUIElementCopyAttributeValue(element as _, attr.as_concrete_TypeRef(), &mut out) };
    (err == AX_ERROR_SUCCESS && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
}
