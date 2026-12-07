//! Runtime text bridge for legacy/resource UI.
//!
//! Some VMware UI strings come from resource modules or are compiled in
//! directly and therefore never pass through the .vmsg catalog.  This module
//! translates known source strings at the Win32 text boundary (window text and
//! GDI drawing) using a JSON map produced from the catalog and translated
//! resource strings.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::HWND;

use minhook::MinHook;
use vmlh_core::validate::parse_args;
use windows_sys::Win32::Globalization::{MultiByteToWideChar, WideCharToMultiByte};
use windows_sys::Win32::Graphics::Gdi::{HDC, WindowFromDC};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDlgItem,
};

const CP_ACP: u32 = 0;

static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
static REVERSE: OnceLock<HashMap<String, String>> = OnceLock::new();
static FRAGMENTS: OnceLock<Vec<(String, String)>> = OnceLock::new();
static ORIGINAL_SET_TEXT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_TEXT_A: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_DLG_TEXT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_DLG_TEXT_A: AtomicUsize = AtomicUsize::new(0);
static LOGGED: AtomicBool = AtomicBool::new(false);

type SetWindowTextWFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type SetWindowTextAFn = unsafe extern "system" fn(*mut c_void, *const u8) -> i32;
type SetDlgItemTextWFn = unsafe extern "system" fn(*mut c_void, i32, *const u16) -> i32;
type SetDlgItemTextAFn = unsafe extern "system" fn(*mut c_void, i32, *const u8) -> i32;

pub unsafe fn load(path: Option<&str>) {
    let Some(path) = path.filter(|value| !value.is_empty()) else {
        return;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let Ok(mut map) = serde_json::from_slice::<HashMap<String, String>>(&bytes) else {
        return;
    };
    let mut fragments = Vec::new();
    map.retain(|source, target| {
        if let Some(fragment) = source.strip_prefix("@fragment:") {
            fragments.push((fragment.to_string(), target.clone()));
            false
        } else {
            true
        }
    });
    fragments.sort_by_key(|fragment| std::cmp::Reverse(fragment.0.len()));
    if !fragments.is_empty() {
        let _ = FRAGMENTS.set(fragments);
    }
    // Add accelerator-free variants so owner-drawn text still matches.
    for (source, target) in map.clone() {
        if source.contains('&') {
            map.entry(strip_accelerators(&source)).or_insert(target.clone());
        }
        if source.ends_with("...") {
            map.entry(source.replace("...", "…"))
                .or_insert(target.clone());
        }
    }
    if !map.is_empty() {
        let count = map.len();
        let mut reverse = HashMap::new();
        for (source, target) in &map {
            if !target.is_empty() {
                reverse
                    .entry(target.clone())
                    .or_insert_with(|| source.clone());
            }
        }
        let _ = REVERSE.set(reverse);
        let _ = MAP.set(map);
        if !LOGGED.swap(true, Ordering::Relaxed) {
            crate::log(&format!("text_map_loaded entries={count}"));
        }
    }
}

/// Load the map from the environment or the sidecar next to the hook DLL.
pub unsafe fn load_default(module: *mut c_void) {
    if let Some(path) = std::env::var_os("VMLH_TEXT_MAP") {
        load(Some(&path.to_string_lossy()));
        return;
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut buffer = vec![0u16; 32768];
    let length = GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) as usize;
    if length > 0 {
        let module_path = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
        candidates.push(module_path.with_file_name("vmlh-hook.json"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("VMwareLocaleHook")
                .join("hook.json"),
        );
    }
    for candidate in candidates {
        let Ok(bytes) = std::fs::read(&candidate) else {
            continue;
        };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if let Some(path) = value.get("textMap").and_then(|value| value.as_str()) {
            load(Some(path));
            return;
        }
    }
}

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    for (name, detour) in [
        ("SetWindowTextW", set_window_text_w as *mut c_void),
        ("SetWindowTextA", set_window_text_a as *mut c_void),
        ("SetDlgItemTextW", set_dlg_item_text_w as *mut c_void),
        ("SetDlgItemTextA", set_dlg_item_text_a as *mut c_void),
    ] {
        let original = MinHook::create_hook_api("user32.dll", name, detour);
        if let Ok(original) = original {
            match name {
                "SetWindowTextW" => ORIGINAL_SET_TEXT.store(original as usize, Ordering::Relaxed),
                "SetWindowTextA" => ORIGINAL_SET_TEXT_A.store(original as usize, Ordering::Relaxed),
                "SetDlgItemTextW" => {
                    ORIGINAL_SET_DLG_TEXT.store(original as usize, Ordering::Relaxed)
                }
                _ => ORIGINAL_SET_DLG_TEXT_A.store(original as usize, Ordering::Relaxed),
            }
            installed += 1;
        }
    }
    installed
}

fn strip_accelerators(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn class_name(window: HWND) -> String {
    if window.is_null() {
        return String::new();
    }
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

/// True when a window shows application/user data rather than UI chrome.
/// Translating an Edit/Combo/List content would corrupt user input or VM names.
pub fn should_translate_window(window: HWND) -> bool {
    if window.is_null() {
        return true;
    }
    let lower = class_name(window).to_ascii_lowercase();
    if lower.contains("richedit")
        || lower == "edit"
        || lower == "combobox"
        || lower == "listbox"
        || lower == "syslistview32"
        || lower == "systreeview32"
        || lower == "systabcontrol32"
    {
        return false;
    }
    true
}

/// DC-backed drawing: only skip controls that contain editable user input.
/// List/tree/combo DCs are allowed because VMware's legacy preference pages
/// draw their UI labels and option strings there with DrawText.
pub fn should_translate_dc(dc: HDC) -> bool {
    let window = unsafe { WindowFromDC(dc) } as HWND;
    if window.is_null() {
        return true;
    }
    let lower = class_name(window).to_ascii_lowercase();
    !(lower.contains("richedit") || lower == "edit")
}

pub fn translate(text: &str) -> Option<String> {
    let map = MAP.get()?;
    let candidates = [text, text.trim(), text.trim_end_matches([' ', ':', '\t'])];
    for candidate in candidates {
        if let Some(target) = map.get(candidate) {
            if !target.is_empty() && target != candidate {
                let source_args = parse_args(candidate);
                let target_args = parse_args(target);
                if source_args.args == target_args.args && !target_args.has_percent_n {
                    return Some(target.clone());
                }
                static REJECTED: AtomicBool = AtomicBool::new(false);
                if !REJECTED.swap(true, Ordering::Relaxed) {
                    crate::log(&format!(
                        "text_map_rejected source={:?} target={:?}",
                        candidate, target
                    ));
                }
            }
        }
    }
    if let Some(fragments) = FRAGMENTS.get() {
        for (source, target) in fragments {
            if text.contains(source) {
                return Some(text.replace(source, target));
            }
        }
    }
    None
}

pub unsafe fn translate_wide(text: *const u16, count: i32) -> Option<Vec<u16>> {
    if text.is_null() || MAP.get().is_none() {
        return None;
    }
    let length = if count < 0 {
        let mut length = 0usize;
        while length < 32768 && *text.add(length) != 0 {
            length += 1;
        }
        length
    } else {
        count as usize
    };
    if length == 0 {
        return None;
    }
    let source = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
    let translated = translate(&source)?;
    Some(
        OsStr::new(&translated)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect(),
    )
}

unsafe extern "system" fn set_window_text_w(window: *mut c_void, text: *const u16) -> i32 {
    let address = ORIGINAL_SET_TEXT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetWindowTextWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(window, text);
    }
    let result = if should_translate_window(window as HWND) {
        if let Some(translated) = translate_wide(text, -1) {
            original(window, translated.as_ptr())
        } else {
            original(window, text)
        }
    } else {
        original(window, text)
    };
    crate::font_fallback::apply_to_window(window as HWND);
    // Defers SetWindowPos until the control's own WM_SETTEXT handling and
    // repaint have completed, avoiding re-entrant comctl32 callbacks.
    crate::layout::schedule_window(window as HWND);
    result
}

unsafe extern "system" fn set_dlg_item_text_w(
    dialog: *mut c_void,
    item: i32,
    text: *const u16,
) -> i32 {
    let address = ORIGINAL_SET_DLG_TEXT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetDlgItemTextWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dialog, item, text);
    }
    let control = GetDlgItem(dialog as HWND, item);
    let result = if should_translate_window(control) {
        if let Some(translated) = translate_wide(text, -1) {
            original(dialog, item, translated.as_ptr())
        } else {
            original(dialog, item, text)
        }
    } else {
        original(dialog, item, text)
    };
    if !control.is_null() {
        crate::font_fallback::apply_to_window(control);
        crate::layout::schedule_window(control);
    }
    result
}

unsafe extern "system" fn set_window_text_a(window: *mut c_void, text: *const u8) -> i32 {
    let address = ORIGINAL_SET_TEXT_A.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetWindowTextAFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(window, text);
    }
    let result = if should_translate_window(window as HWND) {
        if let Some(translated) = translate_ansi(text) {
            original(window, translated.as_ptr())
        } else {
            original(window, text)
        }
    } else {
        original(window, text)
    };
    crate::font_fallback::apply_to_window(window as HWND);
    crate::layout::schedule_window(window as HWND);
    result
}

unsafe extern "system" fn set_dlg_item_text_a(
    dialog: *mut c_void,
    item: i32,
    text: *const u8,
) -> i32 {
    let address = ORIGINAL_SET_DLG_TEXT_A.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetDlgItemTextAFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dialog, item, text);
    }
    let control = GetDlgItem(dialog as HWND, item);
    let result = if should_translate_window(control) {
        if let Some(translated) = translate_ansi(text) {
            original(dialog, item, translated.as_ptr())
        } else {
            original(dialog, item, text)
        }
    } else {
        original(dialog, item, text)
    };
    if !control.is_null() {
        crate::font_fallback::apply_to_window(control);
        crate::layout::schedule_window(control);
    }
    result
}

unsafe fn translate_ansi(text: *const u8) -> Option<Vec<u8>> {
    if text.is_null() {
        return None;
    }
    let mut length = 0usize;
    while length < 32768 && *text.add(length) != 0 {
        length += 1;
    }
    let source = decode_ansi(std::slice::from_raw_parts(text, length))?;
    let translated = translate(&source)?;
    encode_ansi(&translated)
}

unsafe fn decode_ansi(bytes: &[u8]) -> Option<String> {
    let length = MultiByteToWideChar(
        CP_ACP,
        0,
        bytes.as_ptr(),
        bytes.len() as i32,
        std::ptr::null_mut(),
        0,
    );
    if length <= 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize];
    let written = MultiByteToWideChar(
        CP_ACP,
        0,
        bytes.as_ptr(),
        bytes.len() as i32,
        buffer.as_mut_ptr(),
        length,
    );
    if written <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buffer[..written as usize]))
}

unsafe fn encode_ansi(text: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = OsStr::new(text).encode_wide().collect();
    let length = WideCharToMultiByte(
        CP_ACP,
        0,
        wide.as_ptr(),
        wide.len() as i32,
        std::ptr::null_mut(),
        0,
        std::ptr::null(),
        std::ptr::null_mut(),
    );
    if length <= 0 {
        return None;
    }
    let mut buffer = vec![0u8; length as usize + 1];
    let written = WideCharToMultiByte(
        CP_ACP,
        0,
        wide.as_ptr(),
        wide.len() as i32,
        buffer.as_mut_ptr(),
        length,
        std::ptr::null(),
        std::ptr::null_mut(),
    );
    if written <= 0 {
        return None;
    }
    Some(buffer)
}
