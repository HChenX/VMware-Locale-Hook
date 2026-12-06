//! Per-control CJK font fallback.
//!
//! Only controls whose text contains CJK glyphs and whose current font is not
//! CJK-capable are changed.  The original LOGFONT metrics (height, width,
//! weight, DPI-related fields) are preserved, so dialog layout and DPI stay
//! untouched.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, GetObjectW, DEFAULT_CHARSET, HFONT, LOGFONTW,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumChildWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW,
    SendMessageW, SetWindowsHookExW, HCBT_ACTIVATE, HHOOK, WH_CBT, WM_GETFONT, WM_SETFONT,
};

static FONT_CACHE: OnceLock<Mutex<HashMap<FontKey, usize>>> = OnceLock::new();
static CBT_HOOK: AtomicUsize = AtomicUsize::new(0);
static LOGGED: AtomicBool = AtomicBool::new(false);

type FontKey = (i32, i32, i32, u8, u8);

pub unsafe fn install(module: *mut c_void) -> usize {
    if CBT_HOOK.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    let hook = SetWindowsHookExW(
        WH_CBT,
        Some(cbt_proc),
        module as HHOOK,
        GetCurrentThreadId(),
    );
    if hook.is_null() {
        return 0;
    }
    CBT_HOOK.store(hook as usize, Ordering::Relaxed);
    1
}

unsafe extern "system" fn cbt_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == HCBT_ACTIVATE as i32 {
        apply_dialog(wparam as HWND);
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

pub unsafe fn apply_dialog(dialog: HWND) {
    if dialog.is_null() {
        return;
    }
    apply_to_window(dialog);
    EnumChildWindows(dialog, Some(enum_child), 0);
}

unsafe extern "system" fn enum_child(child: HWND, _: isize) -> i32 {
    apply_to_window(child);
    1
}

pub unsafe fn apply_to_window(window: HWND) {
    if window.is_null() {
        return;
    }
    let class = class_name(window);
    if !should_adjust(&class) {
        return;
    }
    let length = GetWindowTextLengthW(window);
    if length <= 0 || length > 32768 {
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
    let font = SendMessageW(window, WM_GETFONT, 0, 0) as HFONT;
    if font.is_null() {
        return;
    }
    let mut current: LOGFONTW = std::mem::zeroed();
    if GetObjectW(
        font,
        std::mem::size_of::<LOGFONTW>() as i32,
        &mut current as *mut LOGFONTW as *mut c_void,
    ) <= 0
    {
        return;
    }
    if is_cjk_face(&current.lfFaceName) {
        return;
    }
    let key = (
        current.lfHeight,
        current.lfWidth,
        current.lfWeight,
        current.lfItalic,
        current.lfQuality,
    );
    let cache = FONT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = match cache.lock() {
        Ok(value) => value,
        Err(_) => return,
    };
    let replacement = if let Some(existing) = cache.get(&key) {
        *existing as HFONT
    } else {
        let mut replacement = current;
        replacement.lfCharSet = DEFAULT_CHARSET;
        let face = preferred_face();
        set_face(&mut replacement.lfFaceName, &face);
        let created = CreateFontIndirectW(&replacement);
        if created.is_null() {
            return;
        }
        cache.insert(key, created as usize);
        created
    };
    SendMessageW(window, WM_SETFONT, replacement as usize, 1);
    if !LOGGED.swap(true, Ordering::Relaxed) {
        crate::log(&format!(
            "font_fallback class={} face={}",
            class,
            wide_string(current.lfFaceName.as_ptr())
        ));
    }
}

fn should_adjust(class: &str) -> bool {
    class.eq_ignore_ascii_case("Edit")
        || class.eq_ignore_ascii_case("RichEdit")
        || class.to_ascii_lowercase().starts_with("richedit")
        || class.eq_ignore_ascii_case("VMwareStaticLink")
}

unsafe fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

fn contains_cjk(text: &[u16]) -> bool {
    text.iter().any(|value| {
        matches!(
            *value,
            0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )
    })
}

fn is_cjk_face(face: &[u16; 32]) -> bool {
    let name = wide_string(face.as_ptr());
    ["YaHei", "SimSun", "JhengHei", "MingLiU", "SimHei"]
        .iter()
        .any(|candidate| name.contains(candidate))
}

fn preferred_face() -> Vec<u16> {
    let traditional = crate::configured_locale()
        .map(|locale| locale.eq_ignore_ascii_case("zh_TW"))
        .unwrap_or(false);
    let windows = windows_directory();
    let candidates: &[(&str, &str)] = if traditional {
        &[
            ("msjh.ttc", "Microsoft JhengHei UI"),
            ("msyh.ttc", "Microsoft YaHei UI"),
            ("simsun.ttc", "SimSun"),
        ]
    } else {
        &[
            ("msyh.ttc", "Microsoft YaHei UI"),
            ("simhei.ttf", "SimHei"),
            ("simsun.ttc", "SimSun"),
        ]
    };
    for (file, face) in candidates {
        if windows.join("Fonts").join(file).is_file() {
            return wide_nul(face);
        }
    }
    wide_nul("Microsoft YaHei UI")
}

fn windows_directory() -> std::path::PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe {
        windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    } as usize;
    if length == 0 {
        return std::path::PathBuf::from(".");
    }
    std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..length]))
}

fn set_face(target: &mut [u16; 32], face: &[u16]) {
    target.fill(0);
    let limit = target.len().saturating_sub(1);
    let length = face.len().min(limit);
    target[..length].copy_from_slice(&face[..length]);
}

fn wide_string(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    while length < 32768 && unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pointer, length) })
}

fn wide_nul(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
