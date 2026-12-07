//! GDI text drawing compatibility.
//!
//! VMware's legacy XUI controls are owner-drawn and ignore `WM_SETFONT`.
//! When they draw CJK text with an ANSI font the glyphs appear as hollow
//! boxes. Select a CJK-capable font for the duration of the draw call.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use minhook::MinHook;
use windows_sys::Win32::Foundation::RECT;

use crate::font_util::{contains_cjk as slice_contains_cjk, is_cjk_face, preferred_face, set_face};
use crate::text_bridge;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, GetCurrentObject, GetObjectW, SelectObject, DRAWTEXTPARAMS, HDC, HFONT,
    LOGFONTW, OBJ_FONT,
};

const DEFAULT_CHARSET: u8 = 1;

static ORIGINAL_DRAW_TEXT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_DRAW_TEXT_EX: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_TEXT_OUT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_EXT_TEXT_OUT: AtomicUsize = AtomicUsize::new(0);
type FontKey = (String, i32, i32, i32, i32, u8, u8, u8, i32, i32);
type FontCache = Mutex<HashMap<FontKey, usize>>;

static FONT_CACHE: OnceLock<FontCache> = OnceLock::new();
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
    if text.is_null() {
        return original(dc, text, count, rect, format);
    }
    if crate::dialogs::in_message_box() {
        return original(dc, text, count, rect, format);
    }
    if !text_bridge::should_translate_dc(dc) {
        return original(dc, text, count, rect, format);
    }
    let translated = text_bridge::translate_wide(text, count);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), -1),
        None => (text, count),
    };
    // Static controls sometimes draw with DT_NOCLIP.  CJK glyphs can be wider
    // than the font the control laid out with, so the last glyph may spill
    // outside the control's rect.  Keep the clip whenever a rect is supplied;
    // the deferred layout pass has already sized standard controls.
    let format = if !rect.is_null() && contains_cjk(pointer, length) {
        format & !0x0100
    } else {
        format
    };
    with_cjk_font(dc, pointer, length, || {
        original(dc, pointer, length, rect, format)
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
    if text.is_null() {
        return original(dc, text, count, rect, format, params);
    }
    if crate::dialogs::in_message_box() {
        return original(dc, text, count, rect, format, params);
    }
    if !text_bridge::should_translate_dc(dc) {
        return original(dc, text, count, rect, format, params);
    }
    let translated = text_bridge::translate_wide(text, count);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), -1),
        None => (text, count),
    };
    let format = if !rect.is_null() && contains_cjk(pointer, length) {
        format & !0x0100
    } else {
        format
    };
    with_cjk_font(dc, pointer, length, || {
        original(dc, pointer, length, rect, format, params)
    })
}

unsafe extern "system" fn text_out_w(dc: HDC, x: i32, y: i32, text: *const u16, count: i32) -> i32 {
    let address = ORIGINAL_TEXT_OUT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: TextOutWFn = std::mem::transmute(address);
    if text.is_null() {
        return original(dc, x, y, text, count);
    }
    if crate::dialogs::in_message_box() {
        return original(dc, x, y, text, count);
    }
    if !text_bridge::should_translate_dc(dc) {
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
    if text.is_null() {
        return original(dc, x, y, options, rect, text, count, dx);
    }
    if crate::dialogs::in_message_box() {
        return original(dc, x, y, options, rect, text, count, dx);
    }
    if !text_bridge::should_translate_dc(dc) {
        return original(dc, x, y, options, rect, text, count, dx);
    }
    let translated = text_bridge::translate_wide(text, count as i32);
    let (pointer, length) = match &translated {
        Some(buffer) => (buffer.as_ptr(), (buffer.len() - 1) as u32),
        None => (text, count),
    };
    let options = if !rect.is_null() && contains_cjk(pointer, length as i32) {
        options | 0x0004 // ETO_CLIPPED
    } else {
        options
    };
    with_cjk_font(dc, pointer, length as i32, || {
        original(dc, x, y, options, rect, pointer, length, dx)
    })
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
    slice_contains_cjk(chars)
}

unsafe fn cjk_font_for(dc: HDC) -> Option<HFONT> {
    let current = GetCurrentObject(dc, OBJ_FONT as u32);
    let mut logfont: LOGFONTW = std::mem::zeroed();
    if !current.is_null() {
        let copied = GetObjectW(
            current,
            std::mem::size_of::<LOGFONTW>() as i32,
            &mut logfont as *mut LOGFONTW as *mut c_void,
        );
        if copied > 0 && is_cjk_face(&logfont.lfFaceName) {
            return None;
        }
    }
    if logfont.lfHeight == 0 {
        logfont.lfHeight = -16;
    }
    if logfont.lfWeight == 0 {
        logfont.lfWeight = 400;
    }
    let face = crate::font_util::wide_string(logfont.lfFaceName.as_ptr());
    let key = (
        face,
        logfont.lfHeight,
        logfont.lfWidth,
        logfont.lfWeight,
        logfont.lfEscapement,
        logfont.lfItalic,
        logfont.lfUnderline,
        logfont.lfStrikeOut,
        logfont.lfQuality as i32,
        logfont.lfPitchAndFamily as i32,
    );
    let cache = FONT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().ok()?;
    if let Some(font) = cache.get(&key) {
        return Some(*font as HFONT);
    }
    // Preserve every metric field (including width/quality/orientation) so a
    // shadow and its foreground text always resolve to the same substitute.
    let mut replacement = logfont;
    replacement.lfCharSet = DEFAULT_CHARSET;
    let preferred = preferred_face();
    set_face(&mut replacement.lfFaceName, &preferred);
    let font = CreateFontIndirectW(&replacement);
    if font.is_null() {
        return None;
    }
    cache.insert(key, font as usize);
    Some(font)
}
