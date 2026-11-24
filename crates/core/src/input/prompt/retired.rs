//! Retired `input.c` (REOVIM_RUST_CORE): its three C entry points, the
//! `reovim_prompt_input_host` table and the `static` translation callback the table named
//! now live here. Every pointer names the same object or function as the original C
//! initializer (checked by `tests/input_retired_input_verify.py`).
#![allow(non_upper_case_globals)]
use super::{PromptHost, reovim_ask_yesno, reovim_get_keystroke, reovim_prompt_for_input};
use crate::startup::globals_retired as globals;
use core::ffi::c_void;

/// The `static` `reovim_input_translation` of the retired file. `_()` does not translate
/// in this build (`ENABLE_LIBINTL=OFF`), so it returns its argument.
unsafe extern "C" fn reovim_input_native_translation(text: *const u8) -> *const u8 {
    text
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/input_retired_input_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_input_native_callbacks: [NativeCallback; 1] =
    [NativeCallback(reovim_input_native_translation as *const ())];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for PromptHost {}

// The prompt kernels read `utf8len_tab` as `crate::utf8::lead_length`, `msg_scrolled`,
// `keep_msg` and `keep_msg_hl_id` through the message host (`buffers->input->messages`),
// and `HLF_R`, `EXPAND_NOTHING` and the `K_*` keys as Rust constants, so the table no
// longer carries those fields.
#[unsafe(no_mangle)]
pub static reovim_prompt_input_host: PromptHost = PromptHost {
    buffers: &raw const crate::input::buffer::retired::reovim_input_buffer_host,
    os: &raw const crate::input::os::retired::reovim_os_input_host,
    options: (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast(),
    allocation: &raw const crate::foundations::memory_retired::reovim_allocation_host,
    mapped_control_c: (&raw mut globals::mapped_ctrl_c).cast(),
    no_wait: (&raw mut globals::no_wait_return).cast(),
    wait_return: (&raw mut globals::need_wait_return).cast(),
    command_row: (&raw mut globals::cmdline_row).cast(),
    message_row: (&raw const globals::msg_row).cast(),
    translate: reovim_input_native_translation,
};

/// `ask_yesno()` of the retired file.
///
/// # Safety
/// `str` is a NUL-terminated prompt; native global state and prompt services are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ask_yesno(str: *const u8) -> i32 {
    unsafe { reovim_ask_yesno(str, &raw const reovim_prompt_input_host) }
}

/// `get_keystroke()` of the retired file.
///
/// # Safety
/// `events` is null or a live `MultiQueue`; native global state is live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_keystroke(events: *mut c_void) -> i32 {
    unsafe { reovim_get_keystroke(events, &raw const reovim_prompt_input_host) }
}

/// `prompt_for_input()` of the retired file.
///
/// # Safety
/// `prompt` is null or a NUL-terminated string; `mouse_used` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prompt_for_input(
    prompt: *mut u8,
    hl_id: i32,
    one_key: bool,
    mouse_used: *mut bool,
) -> i32 {
    unsafe {
        reovim_prompt_for_input(
            prompt,
            hl_id,
            one_key,
            mouse_used,
            &raw const reovim_prompt_input_host,
        )
    }
}
