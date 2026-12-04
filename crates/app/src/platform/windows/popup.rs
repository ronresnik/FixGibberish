//! The small floating suggestion bubble: a topmost `WS_EX_NOACTIVATE` popup
//! drawn with GDI, so clicking it never steals focus from the app you type in.

use std::cell::RefCell;
use std::ptr;
use std::sync::Arc;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING,
    DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    PS_SOLID, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, LoadCursorW, RegisterClassW, SetWindowPos,
    ShowWindow, CS_DROPSHADOW, HWND_TOPMOST, IDC_HAND, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::util::wide;
use crate::shared::{PopupAction, Rect, Shared};

const CLASS: &str = "FixGibberishPopup";
// Sizes in 96-dpi units, scaled per monitor.
const CLOSE_ZONE: f64 = 30.0;
const PAD: f64 = 14.0;
const MIN_W: f64 = 220.0;
const MAX_W: f64 = 560.0;

type ActionHandler = Box<dyn Fn(PopupAction)>;

struct State {
    on_action: Option<ActionHandler>,
    title: Vec<u16>,
    body: Vec<u16>,
    rtl: bool,
    dark: bool,
    scale: f64,
    small: HFONT,
    big: HFONT,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State {
        on_action: None,
        title: Vec::new(),
        body: Vec::new(),
        rtl: false,
        dark: false,
        scale: 1.0,
        small: ptr::null_mut(),
        big: ptr::null_mut(),
    }) };
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

fn apps_use_dark_theme() -> bool {
    let (k, v) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let mut value = 1u32;
    let mut size = 4u32;
    // SAFETY: out buffer is a u32 and size says so.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    rc == 0 && value == 0
}

fn font(px: i32, weight: i32) -> HFONT {
    let face = wide("Segoe UI");
    // SAFETY: valid face name.
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        )
    }
}

/// Measure single-line text in `font`.
unsafe fn measure(dc: HDC, font: HFONT, text: &mut [u16]) -> (i32, i32) {
    // SAFETY (caller): valid DC and font.
    unsafe {
        let old = SelectObject(dc, font);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        DrawTextW(dc, text.as_mut_ptr(), text.len() as i32, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        (r.right - r.left, r.bottom - r.top)
    }
}

/// Vertical layout shared by measuring and painting: (vertical padding, gap).
fn metrics(scale: f64) -> (i32, i32) {
    ((PAD * 0.75 * scale) as i32, (2.0 * scale) as i32)
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: valid window and out-pointer.
            unsafe { GetClientRect(hwnd, &mut rc) };
            STATE.with(|s| {
                let s = s.borrow();
                let close = (CLOSE_ZONE * s.scale) as i32;
                let action = if x >= rc.right - close { PopupAction::Dismiss } else { PopupAction::Accept };
                if let Some(cb) = s.on_action.as_ref() {
                    cb(action);
                }
            });
            0
        }
        WM_PAINT => {
            STATE.with(|s| {
                // SAFETY: standard BeginPaint/EndPaint pairing; every GDI
                // object we create is deleted before returning.
                unsafe { paint(hwnd, &mut s.borrow_mut()) }
            });
            0
        }
        // SAFETY: default handling for everything else.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn paint(hwnd: HWND, s: &mut State) {
    // SAFETY (caller): called from WM_PAINT for `hwnd`.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(hwnd, &mut rc);

        let (bg, border, primary, secondary) = if s.dark {
            (rgb(44, 44, 46), rgb(70, 70, 74), rgb(245, 245, 247), rgb(160, 160, 166))
        } else {
            (rgb(250, 250, 252), rgb(214, 214, 220), rgb(28, 28, 30), rgb(110, 110, 118))
        };
        let brush = CreateSolidBrush(bg);
        FillRect(dc, &rc, brush);
        let pen = CreatePen(PS_SOLID, 1, border);
        let (old_pen, old_brush) = (SelectObject(dc, pen), SelectObject(dc, brush));
        let radius = (16.0 * s.scale) as i32;
        RoundRect(dc, 0, 0, rc.right, rc.bottom, radius, radius);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
        DeleteObject(brush);

        SetBkMode(dc, TRANSPARENT as i32);
        let pad = (PAD * s.scale) as i32;
        let close = (CLOSE_ZONE * s.scale) as i32;
        let (vpad, gap) = metrics(s.scale);
        let (_, th) = measure(dc, s.small, &mut s.title);
        let dir = if s.rtl { DT_RIGHT | DT_RTLREADING } else { DT_LEFT };
        let flags = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;

        let old_font = SelectObject(dc, s.small);
        SetTextColor(dc, secondary);
        let mut r = RECT { left: pad, top: vpad, right: rc.right - close, bottom: vpad + th };
        DrawTextW(dc, s.title.as_mut_ptr(), s.title.len() as i32, &mut r, flags | DT_LEFT);
        let mut x = wide("✕");
        let mut r =
            RECT { left: rc.right - close - (4.0 * s.scale) as i32, top: 0, right: rc.right, bottom: rc.bottom };
        DrawTextW(dc, x.as_mut_ptr(), (x.len() - 1) as i32, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);

        SelectObject(dc, s.big);
        SetTextColor(dc, primary);
        let mut r = RECT { left: pad, top: vpad + th + gap, right: rc.right - close, bottom: rc.bottom - vpad };
        DrawTextW(dc, s.body.as_mut_ptr(), s.body.len() as i32, &mut r, flags | dir);
        SelectObject(dc, old_font);
        EndPaint(hwnd, &ps);
    }
}

pub struct Popup {
    hwnd: HWND,
    shared: Arc<Shared>,
}

impl Popup {
    pub fn new(shared: Arc<Shared>, on_action: impl Fn(PopupAction) + 'static) -> Self {
        STATE.with(|s| s.borrow_mut().on_action = Some(Box::new(on_action)));
        let class = wide(CLASS);
        // SAFETY: standard class registration and window creation on the UI
        // thread, which pumps messages via the tao event loop.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW {
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(popup_proc),
                hInstance: instance,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_HAND),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                300,
                56,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            // Rounded corners on Windows 11 (ignored on 10).
            let round: u32 = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(hwnd, 33, (&round as *const u32).cast(), 4);
            hwnd
        };
        Self { hwnd, shared }
    }

    /// Show the bubble near `anchor` (caret rect, screen pixels) or, if
    /// unknown, near the mouse pointer.
    pub fn show(&mut self, title: &str, body: &str, rtl: bool, anchor: Option<Rect>) {
        if self.hwnd.is_null() {
            return;
        }
        // Where are we going? Decide the monitor first, then scale for it.
        let (ax, ay, ah) = match anchor {
            Some(r) => (r.x as i32, r.y as i32, r.h as i32),
            None => {
                let mut p = POINT { x: 0, y: 0 };
                // SAFETY: valid out-pointer.
                unsafe { GetCursorPos(&mut p) };
                (p.x + 12, p.y, 20)
            }
        };
        // SAFETY: plain queries with valid out-pointers.
        let (work, scale) = unsafe {
            let mon = MonitorFromPoint(POINT { x: ax, y: ay }, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96u32, 96u32);
            GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            (mi.rcWork, dx.max(96) as f64 / 96.0)
        };

        let (w, h) = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.title = title.encode_utf16().collect();
            s.body = body.encode_utf16().collect();
            s.rtl = rtl;
            s.dark = apps_use_dark_theme();
            if s.scale != scale || s.small.is_null() {
                // SAFETY: deleting fonts we created (null is ignored).
                unsafe {
                    DeleteObject(s.small);
                    DeleteObject(s.big);
                }
                s.small = font((12.0 * scale) as i32, FW_NORMAL as i32);
                s.big = font((16.0 * scale) as i32, FW_SEMIBOLD as i32);
                s.scale = scale;
            }
            // SAFETY: screen DC acquired and released around measuring.
            unsafe {
                let dc = GetDC(self.hwnd);
                let (tw, th) = measure(dc, s.small, &mut s.title);
                let (bw, bh) = measure(dc, s.big, &mut s.body);
                ReleaseDC(self.hwnd, dc);
                let (vpad, gap) = metrics(scale);
                let w = (tw.max(bw) as f64 + (PAD * 2.0 + CLOSE_ZONE) * scale).clamp(MIN_W * scale, MAX_W * scale);
                (w as i32, vpad * 2 + th + gap + bh)
            }
        });

        let margin = (8.0 * scale) as i32;
        let mut x = ax - (PAD * scale) as i32;
        let mut y = ay + ah + margin;
        if y + h > work.bottom - 4 {
            y = ay - margin - h; // no room below: go above
        }
        x = x.clamp(work.left + 4, (work.right - w - 4).max(work.left + 4));
        y = y.clamp(work.top + 4, (work.bottom - h - 4).max(work.top + 4));

        // SAFETY: valid window handle.
        unsafe {
            SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            InvalidateRect(self.hwnd, ptr::null(), 1);
        }
        self.shared.set_popup_rect(Some(Rect { x: x as f64, y: y as f64, w: w as f64, h: h as f64 }));
    }

    pub fn hide(&mut self) {
        // SAFETY: valid (or null, ignored) window handle.
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        self.shared.set_popup_rect(None);
    }
}
