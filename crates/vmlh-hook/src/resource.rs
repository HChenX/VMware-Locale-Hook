//! Runtime resource-string proxy.
//!
//! Release packs ship no VMware resource DLLs, so the resource map is empty by
//! default and the UI reads VMware's built-in English resources, which the
//! text bridge translates.  Only the opt-in `--legacy-ja` launcher mode maps
//! vmui/vmappsdk requests to the official Japanese satellites; this hook then
//! translates the strings returned by LoadString.

use std::ffi::c_void;

use minhook::MinHook;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::Globalization::{MultiByteToWideChar, WideCharToMultiByte, CP_ACP};

static ORIGINAL_LOAD_STRING_W: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static ORIGINAL_LOAD_STRING_A: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

type LoadStringWFn = unsafe extern "system" fn(HMODULE, u32, *mut u16, i32) -> i32;
type LoadStringAFn = unsafe extern "system" fn(HMODULE, u32, *mut u8, i32) -> i32;

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    if ORIGINAL_LOAD_STRING_W.load(std::sync::atomic::Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api("user32.dll", "LoadStringW", load_string_w as *mut c_void)
        {
            ORIGINAL_LOAD_STRING_W.store(original as usize, std::sync::atomic::Ordering::Relaxed);
            installed += 1;
        }
    }
    if ORIGINAL_LOAD_STRING_A.load(std::sync::atomic::Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api("user32.dll", "LoadStringA", load_string_a as *mut c_void)
        {
            ORIGINAL_LOAD_STRING_A.store(original as usize, std::sync::atomic::Ordering::Relaxed);
            installed += 1;
        }
    }
    installed
}

unsafe extern "system" fn load_string_w(
    module: HMODULE,
    id: u32,
    buffer: *mut u16,
    capacity: i32,
) -> i32 {
    let address = ORIGINAL_LOAD_STRING_W.load(std::sync::atomic::Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: LoadStringWFn = std::mem::transmute(address);
    let length = original(module, id, buffer, capacity);
    if length <= 0 || buffer.is_null() || capacity <= 0 {
        return length;
    }
    let source = std::slice::from_raw_parts(buffer, length as usize);
    let Some(translated) = crate::text_bridge::translate_wide(source.as_ptr(), length) else {
        return length;
    };
    if translated.len() <= capacity as usize {
        std::ptr::copy_nonoverlapping(translated.as_ptr(), buffer, translated.len());
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::log(&format!("resource_load_string_w id={id}"));
        }
        (translated.len() - 1) as i32
    } else {
        length
    }
}

unsafe extern "system" fn load_string_a(
    module: HMODULE,
    id: u32,
    buffer: *mut u8,
    capacity: i32,
) -> i32 {
    let address = ORIGINAL_LOAD_STRING_A.load(std::sync::atomic::Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: LoadStringAFn = std::mem::transmute(address);
    let length = original(module, id, buffer, capacity);
    if length <= 0 || buffer.is_null() {
        return length;
    }
    let source = std::slice::from_raw_parts(buffer, length as usize);
    let mut wide = vec![0u16; source.len() * 2 + 2];
    let wide_len = MultiByteToWideChar(
        CP_ACP,
        0,
        source.as_ptr(),
        source.len() as i32,
        wide.as_mut_ptr(),
        wide.len() as i32,
    );
    if wide_len <= 0 {
        return length;
    }
    let Some(translated) = crate::text_bridge::translate_wide(wide.as_ptr(), wide_len) else {
        return length;
    };
    let mut ansi = vec![0u8; capacity.max(1) as usize];
    let ansi_len = WideCharToMultiByte(
        CP_ACP,
        0,
        translated.as_ptr(),
        translated.len() as i32 - 1,
        ansi.as_mut_ptr(),
        ansi.len() as i32,
        std::ptr::null(),
        std::ptr::null_mut(),
    );
    if ansi_len <= 0 || ansi_len >= capacity {
        return length;
    }
    std::ptr::copy_nonoverlapping(ansi.as_ptr(), buffer, ansi_len as usize);
    *buffer.add(ansi_len as usize) = 0;
    ansi_len
}
