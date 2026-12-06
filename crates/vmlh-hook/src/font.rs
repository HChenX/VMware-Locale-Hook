//! Font compatibility for VMware's legacy Win32 dialogs.
//!
//! Dialogs created from `MS Shell Dlg 2` use an ANSI shell font that has no
//! CJK glyphs on many systems, so translated strings render as hollow boxes.
//! Substitute a CJK-capable UI font for shell-dialog faces only.

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Graphics::Gdi::{HFONT, LOGFONTW};
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;

const DEFAULT_CHARSET: u8 = 1;

static ORIGINAL_CREATE_FONT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_CREATE_FONT_INDIRECT: AtomicUsize = AtomicUsize::new(0);
static LOGGED: AtomicBool = AtomicBool::new(false);

type CreateFontWFn = unsafe extern "system" fn(
    i32,
    i32,
    i32,
    i32,
    i32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    *const u16,
) -> HFONT;
type CreateFontIndirectWFn = unsafe extern "system" fn(*const LOGFONTW) -> HFONT;

/// Install the GDI font detours. Returns the number of hooks created.
pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    for dll in ["gdi32full.dll", "gdi32.dll"] {
        if ORIGINAL_CREATE_FONT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) =
                MinHook::create_hook_api(dll, "CreateFontW", create_font_w as *mut c_void)
            {
                ORIGINAL_CREATE_FONT.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if ORIGINAL_CREATE_FONT_INDIRECT.load(Ordering::Relaxed) == 0 {
            if let Ok(original) = MinHook::create_hook_api(
                dll,
                "CreateFontIndirectW",
                create_font_indirect_w as *mut c_void,
            ) {
                ORIGINAL_CREATE_FONT_INDIRECT.store(original as usize, Ordering::Relaxed);
                installed += 1;
            }
        }
        if installed >= 2 {
            break;
        }
    }
    installed
}

unsafe extern "system" fn create_font_indirect_w(pointer: *const LOGFONTW) -> HFONT {
    let address = ORIGINAL_CREATE_FONT_INDIRECT.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateFontIndirectWFn = std::mem::transmute(address);
    if pointer.is_null() {
        return original(pointer);
    }
    let mut logfont = *pointer;
    if is_shell_face(&logfont.lfFaceName) {
        let original_face = wide_string(logfont.lfFaceName.as_ptr());
        let face = preferred_face();
        set_face(&mut logfont.lfFaceName, &face);
        logfont.lfCharSet = DEFAULT_CHARSET;
        log_once(&format!(
            "font_substitute indirect from={} to={}",
            original_face,
            wide_string(face.as_ptr())
        ));
        return original(&logfont);
    }
    original(pointer)
}

unsafe extern "system" fn create_font_w(
    height: i32,
    width: i32,
    escapement: i32,
    orientation: i32,
    weight: i32,
    italic: u32,
    underline: u32,
    strike_out: u32,
    char_set: u32,
    out_precision: u32,
    clip_precision: u32,
    quality: u32,
    pitch_and_family: u32,
    face: *const u16,
) -> HFONT {
    let address = ORIGINAL_CREATE_FONT.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateFontWFn = std::mem::transmute(address);
    if !face.is_null() {
        let name = wide_string(face);
        if is_shell_face_name(&name) {
            let replacement = preferred_face();
            log_once(&format!(
                "font_substitute direct from={} to={}",
                name,
                wide_string(replacement.as_ptr())
            ));
            return original(
                height,
                width,
                escapement,
                orientation,
                weight,
                italic,
                underline,
                strike_out,
                DEFAULT_CHARSET as u32,
                out_precision,
                clip_precision,
                quality,
                pitch_and_family,
                replacement.as_ptr(),
            );
        }
    }
    original(
        height,
        width,
        escapement,
        orientation,
        weight,
        italic,
        underline,
        strike_out,
        char_set,
        out_precision,
        clip_precision,
        quality,
        pitch_and_family,
        face,
    )
}

fn is_shell_face(face: &[u16; 32]) -> bool {
    is_shell_face_name(&wide_string(face.as_ptr()))
}

fn is_shell_face_name(name: &str) -> bool {
    ["MS Shell Dlg 2", "MS Shell Dlg", "MS Sans Serif"]
        .iter()
        .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

fn preferred_face() -> Vec<u16> {
    let windows = windows_directory();
    let candidates = [
        ("msyh.ttc", "Microsoft YaHei UI"),
        ("msyh.ttf", "Microsoft YaHei"),
        ("simsun.ttc", "SimSun"),
    ];
    for (file, face) in candidates {
        if windows.join("Fonts").join(file).is_file() {
            return wide_nul(face);
        }
    }
    wide_nul("Microsoft YaHei UI")
}

fn windows_directory() -> PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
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

fn log_once(message: &str) {
    if !LOGGED.swap(true, Ordering::Relaxed) {
        crate::log(message);
    }
}
