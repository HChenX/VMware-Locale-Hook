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
    GetMenuItemCount, GetMenuItemInfoW, HMENU, MENUITEMINFOW, MFT_SEPARATOR, MFT_STRING,
    MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, MIIM_SUBMENU,
};

const MF_STRING: u32 = 0x0000;
const MF_POPUP: u32 = 0x0010;
const MF_SEPARATOR: u32 = 0x0800;
const MF_BITMAP: u32 = 0x0004;
const MF_OWNERDRAW: u32 = 0x0100;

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
    for (name, detour) in [
        ("ModifyMenuW", modify_menu_w as *mut c_void),
        ("InsertMenuW", insert_menu_w as *mut c_void),
        ("AppendMenuW", append_menu_w as *mut c_void),
        ("InsertMenuItemW", insert_menu_item_w as *mut c_void),
        ("SetMenuItemInfoW", set_menu_item_info_w as *mut c_void),
        ("LoadMenuW", load_menu_w as *mut c_void),
    ] {
        if let Ok(original) = MinHook::create_hook_api("user32.dll", name, detour) {
            match name {
                "ModifyMenuW" => ORIGINAL_MODIFY.store(original as usize, Ordering::Relaxed),
                "InsertMenuW" => ORIGINAL_INSERT.store(original as usize, Ordering::Relaxed),
                "AppendMenuW" => ORIGINAL_APPEND.store(original as usize, Ordering::Relaxed),
                "InsertMenuItemW" => {
                    ORIGINAL_INSERT_ITEM.store(original as usize, Ordering::Relaxed)
                }
                "SetMenuItemInfoW" => ORIGINAL_SET_ITEM.store(original as usize, Ordering::Relaxed),
                _ => ORIGINAL_LOAD_MENU.store(original as usize, Ordering::Relaxed),
            }
            installed += 1;
        }
    }
    installed
}

fn is_text_item(flags: u32) -> bool {
    flags & (MF_POPUP | MF_SEPARATOR | MF_BITMAP | MF_OWNERDRAW) == 0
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
    if is_text_item(flags) {
        if let Some(text) = translated(value) {
            return original(menu, position, flags | MF_STRING, id, text.as_ptr());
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
    if is_text_item(flags) {
        if let Some(text) = translated(value) {
            return original(menu, position, flags | MF_STRING, id, text.as_ptr());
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
    if is_text_item(flags) {
        if let Some(text) = translated(value) {
            return original(menu, flags | MF_STRING, id, text.as_ptr());
        }
    }
    original(menu, flags, id, value)
}

unsafe fn translated_item(info: *const MENUITEMINFOW) -> Option<(Vec<u16>, usize)> {
    if info.is_null() {
        return None;
    }
    let info_ref = &*info;
    let has_text = info_ref.fMask & MIIM_STRING != 0
        || (info_ref.fMask & MIIM_FTYPE != 0 && info_ref.fType & MFT_STRING != 0);
    if !has_text || info_ref.fType & MFT_SEPARATOR != 0 || info_ref.dwTypeData.is_null() {
        return None;
    }
    let text = crate::text_bridge::translate_wide(info_ref.dwTypeData, -1)?;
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
        copy.fMask |= MIIM_STRING;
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
        copy.fMask |= MIIM_STRING;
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
        let mut info: MENUITEMINFOW = std::mem::zeroed();
        info.fMask = MIIM_STRING | MIIM_SUBMENU | MIIM_ID | MIIM_FTYPE | MIIM_STATE;
        if GetMenuItemInfoW(menu, position, 1, &mut info) == 0 {
            continue;
        }
        if !info.hSubMenu.is_null() {
            translate_menu(info.hSubMenu);
        }
        if info.fType & MFT_STRING == 0 || info.fType & MFT_SEPARATOR != 0 {
            continue;
        }
        let mut buffer = [0u16; 512];
        info.dwTypeData = buffer.as_mut_ptr();
        info.cch = buffer.len() as u32;
        if GetMenuItemInfoW(menu, position, 1, &mut info) == 0 || info.cch == 0 {
            continue;
        }
        let current = std::slice::from_raw_parts(buffer.as_ptr(), info.cch as usize);
        if let Some(text) = crate::text_bridge::translate_wide(current.as_ptr(), current.len() as i32)
        {
            info.dwTypeData = text.as_ptr() as *mut u16;
            info.cch = text.len().saturating_sub(1) as u32;
            info.fMask = MIIM_STRING;
            let address = ORIGINAL_SET_ITEM.load(Ordering::Relaxed);
            if address != 0 {
                let original: SetMenuItemInfoWFn = std::mem::transmute(address);
                original(menu, position, 1, &info);
            }
        }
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
