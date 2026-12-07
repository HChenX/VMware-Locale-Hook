//! Deferred processing for controls created after their dialog is active.
//!
//! Several legacy pages are created lazily on a tab switch.  Those controls
//! never pass through the dialog activation walk, so schedule a one-shot
//! repair after CreateWindowExW returns (the HWND and its text are valid).

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Foundation::{HINSTANCE, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DLGPROC, DLGTEMPLATE, GetClassNameW, SWP_SHOWWINDOW,
};

const SW_HIDE: i32 = 0;

static ORIGINAL_CREATE_WINDOW: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SET_WINDOW_POS: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SHOW_WINDOW: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_CREATE_DIALOG_INDIRECT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_CREATE_DIALOG: AtomicUsize = AtomicUsize::new(0);

type CreateDialogIndirectParamWFn = unsafe extern "system" fn(
    HINSTANCE,
    *const DLGTEMPLATE,
    HWND,
    DLGPROC,
    LPARAM,
) -> HWND;
type CreateDialogParamWFn =
    unsafe extern "system" fn(HINSTANCE, *const u16, HWND, DLGPROC, LPARAM) -> HWND;

type SetWindowPosFn =
    unsafe extern "system" fn(HWND, HWND, i32, i32, i32, i32, u32) -> i32;
type ShowWindowFn = unsafe extern "system" fn(HWND, i32) -> i32;

type CreateWindowExWFn = unsafe extern "system" fn(
    u32,
    *const u16,
    *const u16,
    u32,
    i32,
    i32,
    i32,
    i32,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
) -> HWND;

pub unsafe fn install() -> usize {
    if ORIGINAL_CREATE_WINDOW.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    let mut installed = 0usize;
    match MinHook::create_hook_api(
        "user32.dll",
        "CreateWindowExW",
        create_window_ex_w as *mut c_void,
    ) {
        Ok(original) => {
            ORIGINAL_CREATE_WINDOW.store(original as usize, Ordering::Relaxed);
            installed += 1;
        }
        Err(_) => {}
    }
    // XUI hosts sometimes resize a tab button after it was created.  Observe
    // the final size and schedule a layout pass for the owning strip/dialog.
    if let Ok(original) = MinHook::create_hook_api(
        "user32.dll",
        "SetWindowPos",
        set_window_pos as *mut c_void,
    ) {
        ORIGINAL_SET_WINDOW_POS.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    if let Ok(original) =
        MinHook::create_hook_api("user32.dll", "ShowWindow", show_window as *mut c_void)
    {
        ORIGINAL_SHOW_WINDOW.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    if let Ok(original) = MinHook::create_hook_api(
        "user32.dll",
        "CreateDialogIndirectParamW",
        create_dialog_indirect_param_w as *mut c_void,
    ) {
        ORIGINAL_CREATE_DIALOG_INDIRECT.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    if let Ok(original) = MinHook::create_hook_api(
        "user32.dll",
        "CreateDialogParamW",
        create_dialog_param_w as *mut c_void,
    ) {
        ORIGINAL_CREATE_DIALOG.store(original as usize, Ordering::Relaxed);
        installed += 1;
    }
    installed
}

unsafe fn after_dialog_created(dialog: HWND) {
    if dialog.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    // Never force a synchronous redraw here: dialog managers can still be
    // creating pages/tabs, and forcing paints shows multiple layers then blank.
    crate::layout::schedule(dialog);
}

unsafe extern "system" fn create_dialog_indirect_param_w(
    instance: HINSTANCE,
    template: *const DLGTEMPLATE,
    parent: HWND,
    procedure: DLGPROC,
    parameter: LPARAM,
) -> HWND {
    let address = ORIGINAL_CREATE_DIALOG_INDIRECT.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateDialogIndirectParamWFn = std::mem::transmute(address);
    let dialog = original(instance, template, parent, procedure, parameter);
    after_dialog_created(dialog);
    dialog
}

unsafe extern "system" fn create_dialog_param_w(
    instance: HINSTANCE,
    template: *const u16,
    parent: HWND,
    procedure: DLGPROC,
    parameter: LPARAM,
) -> HWND {
    let address = ORIGINAL_CREATE_DIALOG.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateDialogParamWFn = std::mem::transmute(address);
    let dialog = original(instance, template, parent, procedure, parameter);
    after_dialog_created(dialog);
    dialog
}

unsafe extern "system" fn show_window(window: HWND, command: i32) -> i32 {
    let address = ORIGINAL_SHOW_WINDOW.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: ShowWindowFn = std::mem::transmute(address);
    let name = class_name(window);
    let result = original(window, command);
    if !crate::dialogs::in_message_box() && !crate::layout::in_layout() {
        if name.eq_ignore_ascii_case("#32770") && command != SW_HIDE {
            crate::window_registry::discover_show(window);
        } else if name.eq_ignore_ascii_case("CNoFlickerButton")
            || name.eq_ignore_ascii_case("VMwareStaticLink")
        {
            crate::layout::schedule_window(window);
        }
    }
    result
}

unsafe extern "system" fn set_window_pos(
    window: HWND,
    insert_after: HWND,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: u32,
) -> i32 {
    let address = ORIGINAL_SET_WINDOW_POS.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: SetWindowPosFn = std::mem::transmute(address);
    let name = class_name(window);
    let result = original(window, insert_after, x, y, width, height, flags);
    if result != 0 && !crate::dialogs::in_message_box() && !crate::layout::in_layout() {
        // Only show transitions trigger a repair.  Scheduling on every button
        // or control resize creates a layout storm and blank pages during
        // wizard/property-sheet transitions.
        if name.eq_ignore_ascii_case("#32770") {
            if flags & SWP_SHOWWINDOW != 0 {
                crate::window_registry::discover_show(window);
            } else {
                crate::window_registry::discover_geometry(window);
            }
        }
    }
    result
}

unsafe extern "system" fn create_window_ex_w(
    ex_style: u32,
    class: *const u16,
    title: *const u16,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: *mut c_void,
    menu: *mut c_void,
    instance: *mut c_void,
    param: *mut c_void,
) -> HWND {
    let address = ORIGINAL_CREATE_WINDOW.load(Ordering::Relaxed);
    if address == 0 {
        return std::ptr::null_mut();
    }
    let original: CreateWindowExWFn = std::mem::transmute(address);
    // `class` may be an integer atom (MAKEINTATOM), not a string pointer.
    // Dereferencing an atom would crash the host process; only translate the
    // title when a real class string is supplied.  Dialog templates and atom
    // classes are handled after creation by apply_dialog/apply_to_window.
    let class_text = if !class.is_null() && (class as usize) > 0xFFFF {
        crate::wide_string(class)
    } else {
        String::new()
    };
    let lower = class_text.to_ascii_lowercase();
    let translate_title = matches!(
        lower.as_str(),
        "static" | "button" | "syslink" | "vmwarestaticlink" | "#32770"
    );
    let translated = if translate_title && !title.is_null() {
        crate::text_bridge::translate_wide(title, -1)
    } else {
        None
    };
    let title_pointer = translated
        .as_ref()
        .map(|value| value.as_ptr())
        .unwrap_or(title);
    let window = original(
        ex_style,
        class,
        title_pointer,
        style,
        x,
        y,
        width,
        height,
        parent,
        menu,
        instance,
        param,
    );
    if !window.is_null() && !crate::dialogs::in_message_box() {
        let name = class_name(window);
        if name.eq_ignore_ascii_case("#32770") {
            crate::window_registry::discover_show(window);
        } else if name.eq_ignore_ascii_case("VMwareStaticLink")
            || name.eq_ignore_ascii_case("Static")
            || name.eq_ignore_ascii_case("Button")
            || name.eq_ignore_ascii_case("SysLink")
            || name.eq_ignore_ascii_case("CNoFlickerButton")
        {
            crate::layout::schedule_window(window);
        }
    }
    window
}

unsafe fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}