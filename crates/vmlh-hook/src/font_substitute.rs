//! Global CJK font substitution for fonts created by the UI.
//!
//! Some legacy controls (for example VMwareStaticLink) create their own font
//! and ignore WM_SETFONT.  Replace only well-known Latin UI faces with a CJK
//! face, preserving every metric field.  Symbol/icon fonts are left untouched.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use minhook::MinHook;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontIndirectW, GetObjectW, WindowFromDC, HDC, LOGFONTW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;

static ORIGINAL_CREATE_FONT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_GET_STOCK: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SELECT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_GDIP_FONT: AtomicUsize = AtomicUsize::new(0);
static STOCK_FONTS: [AtomicUsize; 3] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
static LOGGED: AtomicBool = AtomicBool::new(false);

type CreateFontIndirectWFn = unsafe extern "system" fn(*const LOGFONTW) -> *mut c_void;
type GetStockObjectFn = unsafe extern "system" fn(i32) -> *mut c_void;
type SelectObjectFn = unsafe extern "system" fn(HDC, *mut c_void) -> *mut c_void;
type GdipCreateFontFromLogfontWFn =
    unsafe extern "system" fn(*mut c_void, *const LOGFONTW, *mut *mut c_void) -> i32;

type FontKey = (i32, i32, i32, u8, u8);
static SELECT_FONTS: OnceLock<Mutex<HashMap<FontKey, usize>>> = OnceLock::new();

const SYSTEM_FONT: i32 = 13;
const SYSTEM_FIXED_FONT: i32 = 16;
const DEFAULT_GUI_FONT: i32 = 17;

pub unsafe fn install() -> usize {
    if ORIGINAL_CREATE_FONT.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    for dll in ["gdi32full.dll", "gdi32.dll"] {
        if ORIGINAL_CREATE_FONT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) = MinHook::create_hook_api(
                dll,
                "CreateFontIndirectW",
                create_font_indirect_w as *mut c_void,
            ) {
                ORIGINAL_CREATE_FONT.store(original as usize, Ordering::Relaxed);
            }
        }
        if ORIGINAL_GET_STOCK.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "GetStockObject", get_stock_object as *mut c_void)
            {
                ORIGINAL_GET_STOCK.store(original as usize, Ordering::Relaxed);
            }
        }
        if ORIGINAL_SELECT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "SelectObject", select_object as *mut c_void)
            {
                ORIGINAL_SELECT.store(original as usize, Ordering::Relaxed);
            }
        }
        if ORIGINAL_CREATE_FONT.load(Ordering::Relaxed) != 0
            && ORIGINAL_GET_STOCK.load(Ordering::Relaxed) != 0
            && ORIGINAL_SELECT.load(Ordering::Relaxed) != 0
        {
            break;
        }
    }
    if ORIGINAL_GDIP_FONT.load(Ordering::Relaxed) == 0 {
        if let Ok(original) = MinHook::create_hook_api(
            "gdiplus.dll",
            "GdipCreateFontFromLogfontW",
            gdip_create_font_from_logfont_w as *mut c_void,
        ) {
            ORIGINAL_GDIP_FONT.store(original as usize, Ordering::Relaxed);
        }
    }
    (ORIGINAL_CREATE_FONT.load(Ordering::Relaxed) != 0) as usize
        + (ORIGINAL_GET_STOCK.load(Ordering::Relaxed) != 0) as usize
        + (ORIGINAL_SELECT.load(Ordering::Relaxed) != 0) as usize
        + (ORIGINAL_GDIP_FONT.load(Ordering::Relaxed) != 0) as usize
}

unsafe extern "system" fn gdip_create_font_from_logfont_w(
    dc: *mut c_void,
    logfont: *const LOGFONTW,
    font: *mut *mut c_void,
) -> i32 {
    let address = ORIGINAL_GDIP_FONT.load(Ordering::Relaxed);
    if address == 0 {
        return -1;
    }
    let original: GdipCreateFontFromLogfontWFn = std::mem::transmute(address);
    if logfont.is_null() {
        return original(dc, logfont, font);
    }
    let mut adjusted = *logfont;
    let _ = substitute(&mut adjusted, true);
    original(dc, &adjusted, font)
}

unsafe extern "system" fn select_object(dc: HDC, object: *mut c_void) -> *mut c_void {
    let address = ORIGINAL_SELECT.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: SelectObjectFn = std::mem::transmute(address);
    let window = WindowFromDC(dc) as HWND;
    if !window.is_null() && class_name(window).eq_ignore_ascii_case("VMwareStaticLink") {
        if let Some(replacement) = cjk_font_for_object(object) {
            return original(dc, replacement as *mut c_void);
        }
    }
    original(dc, object)
}

unsafe fn cjk_font_for_object(object: *mut c_void) -> Option<*mut c_void> {
    if object.is_null() {
        return None;
    }
    let mut current: LOGFONTW = std::mem::zeroed();
    if GetObjectW(
        object,
        std::mem::size_of::<LOGFONTW>() as i32,
        &mut current as *mut LOGFONTW as *mut c_void,
    ) <= 0
    {
        return None;
    }
    let face = wide_string(current.lfFaceName.as_ptr()).to_ascii_lowercase();
    if face.is_empty()
        || face.contains("yahei")
        || face.contains("simsun")
        || face.contains("jhenghei")
        || face.contains("simhei")
        || face.contains("symbol")
        || face.contains("mdl2")
    {
        return None;
    }
    let key = (
        current.lfHeight,
        current.lfWidth,
        current.lfWeight,
        current.lfItalic,
        current.lfQuality,
    );
    let cache = SELECT_FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().ok()?;
    if let Some(font) = cache.get(&key) {
        return Some(*font as *mut c_void);
    }
    let mut replacement = current;
    replacement.lfCharSet = windows_sys::Win32::Graphics::Gdi::DEFAULT_CHARSET;
    let preferred = crate::font_fallback::preferred_face();
    let limit = replacement.lfFaceName.len().saturating_sub(1);
    let length = preferred.len().min(limit);
    replacement.lfFaceName.fill(0);
    replacement.lfFaceName[..length].copy_from_slice(&preferred[..length]);
    let created = CreateFontIndirectW(&replacement);
    if created.is_null() {
        return None;
    }
    cache.insert(key, created as usize);
    crate::log("font_staticlink_substitute_active");
    Some(created as *mut c_void)
}

unsafe extern "system" fn get_stock_object(index: i32) -> *mut c_void {
    let address = ORIGINAL_GET_STOCK.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: GetStockObjectFn = std::mem::transmute(address);
    let slot = match index {
        SYSTEM_FONT => Some(0usize),
        SYSTEM_FIXED_FONT => Some(1),
        DEFAULT_GUI_FONT => Some(2),
        _ => None,
    };
    let Some(slot) = slot else {
        return original(index);
    };
    let cached = STOCK_FONTS[slot].load(Ordering::Relaxed);
    if cached != 0 {
        return cached as *mut c_void;
    }
    let stock = original(index);
    if stock.is_null() {
        return stock;
    }
    let mut logfont: LOGFONTW = std::mem::zeroed();
    if GetObjectW(
        stock,
        std::mem::size_of::<LOGFONTW>() as i32,
        &mut logfont as *mut LOGFONTW as *mut c_void,
    ) <= 0
    {
        return stock;
    }
    let original_face = wide_string(logfont.lfFaceName.as_ptr()).to_ascii_lowercase();
    if original_face.contains("yahei")
        || original_face.contains("simsun")
        || original_face.contains("jhenghei")
        || original_face.contains("simhei")
    {
        return stock;
    }
    // Preserve height/width/weight/quality: replacing a stock font with a
    // different size changes dialog units and the whole dialog geometry.
    let height = logfont.lfHeight;
    let width = logfont.lfWidth;
    let weight = logfont.lfWeight;
    let italic = logfont.lfItalic;
    let quality = logfont.lfQuality;
    let pitch = logfont.lfPitchAndFamily;
    let face = crate::font_fallback::preferred_face();
    logfont.lfHeight = height;
    logfont.lfWidth = width;
    logfont.lfWeight = weight;
    logfont.lfItalic = italic;
    logfont.lfQuality = quality;
    logfont.lfPitchAndFamily = pitch;
    logfont.lfCharSet = windows_sys::Win32::Graphics::Gdi::DEFAULT_CHARSET;
    let limit = logfont.lfFaceName.len().saturating_sub(1);
    let length = face.len().min(limit);
    logfont.lfFaceName.fill(0);
    logfont.lfFaceName[..length].copy_from_slice(&face[..length]);
    let created = create_font_indirect_w(&logfont);
    if created.is_null() {
        return stock;
    }
    STOCK_FONTS[slot].store(created as usize, Ordering::Relaxed);
    crate::log("font_stock_substitute_active");
    created
}

unsafe extern "system" fn create_font_indirect_w(logfont: *const LOGFONTW) -> *mut c_void {
    let address = ORIGINAL_CREATE_FONT.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateFontIndirectWFn = std::mem::transmute(address);
    if logfont.is_null() {
        return original(logfont);
    }
    let mut adjusted = *logfont;
    let changed = substitute(&mut adjusted, false);
    if changed && !LOGGED.swap(true, Ordering::Relaxed) {
        crate::log("font_substitute_active");
    }
    let pointer = if changed {
        &adjusted as *const LOGFONTW
    } else {
        logfont
    };
    original(pointer)
}

fn substitute(logfont: &mut LOGFONTW, include_dialog_faces: bool) -> bool {
    let face = wide_string(logfont.lfFaceName.as_ptr());
    if face.is_empty() {
        return false;
    }
    let lower = face.to_ascii_lowercase();
    if is_cjk_face(&lower) {
        return false;
    }
    if lower.contains("symbol")
        || lower.contains("mdl2")
        || lower.contains("marlett")
        || lower.contains("wingdings")
        || lower.contains("webdings")
        || lower.contains("emoji")
    {
        return false;
    }
    // Dialog templates use "MS Shell Dlg"/"Microsoft Sans Serif" for their
    // dialog-unit metrics.  Replacing those faces changes the average
    // character width (and therefore every control position/size), so leave
    // them alone; per-control fallback handles their CJK glyphs.
    if !(lower.contains("tahoma")
        || lower.contains("segoe ui")
        || lower.contains("arial")
        || lower.contains("calibri")
        || lower.contains("verdana")
        || (include_dialog_faces
            && (lower.contains("ms shell dlg") || lower.contains("microsoft sans serif"))))
    {
        return false;
    }
    let preferred = crate::font_fallback::preferred_face();
    let limit = logfont.lfFaceName.len().saturating_sub(1);
    let length = preferred.len().min(limit);
    logfont.lfFaceName.fill(0);
    logfont.lfFaceName[..length].copy_from_slice(&preferred[..length]);
    logfont.lfCharSet = windows_sys::Win32::Graphics::Gdi::DEFAULT_CHARSET;
    true
}

fn is_cjk_face(lower: &str) -> bool {
    lower.contains("yahei")
        || lower.contains("simsun")
        || lower.contains("jhenghei")
        || lower.contains("mingliu")
        || lower.contains("simhei")
}

unsafe fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

fn wide_string(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    while length < 32 && unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pointer, length) })
}
