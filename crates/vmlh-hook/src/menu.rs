//! Translate native menu item strings before Windows measures the menu.
//!
//! Translating in DrawText/DrawTextEx would leave menu metrics based on the
//! English text, causing clipped or misaligned labels. These hooks run at
//! insertion/load time so menu widths are computed from the Chinese text.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMenuItemCount, GetMenuItemInfoW, HMENU, MENUITEMINFOW, MFT_BITMAP, MFT_OWNERDRAW,
    MFT_SEPARATOR, MF_BITMAP, MF_OWNERDRAW, MF_SEPARATOR, MIIM_FTYPE, MIIM_STRING, MIIM_SUBMENU,
};

const MENUITEMINFO_SIZE: u32 = std::mem::size_of::<MENUITEMINFOW>() as u32;

type ModifyMenuWFn = unsafe extern "system" fn(HMENU, u32, u32, usize, *const u16) -> i32;
type InsertMenuWFn = unsafe extern "system" fn(HMENU, u32, u32, usize, *const u16) -> i32;
type AppendMenuWFn = unsafe extern "system" fn(HMENU, u32, usize, *const u16) -> i32;
type InsertMenuItemWFn = unsafe extern "system" fn(HMENU, u32, i32, *const MENUITEMINFOW) -> i32;
type SetMenuItemInfoWFn = unsafe extern "system" fn(HMENU, u32, i32, *const MENUITEMINFOW) -> i32;
type LoadMenuWFn = unsafe extern "system" fn(HMODULE, *const u16) -> HMENU;

static ORIGINAL_MODIFY: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_INSERT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_APPEND: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_INSERT_ITEM: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_ITEM: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_LOAD_MENU: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn install() -> usize {
    let mut installed = 0usize;
    for (name, detour, slot) in [
        (
            "ModifyMenuW",
            modify_menu_w as *mut c_void,
            &ORIGINAL_MODIFY,
        ),
        (
            "InsertMenuW",
            insert_menu_w as *mut c_void,
            &ORIGINAL_INSERT,
        ),
        (
            "AppendMenuW",
            append_menu_w as *mut c_void,
            &ORIGINAL_APPEND,
        ),
        (
            "InsertMenuItemW",
            insert_menu_item_w as *mut c_void,
            &ORIGINAL_INSERT_ITEM,
        ),
        (
            "SetMenuItemInfoW",
            set_menu_item_info_w as *mut c_void,
            &ORIGINAL_SET_ITEM,
        ),
        ("LoadMenuW", load_menu_w as *mut c_void, &ORIGINAL_LOAD_MENU),
    ] {
        if let Ok(original) = MinHook::create_hook_api("user32.dll", name, detour) {
            slot.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
    }
    installed
}

/// Menu creation flags describe the item as text when none of the alternative
/// types is present.  MF_STRING is zero, so it cannot be used as a bit test.
fn is_menu_text(flags: u32) -> bool {
    flags & (MF_SEPARATOR | MF_BITMAP | MF_OWNERDRAW) == 0
}

/// MFT_STRING is zero as well; string items are the ones without another type.
fn is_string_type(f_type: u32) -> bool {
    f_type & (MFT_SEPARATOR | MFT_BITMAP | MFT_OWNERDRAW) == 0
}

unsafe fn translated(value: *const u16) -> Option<Vec<u16>> {
    if value.is_null() {
        return None;
    }
    crate::text_bridge::translate_wide(value, -1)
}

unsafe extern "system" fn modify_menu_w(
    menu: HMENU,
    position: u32,
    flags: u32,
    id: usize,
    value: *const u16,
) -> i32 {
    let address = ORIGINAL_MODIFY.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: ModifyMenuWFn = std::mem::transmute(address);
    if is_menu_text(flags) {
        if let Some(text) = translated(value) {
            return original(menu, position, flags, id, text.as_ptr());
        }
    }
    original(menu, position, flags, id, value)
}

unsafe extern "system" fn insert_menu_w(
    menu: HMENU,
    position: u32,
    flags: u32,
    id: usize,
    value: *const u16,
) -> i32 {
    let address = ORIGINAL_INSERT.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: InsertMenuWFn = std::mem::transmute(address);
    if is_menu_text(flags) {
        if let Some(text) = translated(value) {
            return original(menu, position, flags, id, text.as_ptr());
        }
    }
    original(menu, position, flags, id, value)
}

unsafe extern "system" fn append_menu_w(
    menu: HMENU,
    flags: u32,
    id: usize,
    value: *const u16,
) -> i32 {
    let address = ORIGINAL_APPEND.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: AppendMenuWFn = std::mem::transmute(address);
    if is_menu_text(flags) {
        if let Some(text) = translated(value) {
            return original(menu, flags, id, text.as_ptr());
        }
    }
    original(menu, flags, id, value)
}

unsafe fn translated_item(info: *const MENUITEMINFOW) -> Option<(Vec<u16>, usize)> {
    if info.is_null() {
        return None;
    }
    let info_ref = &*info;
    if info_ref.fMask & MIIM_STRING == 0 {
        return None;
    }
    // fType is only meaningful when the caller asked for it.
    if info_ref.fMask & MIIM_FTYPE != 0 && !is_string_type(info_ref.fType) {
        return None;
    }
    if info_ref.dwTypeData.is_null() {
        return None;
    }
    // With cch != 0 dwTypeData points at a caller-owned buffer of exactly cch
    // characters; with cch == 0 it is a NUL-terminated string.
    let count = if info_ref.cch == 0 {
        -1
    } else {
        i32::try_from(info_ref.cch).ok()?
    };
    let text = crate::text_bridge::translate_wide(info_ref.dwTypeData, count)?;
    let length = text.len().saturating_sub(1);
    Some((text, length))
}

unsafe extern "system" fn insert_menu_item_w(
    menu: HMENU,
    position: u32,
    by_position: i32,
    info: *const MENUITEMINFOW,
) -> i32 {
    let address = ORIGINAL_INSERT_ITEM.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: InsertMenuItemWFn = std::mem::transmute(address);
    if let Some((text, length)) = translated_item(info) {
        let mut copy = *info;
        copy.dwTypeData = text.as_ptr() as *mut u16;
        copy.cch = length as u32;
        return original(menu, position, by_position, &copy);
    }
    original(menu, position, by_position, info)
}

unsafe extern "system" fn set_menu_item_info_w(
    menu: HMENU,
    position: u32,
    by_position: i32,
    info: *const MENUITEMINFOW,
) -> i32 {
    let address = ORIGINAL_SET_ITEM.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetMenuItemInfoWFn = std::mem::transmute(address);
    if let Some((text, length)) = translated_item(info) {
        let mut copy = *info;
        copy.dwTypeData = text.as_ptr() as *mut u16;
        copy.cch = length as u32;
        return original(menu, position, by_position, &copy);
    }
    original(menu, position, by_position, info)
}

unsafe fn translate_menu(menu: HMENU) {
    if menu.is_null() {
        return;
    }
    let count = GetMenuItemCount(menu);
    for position in 0..count.max(0) as u32 {
        // A NULL dwTypeData reports the text length in cch without returning
        // a pointer into the menu's own storage.
        let mut info: MENUITEMINFOW = std::mem::zeroed();
        info.cbSize = MENUITEMINFO_SIZE;
        info.fMask = MIIM_STRING | MIIM_SUBMENU | MIIM_FTYPE;
        if GetMenuItemInfoW(menu, position, 1, &mut info) == 0 {
            continue;
        }
        if !info.hSubMenu.is_null() {
            translate_menu(info.hSubMenu);
        }
        if !is_string_type(info.fType) {
            continue;
        }
        let length = info.cch as usize;
        if length > 32768 {
            continue;
        }
        let text = if length == 0 {
            // Some implementations return the item's own string rather than
            // reporting a length when cch is zero.
            if info.dwTypeData.is_null() {
                continue;
            }
            crate::text_bridge::translate_wide(info.dwTypeData, -1)
        } else {
            let mut buffer = vec![0u16; length + 1];
            info.dwTypeData = buffer.as_mut_ptr();
            info.cch = buffer.len() as u32;
            if GetMenuItemInfoW(menu, position, 1, &mut info) == 0 {
                continue;
            }
            let length = (info.cch as usize).min(buffer.len());
            crate::text_bridge::translate_wide(buffer.as_ptr(), length as i32)
        };
        let Some(text) = text else {
            continue;
        };

        let address = ORIGINAL_SET_ITEM.load(Ordering::Relaxed);
        if address == 0 {
            continue;
        }
        let original: SetMenuItemInfoWFn = std::mem::transmute(address);
        let mut update: MENUITEMINFOW = std::mem::zeroed();
        update.cbSize = MENUITEMINFO_SIZE;
        update.fMask = MIIM_STRING;
        update.dwTypeData = text.as_ptr() as *mut u16;
        update.cch = text.len().saturating_sub(1) as u32;
        original(menu, position, 1, &update);
    }
}

unsafe extern "system" fn load_menu_w(module: HMODULE, name: *const u16) -> HMENU {
    let address = ORIGINAL_LOAD_MENU.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: LoadMenuWFn = std::mem::transmute(address);
    let menu = original(module, name);
    if !menu.is_null() {
        translate_menu(menu);
    }
    menu
}
