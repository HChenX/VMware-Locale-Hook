//! Layout repair for translated legacy controls.
//!
//! The rule is simple: translation must never reuse the English geometry, and
//! the draw hooks must never mutate a caller's RECT.  This module measures the
//! translated text with the font that will actually paint it, expands the
//! control in the direction required by its alignment, and moves following
//! siblings so controls do not overlap.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::font_util::contains_cjk;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DrawTextW, GetStockObject, GetTextExtentPoint32W, InvalidateRect,
    SelectObject, DEFAULT_GUI_FONT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetClientRect, GetParent, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, KillTimer, SendMessageW, SetTimer,
    SetWindowLongW, SetWindowPos, SystemParametersInfoW, GWL_STYLE, GW_CHILD, GW_HWNDNEXT,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, WM_GETFONT,
};

const TIMER_ID: usize = 0x4C48;
const TIMER_DELAY_MS: u32 = 80;

const BS_TYPEMASK: i32 = 0xF;
const BS_GROUPBOX: i32 = 0x7;
const BS_OWNERDRAW: i32 = 0xB;
const BS_BITMAP: i32 = 0xC;
const BS_ICON: i32 = 0xD;
const BS_RADIOBUTTON: i32 = 0x4;
const BS_AUTORADIOBUTTON: i32 = 0x9;
const BS_CHECKBOX: i32 = 0x2;
const BS_AUTOCHECKBOX: i32 = 0x3;
const BS_3STATE: i32 = 0x5;
const BS_AUTO3STATE: i32 = 0x6;

const SS_TYPEMASK: i32 = 0x1F;
const SS_LEFT: i32 = 0x0;
const SS_CENTER: i32 = 0x1;
const SS_RIGHT: i32 = 0x2;
const SS_SIMPLE: i32 = 0x0B;
const SS_ICON: i32 = 0x03;
const SS_OWNERDRAW: i32 = 0x0D;
const SS_BITMAP: i32 = 0x0E;
const SS_ENHMETAFILE: i32 = 0x0F;

const DT_CALCRECT: u32 = 0x400;
const DT_WORDBREAK: u32 = 0x10;

thread_local! {
    // (baseline, last applied).  If the application changes the geometry after
    // our pass (XUI relayout, page switch, DPI change), the baseline is
    // refreshed so the next pass measures against the real current size.
    static BASELINES: RefCell<HashMap<isize, (RECT, RECT)>> = RefCell::new(HashMap::new());
    // Non-zero while our own layout pass is calling SetWindowPos.  The
    // SetWindowPos/ShowWindow hooks must not schedule another pass for changes
    // we made ourselves, otherwise every geometry change feeds back into a new
    // timer and the dialog can grow indefinitely.
    static IN_LAYOUT: Cell<u32> = const { Cell::new(0) };
    // Hard safety cap: even if a vendor layout keeps reporting overflow, never
    // expand the same dialog more than this many times.
    static EXPANSIONS: RefCell<HashMap<isize, u32>> = RefCell::new(HashMap::new());
}

pub fn in_layout() -> bool {
    IN_LAYOUT.with(Cell::get) != 0
}

pub struct LayoutGuard;

impl Drop for LayoutGuard {
    fn drop(&mut self) {
        IN_LAYOUT.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

pub fn enter_layout() -> LayoutGuard {
    IN_LAYOUT.with(|depth| depth.set(depth.get().saturating_add(1)));
    LayoutGuard
}

/// Schedule a deferred, one-shot repair for a dialog.
pub unsafe fn schedule(dialog: HWND) {
    if !dialog.is_null() && !crate::dialogs::in_message_box() {
        SetTimer(dialog, TIMER_ID, TIMER_DELAY_MS, Some(timer_dialog));
    }
}

/// Schedule a deferred repair for one control whose text just changed.
pub unsafe fn schedule_window(window: HWND) {
    if window.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    let parent = GetParent(window);
    if parent.is_null() {
        schedule(window);
    } else {
        // Coalesce all text changes of a dialog/page into one layout pass.
        SetTimer(parent, TIMER_ID, TIMER_DELAY_MS, Some(timer_dialog));
    }
}

/// Apply translation and geometry once, under the self-trigger guard.  This is
/// only called from the deferred timer, never from inside ShowWindow/SetWindowPos
/// painting, to avoid blank pages during wizard/property-sheet transitions.
pub unsafe fn run_now(dialog: HWND) {
    if dialog.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    let _guard = enter_layout();
    crate::window_registry::repair_nested_pages(dialog);
    crate::font_fallback::apply_dialog(dialog);
    expand_dialog(dialog);
    normalize_button_rows(dialog);
    align_checkbox_columns(dialog);
    align_dropdown_groups(dialog);
    align_right_button_columns(dialog);
    normalize_dropdown_button_gaps(dialog);
    align_spinner_headers(dialog);
    // A resized Static/Button can leave glyph pixels behind in the area the
    // control no longer covers.  Invalidate the whole dialog once at the end of
    // the deferred pass so those stale pixels are erased without a synchronous
    // or multi-pass forced repaint.
    InvalidateRect(dialog, std::ptr::null(), 1);
}

unsafe extern "system" fn timer_dialog(dialog: HWND, _: u32, _: usize, _: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        KillTimer(dialog, TIMER_ID);
        run_now(dialog);
    }));
}

pub unsafe fn fit_control(window: HWND) {
    if window.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    let _guard = enter_layout();
    if IsWindowVisible(window) == 0 {
        return;
    }
    let mut class_buffer = [0u16; 64];
    let class_length = GetClassNameW(window, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
    let class = String::from_utf16_lossy(&class_buffer[..class_length.max(0) as usize]);
    let lower = class.to_ascii_lowercase();
    if lower != "static"
        && lower != "button"
        && lower != "syslink"
        && lower != "vmwarestaticlink"
        && lower != "cnoflickerbutton"
    {
        return;
    }
    let style = GetWindowLongW(window, GWL_STYLE);
    if lower == "button" {
        let kind = style & BS_TYPEMASK;
        if matches!(kind, BS_GROUPBOX | BS_OWNERDRAW | BS_BITMAP | BS_ICON) {
            return;
        }
    }
    if lower == "static" {
        let kind = style & SS_TYPEMASK;
        if matches!(kind, SS_ICON | SS_OWNERDRAW | SS_BITMAP | SS_ENHMETAFILE) || kind >= 0x10 {
            return;
        }
    }
    let length = GetWindowTextLengthW(window);
    if length <= 0 || length > 4096 {
        return;
    }
    let mut text = vec![0u16; length as usize + 1];
    let copied = GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32);
    if copied <= 0 {
        return;
    }
    let text = &text[..copied as usize];
    // Global font substitution also widens captions that contain only Latin
    // text (for example the guest-OS category radio buttons).  Buttons and
    // radios must therefore be measured even without a CJK character.  Long
    // Static paragraphs still enter only through the CJK path.
    if !contains_cjk(text) && !is_button_like(&lower) {
        return;
    }
    let parent = GetParent(window);
    if parent.is_null() {
        return;
    }
    // Static controls frequently return 0 for WM_GETFONT and inherit the
    // parent's font.  Measure with that font instead of skipping the control.
    let mut font =
        SendMessageW(window, WM_GETFONT, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    if font.is_null() {
        font = SendMessageW(parent, WM_GETFONT, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    }
    if font.is_null() {
        font = GetStockObject(DEFAULT_GUI_FONT) as windows_sys::Win32::Graphics::Gdi::HFONT;
    }
    let mut client: RECT = std::mem::zeroed();
    if GetClientRect(parent, &mut client) == 0 {
        return;
    }
    let current = window_rect_in_parent(window, parent);
    if current.right <= current.left || current.bottom <= current.top {
        return;
    }
    // XUI tab buttons can be resized by the host after our pass; always use
    // their real current rect so a late shrink is repaired by the retry pass.
    let baseline = if lower == "cnoflickerbutton" {
        current
    } else {
        baseline_for(window, current)
    };
    let width = baseline.right - baseline.left;
    let height = baseline.bottom - baseline.top;
    if width <= 0 || height <= 0 {
        return;
    }
    let padding = margin_for(&lower, style);
    let measured = measure_text(font, text);
    if measured <= 0 {
        return;
    }
    let desired = measured.saturating_add(padding);
    // A control can be a sibling of its GroupBox.  Clamp to the containing
    // group's interior instead of the dialog client edge, otherwise a wrapped
    // paragraph paints its last character over/outside the group border.
    let group = group_bounds(parent, window, current);
    let mut max_right = client.right - 4;
    if let Some(group) = group {
        max_right = max_right.min(group.right - 4);
    }
    let available = (max_right - baseline.left).max(0);

    // VMwareStaticLink wraps internally but keeps the template height. Grow it
    // vertically and push the following rows down.
    if lower == "vmwarestaticlink" && width > 40 {
        let target_width = if available > 40 {
            width.min(available)
        } else {
            width
        };
        if let Some(wrapped) = wrapped_height(font, text, target_width) {
            if wrapped > height + 2 {
                SetWindowPos(
                    window,
                    std::ptr::null_mut(),
                    baseline.left,
                    baseline.top,
                    target_width,
                    wrapped,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                record_applied(
                    window,
                    RECT {
                        left: baseline.left,
                        top: baseline.top,
                        right: baseline.left + target_width,
                        bottom: baseline.top + wrapped,
                    },
                );
                shift_below(window, baseline.bottom, wrapped - height);
                return;
            }
        }
    }

    // Long static paragraphs: wrap inside the available width, grow height and
    // push following rows down. Do not clip the translation.
    if lower == "static" && available > 40 && (desired > available + 4 || width > available + 2) {
        let target_width = available.min(desired.max(width));
        if let Some(wrapped) = wrapped_height(font, text, target_width) {
            let new_height = wrapped.max(height);
            let kind = style & SS_TYPEMASK;
            if kind == SS_SIMPLE {
                SetWindowLongW(window, GWL_STYLE, style & !SS_TYPEMASK | SS_LEFT);
            }
            let mut x = baseline.left;
            if kind == SS_RIGHT {
                x = baseline.right - target_width;
            } else if kind == SS_CENTER {
                x = baseline.left - (target_width - width) / 2;
            }
            x = x.max(4).min((max_right - target_width - 4).max(4));
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                x,
                baseline.top,
                target_width,
                new_height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            record_applied(
                window,
                RECT {
                    left: x,
                    top: baseline.top,
                    right: x + target_width,
                    bottom: baseline.top + new_height,
                },
            );
            if new_height > height + 2 {
                shift_below(window, baseline.bottom, new_height - height);
            }
            return;
        }
    }

    if desired <= width + 2 {
        return;
    }

    // Buttons in a right-aligned button row must grow to the left; clamping
    // them at the client edge clips their caption.  VMware also uses its
    // custom CNoFlickerButton class in several legacy dialogs.
    if is_button_like(&lower) && baseline.right >= client.right - 48 {
        let target_width = desired.max(width + 4);
        // A preceding translated button may already have pushed this button's
        // right edge past the client area.  Anchor the repaired button at the
        // usable right boundary instead of preserving that overflow.
        let right = baseline.right.min(max_right).max(4);
        let x = (right - target_width).max(4);
        let target_width = (right - x).max(width + 4);
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            x,
            baseline.top,
            target_width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        record_applied(
            window,
            RECT {
                left: x,
                top: baseline.top,
                right: x + target_width,
                bottom: baseline.top + height,
            },
        );
        return;
    }

    let kind = style & SS_TYPEMASK;
    let mut x = baseline.left;
    if lower == "static" && kind == SS_RIGHT {
        x = baseline.right - desired;
        if x < 4 {
            x = 4;
        }
    } else if lower == "static" && kind == SS_CENTER {
        x = baseline.left - (desired - width) / 2;
        if x < 4 {
            x = 4;
        }
    }
    let mut target_width = desired;
    if x + target_width > max_right {
        let limit = (max_right - x).max(width + 4);
        target_width = limit.min(target_width);
    }
    if target_width <= width + 2 {
        return;
    }
    SetWindowPos(
        window,
        std::ptr::null_mut(),
        x,
        baseline.top,
        target_width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    record_applied(
        window,
        RECT {
            left: x,
            top: baseline.top,
            right: x + target_width,
            bottom: baseline.top + height,
        },
    );
    if lower != "static" || kind == SS_LEFT {
        shift_following(window, baseline.right, target_width - width);
    }
}

unsafe fn baseline_for(window: HWND, current: RECT) -> RECT {
    BASELINES.with(|map| {
        let mut map = map.borrow_mut();
        let state = map.entry(window as isize).or_insert((current, current));
        let changed = (state.1.left - current.left).abs() > 1
            || (state.1.top - current.top).abs() > 1
            || (state.1.right - current.right).abs() > 1
            || (state.1.bottom - current.bottom).abs() > 1;
        if changed {
            state.0 = current;
            state.1 = current;
        }
        state.0
    })
}

unsafe fn record_applied(window: HWND, rect: RECT) {
    BASELINES.with(|map| {
        if let Some(state) = map.borrow_mut().get_mut(&(window as isize)) {
            // Treat our applied geometry as the new baseline.  Otherwise every
            // deferred pass would re-apply the same growth and push rows down
            // indefinitely.
            state.0 = rect;
            state.1 = rect;
        }
    });
}

/// Find the smallest visible GroupBox sibling that encloses the control.
/// GroupBoxes and their contents are siblings in Win32, so parent-client
/// clamping alone lets a paragraph overrun the visual group border.
unsafe fn group_bounds(parent: HWND, window: HWND, current: RECT) -> Option<RECT> {
    let mut child = GetWindow(parent, GW_CHILD);
    let mut best: Option<RECT> = None;
    let mut best_area = i32::MAX;
    while !child.is_null() {
        if child != window && IsWindowVisible(child) != 0 {
            let style = GetWindowLongW(child, GWL_STYLE);
            if style & BS_TYPEMASK == BS_GROUPBOX {
                let group = window_rect_in_parent(child, parent);
                if current.left >= group.left - 8
                    && current.top >= group.top - 2
                    && current.right <= group.right + 32
                    && current.bottom <= group.bottom + 4
                {
                    let area = (group.right - group.left) * (group.bottom - group.top);
                    if area > 0 && area < best_area {
                        best_area = area;
                        best = Some(group);
                    }
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    best
}

unsafe fn window_rect_in_parent(window: HWND, parent: HWND) -> RECT {
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(window, &mut rect) == 0 {
        return rect;
    }
    let mut points = [
        POINT {
            x: rect.left,
            y: rect.top,
        },
        POINT {
            x: rect.right,
            y: rect.bottom,
        },
    ];
    windows_sys::Win32::Graphics::Gdi::MapWindowPoints(
        std::ptr::null_mut(),
        parent,
        points.as_mut_ptr(),
        2,
    );
    RECT {
        left: points[0].x,
        top: points[0].y,
        right: points[1].x,
        bottom: points[1].y,
    }
}

unsafe fn measure_text(font: windows_sys::Win32::Graphics::Gdi::HFONT, text: &[u16]) -> i32 {
    // A window DC can carry a world transform left by a custom control's
    // painting code, which makes GetTextExtentPoint32W report absurdly small
    // widths (and causes clipped buttons).  Measure on a fresh memory DC.
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    if dc.is_null() {
        return 0;
    }
    let previous = if font.is_null() {
        std::ptr::null_mut()
    } else {
        SelectObject(dc, font)
    };
    let mut size: SIZE = std::mem::zeroed();
    let measured = GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    if !previous.is_null() {
        SelectObject(dc, previous);
    }
    DeleteDC(dc);
    if measured == 0 {
        0
    } else {
        size.cx
    }
}

unsafe fn wrapped_height(
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
    text: &[u16],
    width: i32,
) -> Option<i32> {
    let dc = CreateCompatibleDC(std::ptr::null_mut());
    if dc.is_null() {
        return None;
    }
    let previous = if font.is_null() {
        std::ptr::null_mut()
    } else {
        SelectObject(dc, font)
    };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: 0,
    };
    let height = DrawTextW(dc, text.as_ptr(), -1, &mut rect, DT_CALCRECT | DT_WORDBREAK);
    if !previous.is_null() {
        SelectObject(dc, previous);
    }
    DeleteDC(dc);
    if height > 0 {
        Some(height + 4)
    } else {
        None
    }
}

/// Shift visible siblings that start at or after the old right edge.
unsafe fn shift_following(window: HWND, old_right: i32, delta: i32) {
    if delta <= 0 {
        return;
    }
    let parent = GetParent(window);
    if parent.is_null() {
        return;
    }
    let mut parent_client: RECT = std::mem::zeroed();
    if GetClientRect(parent, &mut parent_client) == 0 {
        return;
    }
    let mut sibling = GetWindow(parent, GW_CHILD);
    while !sibling.is_null() {
        if sibling != window && IsWindowVisible(sibling) != 0 {
            let rect = window_rect_in_parent(sibling, parent);
            let same_row = rect.top < (baseline_bottom(window) + 2)
                && rect.bottom > (baseline_top(window) - 2);
            if same_row && rect.left >= old_right - 4 {
                let mut current: RECT = std::mem::zeroed();
                if GetWindowRect(sibling, &mut current) != 0 {
                    let width = current.right - current.left;
                    let height = current.bottom - current.top;
                    let mut class_buffer = [0u16; 64];
                    let class_length = GetClassNameW(
                        sibling,
                        class_buffer.as_mut_ptr(),
                        class_buffer.len() as i32,
                    );
                    let lower =
                        String::from_utf16_lossy(&class_buffer[..class_length.max(0) as usize])
                            .to_ascii_lowercase();
                    let mut allowed_right = parent_client.right - 4;
                    if let Some(group) = group_bounds(parent, sibling, rect) {
                        allowed_right = allowed_right.min(group.right - 4);
                    }
                    let (left, width) = clamp_shifted_control(
                        &lower,
                        rect,
                        width,
                        rect.left + delta,
                        allowed_right,
                    );
                    if left != rect.left || width != current.right - current.left {
                        SetWindowPos(
                            sibling,
                            std::ptr::null_mut(),
                            left,
                            rect.top,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        record_applied(
                            sibling,
                            RECT {
                                left,
                                top: rect.top,
                                right: left + width,
                                bottom: rect.top + height,
                            },
                        );
                    }
                }
            }
        }
        sibling = GetWindow(sibling, GW_HWNDNEXT);
    }
}

fn is_button_like(class: &str) -> bool {
    matches!(class, "button" | "cnoflickerbutton")
}

const BUTTON_ROW_MIN_GAP: i32 = 6;

fn is_command_button(class: &str, style: i32) -> bool {
    class == "cnoflickerbutton" || (class == "button" && matches!(style & BS_TYPEMASK, 0 | 1))
}

fn sort_row_left_to_right<T>(row: &mut [(T, RECT)]) {
    row.sort_by_key(|(_, rect)| rect.left);
}

/// Compute leftward shifts for the contiguous right-aligned command-button
/// row.  The rightmost button is already anchored at the usable right edge;
/// moving earlier buttons left keeps the template's spacing instead of
/// letting a widened neighbor crowd or overlap its right-hand button.
fn button_row_shifts(rects: &[RECT], min_gap: i32) -> Vec<i32> {
    let mut shifts = vec![0; rects.len()];
    if rects.len() < 2 {
        return shifts;
    }
    let mut right_limit = rects[rects.len() - 1].left - min_gap;
    for index in (0..rects.len() - 1).rev() {
        let rect = rects[index];
        let shift = (rect.right - right_limit).max(0);
        shifts[index] = shift;
        right_limit = rect.left - shift - min_gap;
    }
    shifts
}

const DROPDOWN_STACK_MAX_GAP: i32 = 48;

fn are_stacked_dropdowns(upper: RECT, lower: RECT) -> bool {
    let upper_width = (upper.right - upper.left).max(1);
    let lower_width = (lower.right - lower.left).max(1);
    let vertical_gap = lower.top - upper.top;
    if !(1..=DROPDOWN_STACK_MAX_GAP).contains(&vertical_gap) {
        return false;
    }
    let tolerance = (upper_width.max(lower_width) / 3).max(32);
    (lower.left - upper.left).abs() <= tolerance
}

/// Return the shared left edge and width for a vertical stack of dropdowns.
/// The leftmost edge stays clear of every neighbouring label; the shared
/// width is the widest current control that still fits before the container's
/// usable right boundary.
fn dropdown_alignment(rects: &[RECT], allowed_right: i32) -> Option<(i32, i32)> {
    if rects.len() < 2 {
        return None;
    }
    let left = rects.iter().map(|rect| rect.left).max()?;
    let widest = rects
        .iter()
        .map(|rect| (rect.right - rect.left).max(1))
        .max()?;
    let width = widest.min(allowed_right - left).max(1);
    Some((left, width))
}

// Physical pixels (the Hook runs DPI-aware): 48px covers two checkbox rows
// at 150% scaling while still separating unrelated groups above/below.
const CHECKBOX_STACK_MAX_GAP: i32 = 48;

fn is_checkbox_control(class: &str, style: i32) -> bool {
    class == "button"
        && matches!(
            style & BS_TYPEMASK,
            BS_CHECKBOX | BS_AUTOCHECKBOX | BS_3STATE | BS_AUTO3STATE
        )
}

fn are_stacked_checkboxes(upper: RECT, lower: RECT) -> bool {
    let upper_width = (upper.right - upper.left).max(1);
    let lower_width = (lower.right - lower.left).max(1);
    let vertical_gap = lower.top - upper.top;
    if !(1..=CHECKBOX_STACK_MAX_GAP).contains(&vertical_gap) {
        return false;
    }
    let tolerance = (upper_width.max(lower_width) / 3).max(24);
    (lower.left - upper.left).abs() <= tolerance
}

fn checkbox_column_left(rects: &[RECT]) -> Option<i32> {
    if rects.len() < 2 {
        return None;
    }
    let left = rects.iter().map(|rect| rect.left).max()?;
    if rects.iter().all(|rect| rect.left == left) {
        return None;
    }
    Some(left)
}

/// Keep vertically stacked check boxes on one shared left column.  A wider
/// translated label can push only the first checkbox in a row; the next
/// checkbox row must follow that shift, including any control beside it.
unsafe fn align_checkbox_columns(dialog: HWND) {
    let mut checkboxes: Vec<(HWND, RECT)> = Vec::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let length = GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize])
                .to_ascii_lowercase();
            let style = GetWindowLongW(child, GWL_STYLE);
            if is_checkbox_control(&class, style) {
                let rect = window_rect_in_parent(child, dialog);
                if rect.right > rect.left && rect.bottom > rect.top {
                    checkboxes.push((child, rect));
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    checkboxes.sort_by_key(|(_, rect)| (rect.top, rect.left));
    let mut start = 0usize;
    while start < checkboxes.len() {
        let mut end = start + 1;
        while end < checkboxes.len()
            && are_stacked_checkboxes(checkboxes[end - 1].1, checkboxes[end].1)
        {
            end += 1;
        }
        if end - start >= 2 {
            let rects: Vec<RECT> = checkboxes[start..end]
                .iter()
                .map(|(_, rect)| *rect)
                .collect();
            if let Some(left) = checkbox_column_left(&rects) {
                for (window, rect) in &checkboxes[start..end] {
                    let shift = left - rect.left;
                    if shift <= 0 {
                        continue;
                    }
                    let width = rect.right - rect.left;
                    let height = rect.bottom - rect.top;
                    SetWindowPos(
                        *window,
                        std::ptr::null_mut(),
                        left,
                        rect.top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    record_applied(
                        *window,
                        RECT {
                            left,
                            top: rect.top,
                            right: left + width,
                            bottom: rect.top + height,
                        },
                    );
                    shift_following(*window, rect.right, shift);
                }
            }
        }
        start = end;
    }
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if !GetWindow(child, GW_CHILD).is_null() {
            align_checkbox_columns(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

/// Align consecutive dropdown rows sharing a column.  VMware's processor and
/// process-priority pages put a wider translated label before the second
/// ComboBox; without alignment the two dropdowns become diagonally staggered.
unsafe fn align_dropdown_groups(dialog: HWND) {
    let mut dropdowns: Vec<(HWND, RECT)> = Vec::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let length = GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize])
                .to_ascii_lowercase();
            if class.contains("combobox") {
                let rect = window_rect_in_parent(child, dialog);
                if rect.right > rect.left && rect.bottom > rect.top {
                    dropdowns.push((child, rect));
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    dropdowns.sort_by_key(|(_, rect)| (rect.top, rect.left));
    let mut start = 0usize;
    while start < dropdowns.len() {
        let mut end = start + 1;
        while end < dropdowns.len() && are_stacked_dropdowns(dropdowns[end - 1].1, dropdowns[end].1)
        {
            end += 1;
        }
        if end - start >= 2 {
            let mut client: RECT = std::mem::zeroed();
            if GetClientRect(dialog, &mut client) != 0 {
                let mut allowed_right = client.right - 4;
                for (window, rect) in &dropdowns[start..end] {
                    let mut bound = allowed_right;
                    if let Some(group) = group_bounds(dialog, *window, *rect) {
                        bound = bound.min(group.right - 4);
                    }
                    allowed_right = allowed_right.min(bound);
                }
                let rects: Vec<RECT> = dropdowns[start..end]
                    .iter()
                    .map(|(_, rect)| *rect)
                    .collect();
                if let Some((left, width)) = dropdown_alignment(&rects, allowed_right) {
                    for (window, rect) in &dropdowns[start..end] {
                        let height = rect.bottom - rect.top;
                        if (rect.left - left).abs() <= 1
                            && ((rect.right - rect.left) - width).abs() <= 1
                        {
                            continue;
                        }
                        SetWindowPos(
                            *window,
                            std::ptr::null_mut(),
                            left,
                            rect.top,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        record_applied(
                            *window,
                            RECT {
                                left,
                                top: rect.top,
                                right: left + width,
                                bottom: rect.top + height,
                            },
                        );
                    }
                }
            }
        }
        start = end;
    }
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if !GetWindow(child, GW_CHILD).is_null() {
            align_dropdown_groups(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

/// Geometry for a right-aligned vertical command-button column: a shared right
/// edge (median of the current edges, ignoring one pushed-outlier button) and
/// the widest caption box so every button also shares its left edge.
fn right_button_stack_geometry(rects: &[RECT]) -> Option<(i32, i32)> {
    if rects.len() < 2 {
        return None;
    }
    let mut rights: Vec<i32> = rects.iter().map(|rect| rect.right).collect();
    rights.sort_unstable();
    let right = rights[(rights.len() - 1) / 2];
    let width = rects
        .iter()
        .map(|rect| (rect.right - rect.left).max(1))
        .max()?;
    Some((right, width))
}

/// Align vertically stacked right-side command buttons that live in the same
/// GroupBox. VMware's Virtual Network Editor has equal-width "Automatic
/// Settings...", "NAT Settings..." and "DHCP Settings..." buttons; translated
/// captions otherwise shrink and shift each one independently.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ButtonGroupKey {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

unsafe fn align_right_button_columns(dialog: HWND) {
    type ButtonStack = Vec<(HWND, RECT)>;
    let mut groups: HashMap<ButtonGroupKey, ButtonStack> = HashMap::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let length = GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize])
                .to_ascii_lowercase();
            let style = GetWindowLongW(child, GWL_STYLE);
            if is_command_button(&class, style) {
                let rect = window_rect_in_parent(child, dialog);
                if rect.right > rect.left && rect.bottom > rect.top {
                    if let Some(group) = group_bounds(dialog, child, rect) {
                        groups
                            .entry(ButtonGroupKey {
                                left: group.left,
                                top: group.top,
                                right: group.right,
                                bottom: group.bottom,
                            })
                            .or_default()
                            .push((child, rect));
                    }
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    for (_group, mut stack) in groups {
        if stack.len() < 2 {
            continue;
        }
        stack.sort_by_key(|(_, rect)| (rect.top, rect.left));
        let mut start = 0usize;
        while start < stack.len() {
            let mut end = start + 1;
            let mut rights = vec![stack[start].1.right];
            let mut min_width = stack[start].1.right - stack[start].1.left;
            let mut max_width = min_width;
            while end < stack.len() {
                let previous = stack[end - 1].1;
                let current = stack[end].1;
                if current.top < previous.bottom {
                    break;
                }
                let width = current.right - current.left;
                let next_min = min_width.min(width);
                let next_max = max_width.max(width);
                if next_max > next_min * 3 / 2 {
                    break;
                }
                rights.push(current.right);
                let mut sorted = rights.clone();
                sorted.sort_unstable();
                let right = sorted[(sorted.len() - 1) / 2];
                if (current.right - right).abs() > 24 {
                    break;
                }
                min_width = next_min;
                max_width = next_max;
                end += 1;
            }
            if end - start >= 2 {
                let rects: Vec<RECT> = stack[start..end].iter().map(|(_, rect)| *rect).collect();
                if let Some((right, width)) = right_button_stack_geometry(&rects) {
                    let left = right - width;
                    for (window, rect) in &stack[start..end] {
                        if rect.left == left && rect.right - rect.left == width {
                            continue;
                        }
                        let height = rect.bottom - rect.top;
                        SetWindowPos(
                            *window,
                            std::ptr::null_mut(),
                            left,
                            rect.top,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        record_applied(
                            *window,
                            RECT {
                                left,
                                top: rect.top,
                                right: left + width,
                                bottom: rect.top + height,
                            },
                        );
                    }
                }
            }
            start = end;
        }
    }
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if !GetWindow(child, GW_CHILD).is_null() {
            align_right_button_columns(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

const CONTROL_ROW_MIN_GAP: i32 = 6;

/// Return the reduced ComboBox width needed to keep a minimum gap before a
/// command button on the same row. The ComboBox keeps its left edge (and the
/// label gap); the right-anchored button stays in place.
fn dropdown_width_for_button_gap(combo: RECT, button_left: i32) -> Option<i32> {
    let width = combo.right - combo.left;
    if width <= 0 || button_left < combo.left {
        return None;
    }
    let gap = button_left - combo.right;
    if gap >= CONTROL_ROW_MIN_GAP {
        return None;
    }
    let needed = CONTROL_ROW_MIN_GAP - gap;
    let min_width = ((width * 2) / 3).max(48).min(width);
    let target_width = width - needed;
    if target_width < min_width {
        return None;
    }
    Some(target_width)
}

/// Restore breathing room between a wide ComboBox and the command button to
/// its right. This is common in VMware's Virtual Network Editor after the
/// translated button caption grows leftward while the label shifts the combo
/// rightward.
unsafe fn normalize_dropdown_button_gaps(dialog: HWND) {
    let mut combos: Vec<(HWND, RECT)> = Vec::new();
    let mut buttons: Vec<(HWND, RECT)> = Vec::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let length = GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize])
                .to_ascii_lowercase();
            let style = GetWindowLongW(child, GWL_STYLE);
            let rect = window_rect_in_parent(child, dialog);
            if rect.right > rect.left && rect.bottom > rect.top {
                if class.contains("combobox") {
                    combos.push((child, rect));
                } else if is_command_button(&class, style) {
                    buttons.push((child, rect));
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    for (combo, rect) in combos {
        let Some((_, button)) = buttons
            .iter()
            .filter(|(_, button)| {
                button.left >= rect.left && button.top < rect.bottom && button.bottom > rect.top
            })
            .min_by_key(|(_, button)| button.left)
        else {
            continue;
        };
        let Some(width) = dropdown_width_for_button_gap(rect, button.left) else {
            continue;
        };
        let height = rect.bottom - rect.top;
        SetWindowPos(
            combo,
            std::ptr::null_mut(),
            rect.left,
            rect.top,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        record_applied(
            combo,
            RECT {
                left: rect.left,
                top: rect.top,
                right: rect.left + width,
                bottom: rect.top + height,
            },
        );
    }
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if !GetWindow(child, GW_CHILD).is_null() {
            normalize_dropdown_button_gaps(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

struct SpinnerPair {
    edit: HWND,
    edit_rect: RECT,
    updown: HWND,
    updown_rect: RECT,
}

fn sort_spinner_rows(spinners: &mut [SpinnerPair]) -> Vec<(usize, usize)> {
    spinners.sort_by_key(|spinner| (spinner.edit_rect.top, spinner.edit_rect.left));
    let mut rows: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    while start < spinners.len() {
        let top = spinners[start].edit_rect.top;
        let mut end = start + 1;
        while end < spinners.len() && (spinners[end].edit_rect.top - top).abs() <= 4 {
            end += 1;
        }
        // Vertical jitter must not break column order: a right-hand control
        // one pixel higher would otherwise be paired with the left column.
        spinners[start..end].sort_by_key(|spinner| spinner.edit_rect.left);
        rows.push((start, end));
        start = end;
    }
    rows
}

fn spinner_header_target(header: RECT, columns: &[RECT]) -> Option<i32> {
    let header_width = header.right - header.left;
    if header_width <= 0 || columns.len() < 2 {
        return None;
    }
    columns
        .iter()
        .map(|column| {
            let overlap = header.right.min(column.right) - header.left.max(column.left);
            (column, overlap)
        })
        .filter(|(_, overlap)| *overlap * 2 > header_width)
        .max_by_key(|(_, overlap)| *overlap)
        .map(|(column, _)| column.left)
}

/// Align a row of short column headers above a multi-column spinner grid.
/// The DHCP lease-time "Days / Hours / Minutes" headers belong to the combined
/// Edit + UpDown columns below; translated labels or resized dialog units can
/// leave them horizontally off by more than 10px.
unsafe fn align_spinner_headers(dialog: HWND) {
    let mut edits: Vec<(HWND, RECT)> = Vec::new();
    let mut updowns: Vec<(HWND, RECT)> = Vec::new();
    let mut headers: Vec<(HWND, RECT)> = Vec::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let length = GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize])
                .to_ascii_lowercase();
            let rect = window_rect_in_parent(child, dialog);
            if rect.right > rect.left && rect.bottom > rect.top {
                if class == "edit" {
                    edits.push((child, rect));
                } else if class == "msctls_updown32" {
                    updowns.push((child, rect));
                } else if class == "static"
                    && GetWindowLongW(child, GWL_STYLE) & SS_TYPEMASK == SS_LEFT
                {
                    headers.push((child, rect));
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    let mut spinners: Vec<SpinnerPair> = Vec::new();
    for (updown, updown_rect) in updowns {
        if let Some((edit, edit_rect)) = edits
            .iter()
            .filter(|edit| {
                edit.1.top < updown_rect.bottom
                    && edit.1.bottom > updown_rect.top
                    && updown_rect.left >= edit.1.left
                    && updown_rect.left <= edit.1.right + 2
            })
            .min_by_key(|edit| (updown_rect.left - edit.1.right).abs())
        {
            spinners.push(SpinnerPair {
                edit: *edit,
                edit_rect: *edit_rect,
                updown,
                updown_rect,
            });
        }
    }
    let rows = sort_spinner_rows(&mut spinners);
    if rows.len() >= 2 {
        let columns = rows
            .iter()
            .map(|(start, end)| end - start)
            .min()
            .unwrap_or(0);
        for column in 0..columns {
            let edit_left = rows
                .iter()
                .map(|(start, _)| spinners[start + column].edit_rect.left)
                .min()
                .unwrap_or(0);
            let updown_left = rows
                .iter()
                .map(|(start, _)| spinners[start + column].updown_rect.left)
                .min()
                .unwrap_or(0);
            for &(start, _) in &rows {
                let spinner = &mut spinners[start + column];
                if spinner.edit_rect.left != edit_left {
                    let width = spinner.edit_rect.right - spinner.edit_rect.left;
                    let height = spinner.edit_rect.bottom - spinner.edit_rect.top;
                    SetWindowPos(
                        spinner.edit,
                        std::ptr::null_mut(),
                        edit_left,
                        spinner.edit_rect.top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    spinner.edit_rect.left = edit_left;
                    spinner.edit_rect.right = edit_left + width;
                    record_applied(spinner.edit, spinner.edit_rect);
                }
                if spinner.updown_rect.left != updown_left {
                    let width = spinner.updown_rect.right - spinner.updown_rect.left;
                    let height = spinner.updown_rect.bottom - spinner.updown_rect.top;
                    SetWindowPos(
                        spinner.updown,
                        std::ptr::null_mut(),
                        updown_left,
                        spinner.updown_rect.top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    spinner.updown_rect.left = updown_left;
                    spinner.updown_rect.right = updown_left + width;
                    record_applied(spinner.updown, spinner.updown_rect);
                }
            }
        }
    }
    let columns: Vec<RECT> = spinners
        .iter()
        .map(|spinner| RECT {
            left: spinner.edit_rect.left,
            top: spinner.edit_rect.top.min(spinner.updown_rect.top),
            right: spinner.updown_rect.right,
            bottom: spinner.edit_rect.bottom.max(spinner.updown_rect.bottom),
        })
        .collect();
    if let Some(top) = columns.iter().map(|column| column.top).min() {
        let mut first_row: Vec<RECT> = columns
            .into_iter()
            .filter(|column| (column.top - top).abs() <= 4)
            .collect();
        first_row.sort_by_key(|column| column.left);
        if first_row.len() >= 2 {
            let first_top = first_row
                .iter()
                .map(|column| column.top)
                .min()
                .unwrap_or(top);
            for (header, rect) in headers {
                let gap = first_top - rect.bottom;
                if !(0..=16).contains(&gap) {
                    continue;
                }
                let Some(left) = spinner_header_target(rect, &first_row) else {
                    continue;
                };
                if left == rect.left {
                    continue;
                }
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                SetWindowPos(
                    header,
                    std::ptr::null_mut(),
                    left,
                    rect.top,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                record_applied(
                    header,
                    RECT {
                        left,
                        top: rect.top,
                        right: left + width,
                        bottom: rect.top + height,
                    },
                );
            }
        }
    }
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if !GetWindow(child, GW_CHILD).is_null() {
            align_spinner_headers(child);
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

/// Restore spacing between right-aligned command buttons after the per-control
/// fit pass.  A button widened/clamped on the right must not slide over the
/// "下一步"/"完成" button immediately to its left.
unsafe fn normalize_button_rows(dialog: HWND) {
    let mut client: RECT = std::mem::zeroed();
    if GetClientRect(dialog, &mut client) == 0 {
        return;
    }
    let mut buttons: Vec<(HWND, RECT)> = Vec::new();
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let mut class_buffer = [0u16; 64];
            let class_length =
                GetClassNameW(child, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class = String::from_utf16_lossy(&class_buffer[..class_length.max(0) as usize])
                .to_ascii_lowercase();
            let style = GetWindowLongW(child, GWL_STYLE);
            if is_command_button(&class, style) {
                let rect = window_rect_in_parent(child, dialog);
                if rect.right > rect.left && rect.bottom > rect.top {
                    buttons.push((child, rect));
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    buttons.sort_by_key(|(_, rect)| (rect.top, rect.left));
    let mut start = 0usize;
    while start < buttons.len() {
        let top = buttons[start].1.top;
        let mut end = start + 1;
        while end < buttons.len() && (buttons[end].1.top - top).abs() <= 4 {
            end += 1;
        }
        if end - start >= 2 {
            // The row grouping tolerates a few pixels of vertical jitter, so
            // sorting by (top, left) does not guarantee left-to-right order.
            // Reorder the completed row before choosing its rightmost button
            // and computing leftward shifts.
            sort_row_left_to_right(&mut buttons[start..end]);
        }
        if end - start >= 2 && buttons[end - 1].1.right >= client.right - 48 {
            let rects: Vec<RECT> = buttons[start..end].iter().map(|(_, rect)| *rect).collect();
            let shifts = button_row_shifts(&rects, BUTTON_ROW_MIN_GAP);
            for (offset, shift) in shifts.into_iter().enumerate() {
                if shift <= 0 {
                    continue;
                }
                let (window, rect) = buttons[start + offset];
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                let left = (rect.left - shift).max(4);
                SetWindowPos(
                    window,
                    std::ptr::null_mut(),
                    left,
                    rect.top,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                record_applied(
                    window,
                    RECT {
                        left,
                        top: rect.top,
                        right: left + width,
                        bottom: rect.top + height,
                    },
                );
            }
        }
        start = end;
    }
}

/// Keep a sibling shifted by a wider translated label inside the parent's
/// usable right edge.  Buttons keep their box width and give up horizontal
/// displacement (a later right-aligned fit can grow them left).  Content
/// controls such as ComboBox and DateTimePicker keep their left gap and give
/// up a few pixels of width, so their arrow/border stays visible.
fn clamp_shifted_control(
    class: &str,
    rect: RECT,
    width: i32,
    proposed_left: i32,
    allowed_right: i32,
) -> (i32, i32) {
    if width <= 0 || proposed_left + width <= allowed_right {
        return (proposed_left, width);
    }
    if is_button_like(class) {
        let left = proposed_left.min((allowed_right - width).max(rect.left));
        return (left, width.min((allowed_right - left).max(1)));
    }
    let min_width = ((width * 2) / 3).max(48).min(width);
    let available = allowed_right - proposed_left;
    if available >= min_width {
        return (proposed_left, available.min(width));
    }
    let left = proposed_left.min((allowed_right - width).max(rect.left));
    let available_from_left = allowed_right - left;
    if available_from_left >= min_width {
        (left, available_from_left.min(width))
    } else {
        (rect.left, (allowed_right - rect.left).max(1).min(width))
    }
}

unsafe fn shift_below(window: HWND, old_bottom: i32, delta: i32) {
    if delta <= 0 {
        return;
    }
    let parent = GetParent(window);
    if parent.is_null() {
        return;
    }
    let mut sibling = GetWindow(parent, GW_CHILD);
    while !sibling.is_null() {
        if sibling != window && IsWindowVisible(sibling) != 0 {
            let rect = window_rect_in_parent(sibling, parent);
            if rect.top >= old_bottom - 2 {
                let mut current: RECT = std::mem::zeroed();
                if GetWindowRect(sibling, &mut current) != 0 {
                    let width = current.right - current.left;
                    let height = current.bottom - current.top;
                    SetWindowPos(
                        sibling,
                        std::ptr::null_mut(),
                        rect.left,
                        rect.top + delta,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    record_applied(
                        sibling,
                        RECT {
                            left: rect.left,
                            top: rect.top + delta,
                            right: rect.left + width,
                            bottom: rect.top + delta + height,
                        },
                    );
                }
            }
        }
        sibling = GetWindow(sibling, GW_HWNDNEXT);
    }
}

unsafe fn baseline_top(window: HWND) -> i32 {
    BASELINES.with(|map| {
        map.borrow()
            .get(&(window as isize))
            .map(|state| state.0.top)
            .unwrap_or(0)
    })
}

unsafe fn baseline_bottom(window: HWND) -> i32 {
    BASELINES.with(|map| {
        map.borrow()
            .get(&(window as isize))
            .map(|state| state.0.bottom)
            .unwrap_or(0)
    })
}

pub unsafe fn expand_dialog(dialog: HWND) {
    if dialog.is_null() || crate::dialogs::in_message_box() {
        return;
    }
    let mut class_buffer = [0u16; 64];
    let length = GetClassNameW(dialog, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
    let class = String::from_utf16_lossy(&class_buffer[..length.max(0) as usize]);
    if !class.eq_ignore_ascii_case("#32770") {
        return;
    }
    let mut client: RECT = std::mem::zeroed();
    if GetClientRect(dialog, &mut client) == 0 {
        return;
    }
    // Only real overflow may grow the dialog.  Right/bottom-anchored controls
    // often sit a few pixels past the client edge (window border, scrollbar,
    // duplicate hidden buttons).  Growing for that small difference makes the
    // host move the anchored controls further right, which feeds the next pass
    // and produces an ever-growing dialog.  Ignore sub-threshold overflow.
    // 64px covers window-border/scrollbar/duplicate-button offsets that are
    // routinely present on right/bottom-anchored controls.  A real translated
    // paragraph that needs room overflows by much more and is still expanded.
    const OVERFLOW_TOLERANCE: i32 = 64;
    let mut overflow_right = 0;
    let mut overflow_bottom = 0;
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 {
            let rect = window_rect_in_parent(child, dialog);
            if rect.right > client.right + OVERFLOW_TOLERANCE {
                overflow_right = overflow_right.max(rect.right - client.right + 8);
            }
            if rect.bottom > client.bottom + OVERFLOW_TOLERANCE {
                overflow_bottom = overflow_bottom.max(rect.bottom - client.bottom + 8);
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    let mut window: RECT = std::mem::zeroed();
    if GetWindowRect(dialog, &mut window) == 0 {
        return;
    }
    let mut work: RECT = std::mem::zeroed();
    let has_work =
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut _, 0) != 0;
    let max_width = if has_work {
        (work.right - work.left).saturating_sub(24)
    } else {
        i32::MAX
    };
    let max_height = if has_work {
        (work.bottom - work.top).saturating_sub(24)
    } else {
        i32::MAX
    };
    let current_width = window.right - window.left;
    let current_height = window.bottom - window.top;
    let target_width = (current_width + overflow_right).min(max_width);
    let target_height = (current_height + overflow_bottom).min(max_height);
    if target_width != current_width || target_height != current_height {
        let exhausted = EXPANSIONS.with(|map| {
            let mut map = map.borrow_mut();
            let count = map.entry(dialog as isize).or_insert(0);
            if *count >= 3 {
                true
            } else {
                *count += 1;
                false
            }
        });
        if exhausted {
            return;
        }
        SetWindowPos(
            dialog,
            std::ptr::null_mut(),
            0,
            0,
            target_width,
            target_height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn margin_for(class: &str, style: i32) -> i32 {
    if class == "button" {
        let kind = style & BS_TYPEMASK;
        return match kind {
            BS_RADIOBUTTON | BS_AUTORADIOBUTTON | BS_CHECKBOX | BS_AUTOCHECKBOX | BS_3STATE
            | BS_AUTO3STATE => 28,
            _ => 24,
        };
    }
    if class == "static" {
        return 6;
    }
    if class == "cnoflickerbutton" {
        return 16;
    }
    8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, right: i32) -> RECT {
        RECT {
            left,
            top: 0,
            right,
            bottom: 20,
        }
    }

    #[test]
    fn shifted_control_clamps_at_parent_right_edge() {
        let control = rect(638, 840);
        assert_eq!(
            clamp_shifted_control("combobox", control, 202, 652, 848),
            (652, 196)
        );
        let picker = rect(589, 840);
        assert_eq!(
            clamp_shifted_control("SysDateTimePick32", picker, 251, 603, 848),
            (603, 245)
        );
    }

    #[test]
    fn shifted_buttons_keep_their_width_inside_the_edge() {
        let button = rect(640, 717);
        assert_eq!(
            clamp_shifted_control("button", button, 77, 668, 728),
            (651, 77)
        );
        assert_eq!(
            clamp_shifted_control("cnoflickerbutton", button, 77, 668, 728),
            (651, 77)
        );
    }

    #[test]
    fn shifted_controls_inside_the_edge_are_untouched() {
        let control = rect(100, 180);
        assert_eq!(
            clamp_shifted_control("combobox", control, 80, 108, 240),
            (108, 80)
        );
    }

    #[test]
    fn button_row_preserves_spacing_when_right_button_is_anchored() {
        let row = [rect(485, 567), rect(573, 657), rect(653, 730)];
        assert_eq!(button_row_shifts(&row, 6), vec![10, 10, 0]);
        let earlier_overlap = [rect(100, 180), rect(175, 255), rect(270, 350)];
        assert_eq!(button_row_shifts(&earlier_overlap, 6), vec![11, 0, 0]);
        let spaced = [rect(485, 567), rect(573, 657), rect(663, 740)];
        assert_eq!(button_row_shifts(&spaced, 6), vec![0, 0, 0]);
        let separated = [
            rect(313, 390),
            rect(475, 557),
            rect(563, 647),
            rect(653, 730),
        ];
        assert_eq!(button_row_shifts(&separated, 6), vec![0, 0, 0, 0]);
    }

    #[test]
    fn stacked_dropdowns_share_left_edge_and_width() {
        let processors = [rect(707, 794), rect(721, 808)];
        assert_eq!(dropdown_alignment(&processors, 848), Some((721, 87)));
        let priorities = [rect(638, 840), rect(652, 849)];
        assert_eq!(dropdown_alignment(&priorities, 849), Some((652, 197)));
        let upper = rect(638, 840);
        let lower = RECT {
            top: 28,
            bottom: 47,
            ..rect(652, 849)
        };
        let distant = RECT {
            top: 113,
            bottom: 134,
            ..rect(621, 854)
        };
        assert!(are_stacked_dropdowns(upper, lower));
        assert!(!are_stacked_dropdowns(lower, distant));
        assert!(!are_stacked_dropdowns(upper, RECT { ..upper }));
    }

    #[test]
    fn button_row_with_vertical_jitter_is_sorted_left_to_right() {
        let mut row = [
            (
                0,
                RECT {
                    top: 100,
                    bottom: 121,
                    ..rect(653, 730)
                },
            ),
            (
                1,
                RECT {
                    top: 102,
                    bottom: 123,
                    ..rect(565, 649)
                },
            ),
            (
                2,
                RECT {
                    top: 101,
                    bottom: 122,
                    ..rect(479, 561)
                },
            ),
        ];
        row.sort_by_key(|(_, rect)| (rect.top, rect.left));
        assert_eq!(row[0].0, 0);
        sort_row_left_to_right(&mut row);
        assert_eq!(
            row.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![2, 1, 0]
        );
        assert_eq!(row.last().unwrap().1.right, 730);
    }

    #[test]
    fn stacked_checkboxes_share_the_rightmost_left_edge() {
        let clipboard = rect(539, 621);
        let file = RECT {
            top: 23,
            bottom: 38,
            ..rect(535, 608)
        };
        assert!(are_stacked_checkboxes(clipboard, file));
        assert_eq!(checkbox_column_left(&[clipboard, file]), Some(539));
        assert_eq!(
            checkbox_column_left(&[clipboard, RECT { ..clipboard }]),
            None
        );
        let other = RECT {
            top: 81,
            bottom: 96,
            ..rect(441, 600)
        };
        assert!(!are_stacked_checkboxes(file, other));
    }

    #[test]
    fn combo_shrinks_to_keep_gap_before_right_button() {
        let bridged_to = rect(1099, 1477);
        assert_eq!(dropdown_width_for_button_gap(bridged_to, 1476), Some(371));
        assert_eq!(dropdown_width_for_button_gap(rect(1099, 1470), 1476), None);
        assert_eq!(dropdown_width_for_button_gap(rect(1099, 1140), 1125), None);
    }

    #[test]
    fn right_button_column_uses_median_edge_and_widest_caption() {
        let automatic = RECT {
            top: 0,
            bottom: 22,
            ..rect(1476, 1567)
        };
        let nat = RECT {
            top: 28,
            bottom: 50,
            ..rect(1465, 1558)
        };
        let dhcp = RECT {
            top: 124,
            bottom: 146,
            ..rect(1456, 1557)
        };
        assert_eq!(
            right_button_stack_geometry(&[automatic, nat, dhcp]),
            Some((1558, 101))
        );
        assert_eq!(
            dropdown_width_for_button_gap(rect(1099, 1472), 1457),
            Some(352)
        );
    }

    #[test]
    fn spinner_headers_follow_their_edit_updown_columns() {
        let header = |left, right| RECT {
            top: 191,
            bottom: 205,
            ..rect(left, right)
        };
        let column = |left, right| RECT {
            top: 209,
            bottom: 230,
            ..rect(left, right)
        };
        let columns = [column(115, 198), column(204, 286), column(292, 371)];
        assert_eq!(spinner_header_target(header(104, 187), &columns), Some(115));
        assert_eq!(spinner_header_target(header(193, 276), &columns), Some(204));
        assert_eq!(spinner_header_target(header(282, 365), &columns), Some(292));
        assert_eq!(spinner_header_target(header(104, 110), &columns), None);
    }

    #[test]
    fn spinner_rows_sort_left_to_right_despite_vertical_jitter() {
        let spinner = |left, top| {
            let edit_rect = RECT {
                top,
                bottom: top + 21,
                ..rect(left, left + 66)
            };
            let updown_rect = RECT {
                top,
                bottom: top + 21,
                ..rect(left + 65, left + 83)
            };
            SpinnerPair {
                edit: std::ptr::null_mut(),
                edit_rect,
                updown: std::ptr::null_mut(),
                updown_rect,
            }
        };
        let mut spinners = vec![
            spinner(300, 100),
            spinner(100, 101),
            spinner(100, 130),
            spinner(300, 130),
        ];
        assert_eq!(sort_spinner_rows(&mut spinners), vec![(0, 2), (2, 4)]);
        assert_eq!(
            spinners
                .iter()
                .map(|spinner| spinner.edit_rect.left)
                .collect::<Vec<_>>(),
            vec![100, 300, 100, 300]
        );
    }
}
