//! Layout repair for fixed-width legacy controls.
//!
//! Text written through resource strings or dialog templates arrives without
//! any layout pass.  We measure the translated text with the actual CJK font
//! and expand the control inside its parent.  Nothing is resized from inside a
//! hook callback: callers arm a one-shot timer so the dialog has finished its
//! own initialisation first.

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    DrawTextW, GetDC, GetTextExtentPoint32W, MapWindowPoints, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetClientRect, GetParent, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, KillTimer, SendMessageW, SetTimer, SetWindowLongW, SetWindowPos, GWL_STYLE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, WM_GETFONT,
};

const TIMER_ID: usize = 0x4C48;
const TIMER_DELAY_MS: u32 = 80;

const BS_TYPEMASK: i32 = 0xF;
const SS_TYPEMASK: i32 = 0x1F;
const SS_SIMPLE: i32 = 0x0B;
const DT_CALCRECT: u32 = 0x400;
const DT_WORDBREAK: u32 = 0x10;
const BS_GROUPBOX: i32 = 0x7;
const BS_RADIOBUTTON: i32 = 0x4;
const BS_AUTORADIOBUTTON: i32 = 0x9;
const BS_CHECKBOX: i32 = 0x2;
const BS_AUTOCHECKBOX: i32 = 0x3;
const BS_3STATE: i32 = 0x5;
const BS_AUTO3STATE: i32 = 0x6;

/// Schedule a deferred, one-shot repair for a dialog.  Re-arming with the same
/// timer id coalesces page switches and text updates.
pub unsafe fn schedule(dialog: HWND) {
    if !dialog.is_null() && !crate::dialogs::in_message_box() {
        SetTimer(dialog, TIMER_ID, TIMER_DELAY_MS, Some(timer_dialog));
    }
}

/// Schedule a deferred repair for one control whose text just changed.
pub unsafe fn schedule_window(window: HWND) {
    if !window.is_null() && !crate::dialogs::in_message_box() {
        SetTimer(window, TIMER_ID, TIMER_DELAY_MS, Some(timer_control));
    }
}

unsafe extern "system" fn timer_dialog(dialog: HWND, _: u32, _: usize, _: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        KillTimer(dialog, TIMER_ID);
        // Font fallback plus a per-control width/height repair.  The CBT hook
        // itself never touches geometry, so comctl32 has finished activation.
        crate::font_fallback::apply_dialog(dialog);
    }));
}

unsafe extern "system" fn timer_control(window: HWND, _: u32, _: usize, _: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        KillTimer(window, TIMER_ID);
        crate::font_fallback::apply_to_window(window);
        fit_control(window);
    }));
}

pub unsafe fn fit_control(window: HWND) {
    if window.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    if windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) == 0 {
        return;
    }
    let mut class_buffer = [0u16; 64];
    let class_length = GetClassNameW(window, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
    let class = String::from_utf16_lossy(&class_buffer[..class_length.max(0) as usize]);
    let lower = class.to_ascii_lowercase();
    if lower != "static"
        && lower != "button"
        && lower != "syslink"
        && lower != "vmwarestaticlink"
    {
        return;
    }
    let style = GetWindowLongW(window, GWL_STYLE);
    if lower == "button" && style & BS_TYPEMASK == BS_GROUPBOX {
        return;
    }
    let length = GetWindowTextLengthW(window);
    if length <= 0 || length > 4096 {
        return;
    }
    let mut text = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
    if copied <= 0 {
        return;
    }
    let text = &text[..copied as usize];
    if !contains_cjk(text) {
        return;
    }
    let font = SendMessageW(window, WM_GETFONT, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    if font.is_null() {
        return;
    }
    let dc = GetDC(window);
    if dc.is_null() {
        return;
    }
    let previous = SelectObject(dc, font);
    let mut size: SIZE = std::mem::zeroed();
    let measured = GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    SelectObject(dc, previous);
    ReleaseDC(window, dc);
    if measured == 0 || size.cx <= 0 {
        return;
    }
    let mut current: RECT = std::mem::zeroed();
    if GetWindowRect(window, &mut current) == 0 {
        return;
    }
    let width = current.right - current.left;
    let height = current.bottom - current.top;
    if width <= 0 || height <= 0 {
        return;
    }
    let padding = margin_for(window, &lower, style);
    let desired = size.cx + padding;
    let parent = GetParent(window);
    if parent.is_null() {
        return;
    }
    let mut origin = POINT {
        x: current.left,
        y: current.top,
    };
    MapWindowPoints(std::ptr::null_mut(), parent, &mut origin, 1);
    let mut client: RECT = std::mem::zeroed();
    if GetClientRect(parent, &mut client) == 0 {
        return;
    }
    let available = (client.right - origin.x - 8).max(0);

    // VMwareStaticLink wraps text internally but keeps the dialog-template
    // height, so a translated paragraph is clipped vertically.  Grow the
    // control to the wrapped height at its existing width.
    if lower == "vmwarestaticlink" && width > 40 {
        let target_width = width.min(available.max(width));
        if let Some(wrapped) = wrapped_height(window, font, text, target_width) {
            if wrapped > height + 2 {
                SetWindowPos(
                    window,
                    std::ptr::null_mut(),
                    0,
                    0,
                    target_width,
                    wrapped,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }
        }
    }

    // Static labels are the main source of clipped translations: they either
    // use SS_SIMPLE (never wraps) or are wider than the page.  Switch them to
    // SS_LEFT and grow vertically whenever wrapping is needed.
    if lower == "static" && available > 40 && (desired > available + 4 || width > available + 4) {
        let target_width = available.min(width.max(desired));
        if let Some(wrapped) = wrapped_height(window, font, text, target_width) {
            let new_height = wrapped.max(height);
            if (style & SS_TYPEMASK) == SS_SIMPLE
                || new_height > height + 2
                || target_width < width - 4
            {
                SetWindowLongW(window, GWL_STYLE, style & !SS_TYPEMASK);
                SetWindowPos(
                    window,
                    std::ptr::null_mut(),
                    0,
                    0,
                    target_width,
                    new_height,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }
        }
    }

    if desired <= width + 4 {
        return;
    }
    // Right-aligned controls (wizard/button rows) must grow to the left.
    let right_gap = client.right - (origin.x + width);
    let left_limit = origin.x + width - 4;
    if right_gap >= 0 && right_gap < 16 && left_limit > width + 4 {
        let target = desired.min(left_limit).max(width + 4);
        if target > width + 4 {
            let new_x = origin.x + width - target;
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                new_x,
                origin.y,
                target,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        return;
    }
    if available <= width + 4 {
        return;
    }
    let target = desired.min(available).max(width + 4);
    SetWindowPos(
        window,
        std::ptr::null_mut(),
        0,
        0,
        target,
        height,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
}

unsafe fn wrapped_height(
    window: HWND,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
    text: &[u16],
    width: i32,
) -> Option<i32> {
    let dc = GetDC(window);
    if dc.is_null() {
        return None;
    }
    let previous = SelectObject(dc, font);
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: 0,
    };
    let height = DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut rect,
        DT_CALCRECT | DT_WORDBREAK,
    );
    SelectObject(dc, previous);
    ReleaseDC(window, dc);
    if height > 0 {
        Some(height + 4)
    } else {
        None
    }
}

fn margin_for(window: HWND, class: &str, style: i32) -> i32 {
    if class == "button" {
        let kind = style & BS_TYPEMASK;
        return match kind {
            BS_RADIOBUTTON | BS_AUTORADIOBUTTON | BS_CHECKBOX | BS_AUTOCHECKBOX | BS_3STATE
            | BS_AUTO3STATE => 28,
            _ => 24,
        };
    }
    if class == "static" {
        return 6;
    }
    let _ = window;
    8
}

fn contains_cjk(text: &[u16]) -> bool {
    text.iter().any(|value| {
        matches!(
            *value,
            0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )
    })
}
