//! Modal dialog guards.
//!
//! VMware displays validation errors through `MessageBoxW`.  The message box
//! owns user32-internal controls and is fully laid out before it is shown, so
//! changing fonts or control rectangles while it initialises can crash inside
//! COMCTL32/user32.  This module translates the message text up front and
//! marks the thread as "inside a message box"; every UI hook then stays
//! read-only for the duration of the modal loop.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use minhook::MinHook;

thread_local! {
    static IN_MESSAGE_BOX: Cell<u32> = const { Cell::new(0) };
}

static ORIGINAL_MESSAGE_BOX_W: AtomicUsize = AtomicUsize::new(0);

type MessageBoxWFn =
    unsafe extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32;

pub unsafe fn install() -> usize {
    if ORIGINAL_MESSAGE_BOX_W.load(Ordering::Relaxed) != 0 {
        return 0;
    }
    match MinHook::create_hook_api("user32.dll", "MessageBoxW", message_box_w as *mut c_void) {
        Ok(original) => {
            ORIGINAL_MESSAGE_BOX_W.store(original as usize, Ordering::Relaxed);
            1
        }
        Err(_) => 0,
    }
}

/// True while the current thread is inside `MessageBoxW` (including its paint
/// and modal message loop).  Hooks must not mutate UI state in this window.
pub fn in_message_box() -> bool {
    IN_MESSAGE_BOX.with(Cell::get) != 0
}

struct MessageboxGuard;

impl MessageboxGuard {
    fn enter() -> Self {
        IN_MESSAGE_BOX.with(|flag| flag.set(flag.get().saturating_add(1)));
        Self
    }
}

impl Drop for MessageboxGuard {
    fn drop(&mut self) {
        IN_MESSAGE_BOX.with(|flag| flag.set(flag.get().saturating_sub(1)));
    }
}

unsafe extern "system" fn message_box_w(
    owner: *mut c_void,
    text: *const u16,
    caption: *const u16,
    flags: u32,
) -> i32 {
    let address = ORIGINAL_MESSAGE_BOX_W.load(Ordering::Relaxed);
    if address == 0 {
        return 0;
    }
    let original: MessageBoxWFn = std::mem::transmute(address);
    let _guard = MessageboxGuard::enter();

    let translated_text = crate::text_bridge::translate_wide(text, -1);
    let translated_caption = crate::text_bridge::translate_wide(caption, -1);
    let text_pointer = translated_text
        .as_ref()
        .map_or(text, |value| value.as_ptr());
    let caption_pointer = translated_caption
        .as_ref()
        .map_or(caption, |value| value.as_ptr());

    original(owner, text_pointer, caption_pointer, flags)
}
