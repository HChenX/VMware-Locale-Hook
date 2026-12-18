//! Window discovery and targeted repair for composite (nested-dialog) UIs.
//!
//! VMware wizards use an outer #32770 with a nested #32770 page.  In some builds
//! the nested page is first in the sibling Z-order and overlaps the button row,
//! painting over it and swallowing input.  The repair is deliberately narrow:
//! only a nested #32770 page that actually covers visible Buttons is clamped and
//! sent behind the button row.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, MapWindowPoints};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetParent, GetWindow, GetWindowRect, IsChild, IsWindowVisible, SetWindowPos,
    GW_CHILD, GW_HWNDNEXT, HWND_BOTTOM, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER,
};

thread_local! {
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static TOP_SIZES: RefCell<HashMap<isize, (i32, i32)>> = RefCell::new(HashMap::new());
}

struct BusyGuard;

impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.with(|value| value.set(false));
    }
}

fn enter_busy() -> Option<BusyGuard> {
    if BUSY.with(Cell::get) {
        return None;
    }
    BUSY.with(|value| value.set(true));
    Some(BusyGuard)
}

fn is_nested_dialog(parent_class: &str, is_child: bool) -> bool {
    is_child && parent_class.eq_ignore_ascii_case("#32770")
}

/// `GetParent` returns the owner for an owned top-level popup. Only a real
/// child window is a nested property page; an owned dialog such as DHCP
/// Settings must keep screen coordinates and its normal Z-order.
unsafe fn is_nested_page(parent: HWND, window: HWND) -> bool {
    !parent.is_null() && IsChild(parent, window) != 0 && is_nested_dialog(&class_name(parent), true)
}

/// Called after a dialog is shown or created.
pub unsafe fn discover_show(window: HWND) {
    if window.is_null() {
        return;
    }
    let class = class_name(window);
    if !class.eq_ignore_ascii_case("#32770") {
        return;
    }
    let parent = GetParent(window);
    if is_nested_page(parent, window) {
        fix_composite_page(parent, window);
    } else {
        TOP_SIZES.with(|sizes| {
            let mut sizes = sizes.borrow_mut();
            let mut rect: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut rect);
            sizes.insert(
                window as isize,
                (rect.right - rect.left, rect.bottom - rect.top),
            );
        });
        repair_nested_pages(window);
        crate::layout::schedule(window);
    }
}

/// Called after ShowWindow/SetWindowPos/MoveWindow.  Geometry changes are only
/// used to repair an already-overlapping composite page; they do not schedule a
/// general layout pass, which would create a layout storm.
pub unsafe fn discover_geometry(window: HWND) {
    if window.is_null() {
        return;
    }
    if !class_name(window).eq_ignore_ascii_case("#32770") {
        return;
    }
    if crate::layout::in_layout() {
        return;
    }
    let parent = GetParent(window);
    if is_nested_page(parent, window) {
        fix_composite_page(parent, window);
        return;
    }
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(window, &mut rect) == 0 {
        return;
    }
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let changed = TOP_SIZES.with(|sizes| {
        let mut sizes = sizes.borrow_mut();
        match sizes.get(&(window as isize)) {
            Some(previous)
                if (previous.0 - size.0).abs() <= 2 && (previous.1 - size.1).abs() <= 2 =>
            {
                false
            }
            _ => {
                sizes.insert(window as isize, size);
                true
            }
        }
    });
    if changed {
        crate::layout::schedule(window);
    }
}

pub unsafe fn repair_nested_pages(dialog: HWND) {
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if class_name(child).eq_ignore_ascii_case("#32770") {
            fix_composite_page(dialog, child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

unsafe fn fix_composite_page(parent: HWND, page: HWND) {
    if !is_nested_page(parent, page) {
        return;
    }
    let Some(_guard) = enter_busy() else {
        return;
    };
    if IsWindowVisible(page) == 0 || IsWindowVisible(parent) == 0 {
        return;
    }
    let page_rect = rect_in_parent(page, parent);
    if page_rect.bottom <= page_rect.top || page_rect.right <= page_rect.left {
        return;
    }

    // Collect first, reorder afterwards.  Reordering while walking GW_HWNDNEXT
    // can cycle forever because the sibling links change under the cursor.
    let mut buttons: Vec<(HWND, RECT)> = Vec::new();
    let mut button = GetWindow(parent, GW_CHILD);
    let mut button_top = i32::MAX;
    while !button.is_null() {
        if IsWindowVisible(button) != 0 && class_name(button).eq_ignore_ascii_case("Button") {
            let rect = rect_in_parent(button, parent);
            if rect.bottom > page_rect.top && rect.top < page_rect.bottom + 8 {
                button_top = button_top.min(rect.top);
                buttons.push((button, rect));
            }
        }
        button = GetWindow(button, GW_HWNDNEXT);
    }
    if button_top == i32::MAX || page_rect.bottom <= button_top - 4 {
        return;
    }
    // Clamping to the button row only makes sense if a usable page area is
    // left above it.
    let target_height = button_top - 6 - page_rect.top;
    if target_height <= 32 {
        return;
    }

    SetWindowPos(
        page,
        std::ptr::null_mut(),
        page_rect.left,
        page_rect.top,
        page_rect.right - page_rect.left,
        target_height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    // Page behind the button row; visible buttons above it.
    SetWindowPos(
        page,
        HWND_BOTTOM,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    for (button, _rect) in &buttons {
        SetWindowPos(
            *button,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    // One invalidate, no synchronous paint.
    InvalidateRect(parent, std::ptr::null(), 1);
    crate::log(&format!(
        "composite_page_repaired parent={parent:p} page={page:p} page_bottom={} button_top={} height={target_height}",
        page_rect.bottom, button_top
    ));
}

unsafe fn rect_in_parent(window: HWND, parent: HWND) -> RECT {
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(window, &mut rect) == 0 {
        return rect;
    }
    MapWindowPoints(
        std::ptr::null_mut(),
        parent,
        &mut rect as *mut RECT as *mut _,
        2,
    );
    rect
}

unsafe fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = GetClassNameW(window, buffer.as_mut_ptr(), buffer.len() as i32);
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_top_level_dialogs_are_not_nested_pages() {
        assert!(!is_nested_dialog("#32770", false));
        assert!(is_nested_dialog("#32770", true));
        assert!(!is_nested_dialog("VMwareStaticLink", true));
    }
}
