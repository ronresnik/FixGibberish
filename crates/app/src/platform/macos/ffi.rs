//! Raw bindings to the few C APIs not covered by the crates we use.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::os::raw::c_ulong;

use core_foundation::array::CFArrayRef;
use core_foundation::base::CFTypeRef;
use core_foundation::dictionary::CFDictionaryRef;
use core_foundation::mach_port::CFMachPortRef;
use core_foundation::string::CFStringRef;

/// `kCGEventSourceStateHIDSystemState`
pub const HID_SYSTEM_STATE: i32 = 1;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    pub fn CGEventKeyboardGetUnicodeString(
        event: *const c_void,
        max_len: c_ulong,
        actual_len: *mut c_ulong,
        buf: *mut u16,
    );
    pub fn CGEventSourceFlagsState(state_id: i32) -> u64;
    pub fn CGPreflightListenEventAccess() -> bool;
    pub fn CGRequestListenEventAccess() -> bool;
    pub fn CGPreflightPostEventAccess() -> bool;
    pub fn CGRequestPostEventAccess() -> bool;
}

pub type AXUIElementRef = *const c_void;
pub const AX_VALUE_CGRECT: u32 = 3;
pub const AX_ERROR_SUCCESS: i32 = 0;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout_seconds: f32) -> i32;
    pub fn AXUIElementCopyAttributeValue(element: AXUIElementRef, attribute: CFStringRef, value: *mut CFTypeRef)
        -> i32;
    pub fn AXUIElementCopyParameterizedAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        parameter: CFTypeRef,
        result: *mut CFTypeRef,
    ) -> i32;
    pub fn AXValueGetValue(value: CFTypeRef, value_type: u32, out: *mut c_void) -> bool;
}

pub type TISInputSourceRef = *const c_void;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    pub fn TISCreateInputSourceList(properties: CFDictionaryRef, include_all_installed: bool) -> CFArrayRef;
    pub fn TISCopyCurrentKeyboardInputSource() -> TISInputSourceRef;
    pub fn TISGetInputSourceProperty(source: TISInputSourceRef, key: CFStringRef) -> *const c_void;
    pub fn TISSelectInputSource(source: TISInputSourceRef) -> i32;
    pub static kTISPropertyInputSourceCategory: CFStringRef;
    pub static kTISCategoryKeyboardInputSource: CFStringRef;
    pub static kTISPropertyInputSourceIsSelectCapable: CFStringRef;
    pub static kTISPropertyInputSourceLanguages: CFStringRef;
    pub static kTISPropertyInputSourceID: CFStringRef;
}

pub fn listen_access() -> bool {
    // SAFETY: no arguments, no preconditions.
    unsafe { CGPreflightListenEventAccess() }
}

pub fn post_access() -> bool {
    // SAFETY: no arguments, no preconditions.
    unsafe { CGPreflightPostEventAccess() || AXIsProcessTrusted() }
}
