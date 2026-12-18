//! Translate string items stored in legacy ComboBox controls.
//!
//! Windows' stock ComboBox dropdown (`ComboLBox`) paints item strings through
//! an internal USER32 path that does not reach the hooked DrawText/TextOut
//! exports. Translating the label at `CB_ADDSTRING` / `CB_INSERTSTRING` time
//! keeps the closed selection and the popup list consistent.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDlgCtrlID, GetParent, GetWindowLongW, GWL_STYLE,
};

use crate::text_bridge;

const CB_ADDSTRING: u32 = 0x0143;
const CB_INSERTSTRING: u32 = 0x014A;
const CB_FINDSTRING: u32 = 0x014C;
const CB_SELECTSTRING: u32 = 0x014D;
const CB_FINDSTRINGEXACT: u32 = 0x0158;
const CBS_OWNERDRAWFIXED: i32 = 0x0010;
const CBS_OWNERDRAWVARIABLE: i32 = 0x0020;
const CBS_HASSTRINGS: i32 = 0x0200;

// Stored ComboBox strings are observable by the application through messages
// such as CB_GETLBTEXT and WM_GETTEXT.  Only translate known VMware UI option
// controls whose item list is fixed UI text, never data-bearing ComboBoxes.
const UI_OPTION_COMBO_IDS: [i32; 2] = [30158, 30161]; // Preferences > Priority

static ORIGINAL_SEND_MESSAGE_W: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SEND_MESSAGE_A: AtomicUsize = AtomicUsize::new(0);

type SendMessageWFn = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;
type SendMessageAFn = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    if ORIGINAL_SEND_MESSAGE_W.load(Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api("user32.dll", "SendMessageW", send_message_w as *mut c_void)
        {
            ORIGINAL_SEND_MESSAGE_W.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    if ORIGINAL_SEND_MESSAGE_A.load(Ordering::Relaxed) == 0 {
        if let Ok(original) =
            MinHook::create_hook_api("user32.dll", "SendMessageA", send_message_a as *mut c_void)
        {
            ORIGINAL_SEND_MESSAGE_A.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    installed
}

fn combo_items_are_strings(style: i32) -> bool {
    let owner_drawn = style & (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) != 0;
    !owner_drawn || style & CBS_HASSTRINGS != 0
}

fn is_ui_option_combo_id(control_id: i32) -> bool {
    UI_OPTION_COMBO_IDS.contains(&control_id)
}

unsafe fn is_combo(window: *mut c_void) -> bool {
    if window.is_null() {
        return false;
    }
    let mut buffer = [0u16; 64];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    if length <= 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buffer[..length as usize]).to_ascii_lowercase();
    if !class.contains("combobox")
        || !combo_items_are_strings(GetWindowLongW(window, GWL_STYLE))
        || !is_ui_option_combo_id(GetDlgCtrlID(window))
    {
        return false;
    }
    let parent = GetParent(window);
    if parent.is_null() {
        return false;
    }
    let parent_length = GetClassNameW(parent, buffer.as_mut_ptr(), buffer.len() as i32);
    parent_length > 0
        && String::from_utf16_lossy(&buffer[..parent_length as usize])
            .eq_ignore_ascii_case("#32770")
}

fn is_combo_text_message(message: u32) -> bool {
    matches!(
        message,
        CB_ADDSTRING | CB_INSERTSTRING | CB_FINDSTRING | CB_SELECTSTRING | CB_FINDSTRINGEXACT
    )
}

unsafe extern "system" fn send_message_w(
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let address = ORIGINAL_SEND_MESSAGE_W.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SendMessageWFn = std::mem::transmute(address);
    if is_combo_text_message(message) && lparam != 0 && is_combo(window) {
        if let Some(translated) = text_bridge::translate_wide(lparam as *const u16, -1) {
            return original(window, message, wparam, translated.as_ptr() as isize);
        }
    }
    original(window, message, wparam, lparam)
}

unsafe extern "system" fn send_message_a(
    window: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let address = ORIGINAL_SEND_MESSAGE_A.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SendMessageAFn = std::mem::transmute(address);
    if is_combo_text_message(message) && lparam != 0 && is_combo(window) {
        if let Some(translated) = text_bridge::translate_ansi(lparam as *const u8) {
            return original(window, message, wparam, translated.as_ptr() as isize);
        }
    }
    original(window, message, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_drawn_combos_without_strings_are_excluded() {
        assert!(combo_items_are_strings(0x0003));
        assert!(combo_items_are_strings(0x0003 | CBS_HASSTRINGS));
        assert!(!combo_items_are_strings(0x0003 | CBS_OWNERDRAWFIXED));
        assert!(!combo_items_are_strings(0x0003 | CBS_OWNERDRAWVARIABLE));
        assert!(combo_items_are_strings(
            0x0003 | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS
        ));
        assert!(combo_items_are_strings(0x5003_0203));
    }

    #[test]
    fn only_identified_ui_option_combos_are_translated() {
        assert!(is_ui_option_combo_id(30158)); // Grabbed input priority
        assert!(is_ui_option_combo_id(30161)); // Ungrabbed input priority
        assert!(!is_ui_option_combo_id(30157));
        assert!(!is_ui_option_combo_id(8003)); // WUI page values use catalog text
        assert!(!is_ui_option_combo_id(0));
    }
}
