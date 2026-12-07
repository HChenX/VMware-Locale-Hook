//! Shared font and UTF-16 helpers used by the text hooks.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

pub(crate) fn contains_cjk(text: &[u16]) -> bool {
    text.iter().any(|value| {
        matches!(
            *value,
            0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )
    })
}

pub(crate) fn is_cjk_face(face: &[u16; 32]) -> bool {
    let name = wide_string(face.as_ptr()).to_ascii_lowercase();
    ["yahei", "simsun", "jhenghei", "mingliu", "simhei"]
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

pub(crate) fn set_face(target: &mut [u16; 32], face: &[u16]) {
    target.fill(0);
    let limit = target.len().saturating_sub(1);
    let length = face.len().min(limit);
    target[..length].copy_from_slice(&face[..length]);
}

pub(crate) fn wide_string(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    while length < 32768 && unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(pointer, length) })
}

pub(crate) fn wide_nul(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn windows_directory() -> PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe {
        windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        )
    } as usize;
    // A too-small buffer makes the API return the required size, which can be
    // larger than the local buffer; never slice past it.
    if length == 0 || length > buffer.len() {
        return PathBuf::from(".");
    }
    PathBuf::from(String::from_utf16_lossy(&buffer[..length]))
}
