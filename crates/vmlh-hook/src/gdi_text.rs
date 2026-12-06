//! GDI text drawing compatibility.
//!
//! VMware's legacy XUI controls are owner-drawn and ignore `WM_SETFONT`.
//! When they draw CJK text with an ANSI font the glyphs appear as hollow
//! boxes. Select a CJK-capable font for the duration of the draw call.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use minhook::MinHook;
use windows_sys::Win32::Foundation::{HWND, RECT, SIZE};

use crate::text_bridge;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, GetCurrentObject, GetObjectW, GetTextExtentPoint32W, SelectObject,
    WindowFromDC, DRAWTEXTPARAMS, HDC, HFONT, LOGFONTW, OBJ_FONT,
};

const DEFAULT_CHARSET: u8 = 1;
const DT_SINGLELINE: u32 = 0x20;
const DT_CALCRECT: u32 = 0x400;

static ORIGINAL_DRAW_TEXT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_DRAW_TEXT_EX: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_TEXT_OUT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_EXT_TEXT_OUT: AtomicUsize = AtomicUsize::new(0);
type FontKey = (i32, i32, u8);
type FontCache = Mutex<HashMap<FontKey, usize>>;

static FONT_CACHE: OnceLock<FontCache> = OnceLock::new();
static FIT_CACHE: OnceLock<Mutex<HashMap<(i32, i32, u8, u8), usize>>> = OnceLock::new();
static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

type DrawTextWFn = unsafe extern "system" fn(HDC, *const u16, i32, *mut RECT, u32) -> i32;
type DrawTextExWFn =
    unsafe extern "system" fn(HDC, *const u16, i32, *mut RECT, u32, *mut DRAWTEXTPARAMS) -> i32;
type TextOutWFn = unsafe extern "system" fn(HDC, i32, i32, *const u16, i32) -> i32;
type ExtTextOutWFn =
    unsafe extern "system" fn(HDC, i32, i32, u32, *const RECT, *const u16, u32, *const i32) -> i32;

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    let user32 = "user32.dll";
    if ORIGINAL_DRAW_TEXT.load(Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api(user32, "DrawTextW", draw_text_w as *mut c_void)
        {
            ORIGINAL_DRAW_TEXT.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    if ORIGINAL_DRAW_TEXT_EX.load(Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api(user32, "DrawTextExW", draw_text_ex_w as *mut c_void)
        {
            ORIGINAL_DRAW_TEXT_EX.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    for dll in ["gdi32full.dll", "gdi32.dll"] {
        if ORIGINAL_TEXT_OUT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "TextOutW", text_out_w as *mut c_void)
            {
                ORIGINAL_TEXT_OUT.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if ORIGINAL_EXT_TEXT_OUT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "ExtTextOutW", ext_text_out_w as *mut c_void)
            {
                ORIGINAL_EXT_TEXT_OUT.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if ORIGINAL_TEXT_OUT.load(Ordering::Relaxed) != 0
            && ORIGINAL_EXT_TEXT_OUT.load(Ordering::Relaxed) != 0
        {
            break;
        }
    }
    installed
}

unsafe extern "system" fn draw_text_w(
    dc: HDC,
    text: *const u16,
    count: i32,
    rect: *mut RECT,
    format: u32,
) -> i32 {
    let address = ORIGINAL_DRAW_TEXT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: DrawTextWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dc, text, count, rect, format);
    }
    let translated = text_bridge::translate_wide(text, count);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), -1),
        None => (text, count),
    };
    let mut expanded: Option<RECT> = None;
    if let Some(rect) = rect.as_ref() {
        expanded = expanded_rect(dc, pointer, length, rect, format, rect);
    }
    let rect_ptr = expanded
        .as_mut()
        .map(|value| value as *mut RECT)
        .unwrap_or(rect);
    with_fitted_font(dc, pointer, length, rect, format, || {
        original(dc, pointer, length, rect_ptr, format)
    })
}

unsafe extern "system" fn draw_text_ex_w(
    dc: HDC,
    text: *const u16,
    count: i32,
    rect: *mut RECT,
    format: u32,
    params: *mut DRAWTEXTPARAMS,
) -> i32 {
    let address = ORIGINAL_DRAW_TEXT_EX.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: DrawTextExWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dc, text, count, rect, format, params);
    }
    let translated = text_bridge::translate_wide(text, count);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), -1),
        None => (text, count),
    };
    let mut expanded: Option<RECT> = None;
    if let Some(rect) = rect.as_ref() {
        expanded = expanded_rect(dc, pointer, length, rect, format, rect);
    }
    let rect_ptr = expanded
        .as_mut()
        .map(|value| value as *mut RECT)
        .unwrap_or(rect);
    with_fitted_font(dc, pointer, length, rect, format, || {
        original(dc, pointer, length, rect_ptr, format, params)
    })
}

unsafe extern "system" fn text_out_w(dc: HDC, x: i32, y: i32, text: *const u16, count: i32) -> i32 {
    let address = ORIGINAL_TEXT_OUT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: TextOutWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dc, x, y, text, count);
    }
    let translated = text_bridge::translate_wide(text, count);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), (buffer.len() - 1) as i32),
        None => (text, count),
    };
    with_cjk_font(dc, pointer, length, || original(dc, x, y, pointer, length))
}

unsafe extern "system" fn ext_text_out_w(
    dc: HDC,
    x: i32,
    y: i32,
    options: u32,
    rect: *const RECT,
    text: *const u16,
    count: u32,
    dx: *const i32,
) -> i32 {
    let address = ORIGINAL_EXT_TEXT_OUT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: ExtTextOutWFn = std::mem::transmute(address);
    if crate::dialogs::in_message_box() {
        return original(dc, x, y, options, rect, text, count, dx);
    }
    let translated = text_bridge::translate_wide(text, count as i32);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), (buffer.len() - 1) as u32),
        None => (text, count),
    };
    with_cjk_font(dc, pointer, length as i32, || {
        original(dc, x, y, options, rect, pointer, length, dx)
    })
}

unsafe fn expanded_rect(
    dc: HDC,
    text: *const u16,
    count: i32,
    rect: *const RECT,
    format: u32,
    original: &RECT,
) -> Option<RECT> {
    if text.is_null() || rect.is_null() || format & DT_CALCRECT != 0 {
        return None;
    }
    if format & 0x10 != 0 {
        // DT_WORDBREAK: wrapping is handled by the caller.
        return None;
    }
    let available = original.right - original.left;
    if available <= 0 {
        return None;
    }
    let measured = text_width(dc, text, count);
    if measured + 12 <= available {
        return None;
    }
    let width = measured
        .saturating_add(24)
        .max(available)
        .min(1200);
    let mut expanded = *original;
    expanded.right = expanded.left + width;
    Some(expanded)
}

unsafe fn with_fitted_font<F>(
    dc: HDC,
    text: *const u16,
    count: i32,
    rect: *const RECT,
    format: u32,
    draw: F,
) -> i32
where
    F: FnOnce() -> i32,
{
    if text.is_null() || !contains_cjk(text, count) || format & DT_CALCRECT != 0 || !should_fit(dc) {
        return with_cjk_font(dc, text, count, draw);
    }
    let original = GetCurrentObject(dc, OBJ_FONT as u32);
    let base = cjk_font_for(dc);
    if let Some(font) = base {
        SelectObject(dc, font);
    }
    if let Some(rect) = rect.as_ref() {
        let available = (rect.right - rect.left).max(0);
        if available > 0 && format & DT_SINGLELINE != 0 && text_width(dc, text, count) > available {
            let current = GetCurrentObject(dc, OBJ_FONT as u32);
            let mut source: LOGFONTW = std::mem::zeroed();
            if !current.is_null()
                && GetObjectW(
                    current,
                    std::mem::size_of::<LOGFONTW>() as i32,
                    &mut source as *mut LOGFONTW as *mut c_void,
                ) > 0
            {
                for ratio in [95u8, 90] {
                    if let Some(font) = fitted_font(&source, ratio) {
                        SelectObject(dc, font);
                        if text_width(dc, text, count) <= available {
                            break;
                        }
                    }
                }
            }
        }
    }
    let result = draw();
    if !original.is_null() {
        SelectObject(dc, original);
    }
    result
}

unsafe fn text_width(dc: HDC, text: *const u16, count: i32) -> i32 {
    let length = if count < 0 {
        let mut length = 0usize;
        while length < 32768 && *text.add(length) != 0 {
            length += 1;
        }
        length as i32
    } else {
        count
    };
    let mut size: SIZE = std::mem::zeroed();
    if GetTextExtentPoint32W(dc, text, length, &mut size) != 0 {
        size.cx
    } else {
        0
    }
}

unsafe fn fitted_font(base: &LOGFONTW, ratio: u8) -> Option<HFONT> {
    let key = (base.lfHeight, base.lfWeight, base.lfItalic, ratio);
    let cache = FIT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().ok()?;
    if let Some(font) = cache.get(&key) {
        return Some(*font as HFONT);
    }
    let mut logfont = *base;
    logfont.lfHeight = ((base.lfHeight as f32) * (ratio as f32 / 100.0)).round() as i32;
    logfont.lfWidth = 0;
    logfont.lfCharSet = DEFAULT_CHARSET;
    if !is_cjk_face(&logfont.lfFaceName) {
        let face = preferred_face();
        set_face(&mut logfont.lfFaceName, &face);
    }
    let font = CreateFontIndirectW(&logfont);
    if font.is_null() {
        return None;
    }
    cache.insert(key, font as usize);
    Some(font)
}

unsafe fn should_fit(dc: HDC) -> bool {
    // Any window-backed DC can be measured; the caller only shrinks single-line
    // text when it still overflows after rect expansion.  Minimum scale is 90%
    // so the result stays visually consistent.
    !(WindowFromDC(dc) as HWND).is_null()
}

unsafe fn with_cjk_font<F>(dc: HDC, text: *const u16, count: i32, draw: F) -> i32
where
    F: FnOnce() -> i32,
{
    if text.is_null() || !contains_cjk(text, count) {
        return draw();
    }
    let Some(font) = cjk_font_for(dc) else {
        return draw();
    };
    let previous = SelectObject(dc, font);
    if previous.is_null() {
        return draw();
    }
    if !LOGGED.swap(true, Ordering::Relaxed) {
        crate::log("gdi_text_cjk_font_selected");
    }
    let result = draw();
    SelectObject(dc, previous);
    result
}

unsafe fn contains_cjk(text: *const u16, count: i32) -> bool {
    let length = if count < 0 {
        let mut length = 0usize;
        while length < 32768 && *text.add(length) != 0 {
            length += 1;
        }
        length
    } else {
        count as usize
    };
    let chars = std::slice::from_raw_parts(text, length);
    chars.iter().any(|value| {
        matches!(*value,
            0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    })
}

unsafe fn cjk_font_for(dc: HDC) -> Option<HFONT> {
    let current = GetCurrentObject(dc, OBJ_FONT as u32);
    let mut logfont: LOGFONTW = std::mem::zeroed();
    let mut key = (-16i32, 400i32, 0u8);
    if !current.is_null() {
        let copied = GetObjectW(
            current,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut logfont as *mut LOGFONTW as *mut c_void,
        );
        if copied > 0 {
            if is_cjk_face(&logfont.lfFaceName) {
                return None;
            }
            key = (
                if logfont.lfHeight == 0 {
                    -16
                } else {
                    logfont.lfHeight
                },
                logfont.lfWeight,
                logfont.lfItalic,
            );
        }
    }
    let cache = FONT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().ok()?;
    if let Some(font) = cache.get(&key) {
        return Some(*font as HFONT);
    }
    let mut replacement: LOGFONTW = std::mem::zeroed();
    replacement.lfHeight = key.0;
    replacement.lfWidth = 0;
    replacement.lfWeight = key.1;
    replacement.lfItalic = key.2;
    replacement.lfCharSet = DEFAULT_CHARSET;
    replacement.lfQuality = 5; // CLEARTYPE_QUALITY
    let face = preferred_face();
    set_face(&mut replacement.lfFaceName, &face);
    let font = CreateFontIndirectW(&replacement);
    if font.is_null() {
        return None;
    }
    cache.insert(key, font as usize);
    Some(font)
}

fn is_cjk_face(face: &[u16; 32]) -> bool {
    let name = wide_string(face.as_ptr());
    [
        "YaHei", "SimSun", "JhengHei", "MingLiU", "PMingLiU", "SimHei",
    ]
    .iter()
    .any(|candidate| name.contains(candidate))
}

fn preferred_face() -> Vec<u16> {
    let windows = windows_directory();
    let traditional = crate::configured_locale()
        .map(|locale| locale.eq_ignore_ascii_case("zh_TW"))
        .unwrap_or(false);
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

fn windows_directory() -> PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe {
        windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    } as usize;
    if length == 0 {
        return PathBuf::from(".");
    }
    PathBuf::from(String::from_utf16_lossy(&buffer[..length]))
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
