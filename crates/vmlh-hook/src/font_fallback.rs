//! Per-control CJK font fallback.
//!
//! Static controls and buttons are painted by user32/comctl32 itself, so the
//! GDI draw hooks never see their text.  This module substitutes a font with
//! CJK coverage while preserving the original LOGFONT metrics.  Image-only
//! controls, group boxes and owner-drawn buttons are left untouched.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, GetObjectW, InvalidateRect, DEFAULT_CHARSET, HFONT, LOGFONTW,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumChildWindows, GetClassNameW, GetWindowLongW, GetWindowTextLengthW,
    GetWindowTextW, SendMessageW, SetWindowsHookExW, GWL_STYLE, HCBT_ACTIVATE, HHOOK, WH_CBT,
    WM_GETFONT, WM_SETFONT, WM_SETTEXT,
};

static FONT_CACHE: OnceLock<Mutex<HashMap<FontKey, usize>>> = OnceLock::new();
static CBT_HOOK: AtomicUsize = AtomicUsize::new(0);
static LOGGED: AtomicBool = AtomicBool::new(false);

type FontKey = (i32, i32, i32, u8, u8);

const BS_TYPEMASK: i32 = 0xF;
const BS_GROUPBOX: i32 = 0x7;
const BS_OWNERDRAW: i32 = 0xB;
const BS_BITMAP: i32 = 0xC;
const BS_ICON: i32 = 0xD;

const SS_TYPEMASK: i32 = 0x1F;
const SS_ICON: i32 = 0x03;
const SS_OWNERDRAW: i32 = 0x0D;
const SS_BITMAP: i32 = 0x0E;
const SS_ENHMETAFILE: i32 = 0x0F;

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
    if code == HCBT_ACTIVATE as i32 && !crate::dialogs::in_message_box() {
        let dialog = wparam as HWND;
        if !dialog.is_null() {
            // Never mutate a window from inside the CBT callback.  A one-shot
            // timer applies the font/layout after the dialog has finished its
            // own activation and WM_INITDIALOG processing.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::layout::schedule(dialog);
            }));
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

pub unsafe fn apply_dialog(dialog: HWND) {
    if dialog.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    apply_to_window(dialog);
    EnumChildWindows(dialog, Some(enum_child), 0);
}

unsafe extern "system" fn enum_child(child: HWND, _: isize) -> i32 {
    apply_to_window(child);
    // The dialog's own layout is finished at this point (the CBT callback only
    // arms a timer), so a per-control width/height repair is safe here.
    crate::layout::fit_control(child);
    1
}

pub unsafe fn apply_to_window(window: HWND) {
    if window.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    let class = class_name(window);
    if should_skip(window, &class) {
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
    let text_slice = &text[..copied as usize];
    // Dialog templates bypass SetWindowTextW; translate their text here so the
    // text bridge also covers native Static/Button/SysLink controls.  Controls
    // holding user data (Edit, ComboBox, ListBox) are deliberately excluded.
    let mut translated: Option<Vec<u16>> = None;
    if matches!(class.to_ascii_lowercase().as_str(), "static" | "button" | "syslink" | "#32770") {
        let source = String::from_utf16_lossy(text_slice);
        if let Some(target) = crate::text_bridge::translate(&source) {
            let wide: Vec<u16> = OsStr::new(&target)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            SendMessageW(window, WM_SETTEXT, 0, wide.as_ptr() as isize);
            translated = Some(wide);
        }
    }
    let text = match translated.as_ref() {
        Some(value) => &value[..value.len().saturating_sub(1)],
        None => text_slice,
    };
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
    // Do not repaint synchronously: WM_SETFONT with redraw=FALSE only invalidates
    // the control, so we never re-enter its WM_PAINT from inside another hook.
    SendMessageW(window, WM_SETFONT, replacement as usize, 0);
    InvalidateRect(window, std::ptr::null(), 1);
    // VMwareStaticLink ignores WM_SETFONT and paints with its own MS Shell Dlg
    // font.  Rather than leaving a wall of tofu, fall back to the English
    // source of the same string; the paragraph stays readable.
    if class.eq_ignore_ascii_case("VMwareStaticLink") {
        let applied = SendMessageW(window, WM_GETFONT, 0, 0) as HFONT;
        if !applied.is_null() && !font_has_cjk(applied) {
            let source_text = String::from_utf16_lossy(text);
            if let Some(english) = crate::text_bridge::reverse_translate(&source_text) {
                let wide: Vec<u16> = OsStr::new(&english)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                SendMessageW(window, WM_SETTEXT, 0, wide.as_ptr() as isize);
                crate::log("staticlink_font_fallback_english");
            }
        }
    }
    if !LOGGED.swap(true, Ordering::Relaxed) {
        crate::log(&format!(
            "font_fallback class={} from={}",
            class,
            wide_string(current.lfFaceName.as_ptr())
        ));
    }
}

fn should_skip(window: HWND, class: &str) -> bool {
    let lower = class.to_ascii_lowercase();
    if lower == "#32770" || lower == "tooltips_class32" || lower == "msctls_statusbar32" {
        return false;
    }
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) };
    if lower == "button" {
        let kind = style & BS_TYPEMASK;
        return kind == BS_GROUPBOX
            || kind == BS_OWNERDRAW
            || kind == BS_BITMAP
            || kind == BS_ICON;
    }
    if lower == "static" {
        let kind = style & SS_TYPEMASK;
        return kind == SS_ICON
            || kind == SS_OWNERDRAW
            || kind == SS_BITMAP
            || kind == SS_ENHMETAFILE
            || (SS_TYPEMASK & style) >= 0x10;
    }
    false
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

unsafe fn font_has_cjk(font: HFONT) -> bool {
    let mut logfont: LOGFONTW = std::mem::zeroed();
    if GetObjectW(
        font,
        std::mem::size_of::<LOGFONTW>() as i32,
        &mut logfont as *mut LOGFONTW as *mut c_void,
    ) <= 0
    {
        return false;
    }
    is_cjk_face(&logfont.lfFaceName)
}

fn is_cjk_face(face: &[u16; 32]) -> bool {
    let name = wide_string(face.as_ptr());
    ["YaHei", "SimSun", "JhengHei", "MingLiU", "SimHei"]
        .iter()
        .any(|candidate| name.contains(candidate))
}

pub(crate) fn preferred_face() -> Vec<u16> {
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
