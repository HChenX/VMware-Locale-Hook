//! Deferred processing for controls created after their dialog is active.
//!
//! Several legacy pages are created lazily on a tab switch.  Those controls
//! never pass through the dialog activation walk, so schedule a one-shot
//! repair after CreateWindowExW returns (the HWND and its text are valid).

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;

static ORIGINAL_CREATE_WINDOW: AtomicUsize = AtomicUsize::new(0);

type CreateWindowExWFn = unsafe extern "system" fn(
    u32,
    *const u16,
    *const u16,
    u32,
    i32,
    i32,
    i32,
    i32,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> HWND;

pub unsafe fn install() -> usize {
    if ORIGINAL_CREATE_WINDOW.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    match MinHook::create_hook_api(
        "user32.dll",
        "CreateWindowExW",
        create_window_ex_w as *mut c_void,
    ) {
        Ok(original) => {
            ORIGINAL_CREATE_WINDOW.store(original as usize, Ordering::Relaxed);
            1
        }
        Err(_) => 0,
    }
}

unsafe extern "system" fn create_window_ex_w(
    ex_style: u32,
    class: *const u16,
    title: *const u16,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: *mut c_void,
    menu: *mut c_void,
    instance: *mut c_void,
    param: *mut c_void,
) -> HWND {
    let address = ORIGINAL_CREATE_WINDOW.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateWindowExWFn = std::mem::transmute(address);
    let window = original(
        ex_style, class, title, style, x, y, width, height, parent, menu, instance, param,
    );
    if !window.is_null() && !crate::dialogs::in_message_box() {
        let name = class_name(window);
        if name.eq_ignore_ascii_case("VMwareStaticLink")
            || name.eq_ignore_ascii_case("Static")
            || name.eq_ignore_ascii_case("Button")
            || name.eq_ignore_ascii_case("SysLink")
        {
            crate::layout::schedule_window(window);
        }
    }
    window
}

unsafe fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}
