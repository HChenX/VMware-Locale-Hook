//! Force the configured locale in legacy VMware child processes.
//!
//! vmnetcfg.exe calls vmwarebase!Locale_GetUserLanguage and Msg_SetLocale
//! without inheriting the parent's --locale argument. Probe those calls and
//! substitute the configured locale.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use minhook::MinHook;

static ORIGINAL_MSG_SET_LOCALE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_GET_USER_LANGUAGE: AtomicUsize = AtomicUsize::new(0);
static LOCALE_C: OnceLock<Vec<u8>> = OnceLock::new();
static LOGGED_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LOGGED_GET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

type MsgSetLocaleFn = unsafe extern "system" fn(*const u8) -> i32;
type GetUserLanguageFn = unsafe extern "system" fn() -> *const u8;

pub unsafe fn install() -> usize {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = exe
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !name.eq_ignore_ascii_case("vmnetcfg.exe") {
        return 0;
    }
    let locale = crate::configured_locale().unwrap_or_else(|| "zh_CN".to_string());
    let mut bytes = locale.into_bytes();
    bytes.push(0);
    let _ = LOCALE_C.set(bytes);
    let mut installed = 0usize;
    if ORIGINAL_MSG_SET_LOCALE.load(Ordering::Relaxed) == 0 {
        if let Ok(original) = MinHook::create_hook_api(
            "vmwarebase.dll",
            "Msg_SetLocale",
            msg_set_locale as *mut c_void,
        ) {
            ORIGINAL_MSG_SET_LOCALE.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    if ORIGINAL_GET_USER_LANGUAGE.load(Ordering::Relaxed) == 0 {
        if let Ok(original) = MinHook::create_hook_api(
            "vmwarebase.dll",
            "Locale_GetUserLanguage",
            get_user_language as *mut c_void,
        ) {
            ORIGINAL_GET_USER_LANGUAGE.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    installed
}

unsafe extern "system" fn msg_set_locale(locale: *const u8) -> i32 {
    let address = ORIGINAL_MSG_SET_LOCALE.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: MsgSetLocaleFn = std::mem::transmute(address);
    let value = read_c_string(locale);
    if !LOGGED_SET.swap(true, Ordering::Relaxed) {
        crate::log(&format!("msg_set_locale arg={value:?}"));
    }
    let forced = LOCALE_C.get().map_or(locale, |locale| locale.as_ptr());
    original(forced)
}

unsafe extern "system" fn get_user_language() -> *const u8 {
    let address = ORIGINAL_GET_USER_LANGUAGE.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null();
    }
    let original: GetUserLanguageFn = std::mem::transmute(address);
    let value = original();
    if !LOGGED_GET.swap(true, Ordering::Relaxed) {
        crate::log(&format!(
            "locale_get_user_language -> {:?}",
            read_c_string(value)
        ));
    }
    if let Some(locale) = LOCALE_C.get() {
        return locale.as_ptr();
    }
    value
}

unsafe fn read_c_string(pointer: *const u8) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut length = 0usize;
    while length < 128 && *pointer.add(length) != 0 {
        length += 1;
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(pointer, length)).into_owned()
}
