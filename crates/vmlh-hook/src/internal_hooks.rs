//! Minimal win32u observation layer.
//!
//! VMware property-sheet/ATL/XUI paths can call win32u directly and bypass the
//! exported user32 window lifecycle functions.  We only observe a small,
//! name-resolved whitelist of win32u exports; if anything is missing or fails
//! to hook, the public-API path remains in use.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Foundation::HWND;

type NtUserShowWindowFn = unsafe extern "system" fn(HWND, i32) -> i32;
type NtUserSetWindowPosFn = unsafe extern "system" fn(HWND, HWND, i32, i32, i32, i32, u32) -> i32;
type NtUserMoveWindowFn = unsafe extern "system" fn(HWND, i32, i32, i32, i32, i32) -> i32;

static ORIGINAL_SHOW_WINDOW: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_WINDOW_POS: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_MOVE_WINDOW: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    if let Ok(original) = MinHook::create_hook_api(
        "win32u.dll",
        "NtUserShowWindow",
        nt_user_show_window as *mut c_void,
    ) {
        ORIGINAL_SHOW_WINDOW.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    if let Ok(original) = MinHook::create_hook_api(
        "win32u.dll",
        "NtUserSetWindowPos",
        nt_user_set_window_pos as *mut c_void,
    ) {
        ORIGINAL_SET_WINDOW_POS.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    if let Ok(original) = MinHook::create_hook_api(
        "win32u.dll",
        "NtUserMoveWindow",
        nt_user_move_window as *mut c_void,
    ) {
        ORIGINAL_MOVE_WINDOW.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    installed
}

unsafe extern "system" fn nt_user_show_window(window: HWND, command: i32) -> i32 {
    let address = ORIGINAL_SHOW_WINDOW.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: NtUserShowWindowFn = std::mem::transmute(address);
    let result = original(window, command);
    // NtUserShowWindow returns the previous visibility, not success; a newly
    // shown dialog reports zero and must still be discovered.
    if command != 0 {
        let _ = std::panic::catch_unwind(|| unsafe {
            crate::window_registry::discover_show(window);
        });
    }
    result
}

unsafe extern "system" fn nt_user_set_window_pos(
    window: HWND,
    insert_after: HWND,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
    flags: u32,
) -> i32 {
    let address = ORIGINAL_SET_WINDOW_POS.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: NtUserSetWindowPosFn = std::mem::transmute(address);
    let result = original(window, insert_after, x, y, cx, cy, flags);
    if result != 0 {
        let _ = std::panic::catch_unwind(|| unsafe {
            crate::window_registry::discover_geometry(window);
        });
    }
    result
}

unsafe extern "system" fn nt_user_move_window(
    window: HWND,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    repaint: i32,
) -> i32 {
    let address = ORIGINAL_MOVE_WINDOW.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: NtUserMoveWindowFn = std::mem::transmute(address);
    let result = original(window, x, y, width, height, repaint);
    if result != 0 {
        let _ = std::panic::catch_unwind(|| unsafe {
            crate::window_registry::discover_geometry(window);
        });
    }
    result
}
