//! Retired `input.c` (REOVIM_RUST_CORE): its three C entry points, the
//! `reovim_prompt_input_host` table and the `static` translation callback the table named
//! now live here. Every scalar host field is the value of the original C initializer and
//! every pointer names the same object or function, except four collapsed fields that are
//! null (see the table below; checked by `tests/input_retired_input_verify.py`).
#![allow(non_upper_case_globals)]
use super::{PromptHost, reovim_ask_yesno, reovim_get_keystroke, reovim_prompt_for_input};
use crate::{
    allocation::AllocationHost, input::buffer::BufferHost, input::os::OsHost, options::OptionHost,
};
use core::{ffi::c_void, ptr};

// Declarations mirror the C globals; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_input_buffer_host: BufferHost;
    static reovim_os_input_host: OsHost;
    static reovim_option_host: OptionHost;
    static reovim_allocation_host: AllocationHost;
    static mut mapped_ctrl_c: i32;
    static mut no_wait_return: i32;
    static mut need_wait_return: bool;
    static mut cmdline_row: i32;
    static msg_row: i32;
}

/// `HLF_R` (`hlf_T`).
const HLF_R: i32 = 18;
/// `EXPAND_NOTHING`.
const EXPAND_NOTHING: i32 = 0;
/// `K_IGNORE` = `TERMCAP2KEY(KS_EXTRA, KE_IGNORE)`.
const K_IGNORE: i32 = -13821;
/// `K_LEFTMOUSE` = `TERMCAP2KEY(KS_EXTRA, KE_LEFTMOUSE)`.
const K_LEFTMOUSE: i32 = -11517;
/// `K_ZERO` = `TERMCAP2KEY(KS_ZERO, KE_FILLER)`.
const K_ZERO: i32 = -22783;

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

// `byte_lengths`, `scrolled`, `keep_message` and `keep_highlight` are null: the prompt
// kernels read `utf8len_tab` as `crate::utf8::lead_length` and `msg_scrolled`, `keep_msg`
// and `keep_msg_hl_id` through the message host they already reach (`buffers->input->
// messages`), so this table no longer names those C globals. The fields stay for the
// layout of `reovim_input_prompt_defs.h`, which C files still include.
#[unsafe(no_mangle)]
pub static reovim_prompt_input_host: PromptHost = PromptHost {
    buffers: &raw const reovim_input_buffer_host,
    os: &raw const reovim_os_input_host,
    options: &raw const reovim_option_host,
    allocation: &raw const reovim_allocation_host,
    byte_lengths: ptr::null(),
    mapped_control_c: &raw mut mapped_ctrl_c,
    no_wait: &raw mut no_wait_return,
    wait_return: &raw mut need_wait_return,
    scrolled: ptr::null(),
    keep_message: ptr::null(),
    keep_highlight: ptr::null(),
    command_row: &raw mut cmdline_row,
    message_row: &raw const msg_row,
    return_highlight: HLF_R,
    expand_nothing: EXPAND_NOTHING,
    ignore_key: K_IGNORE,
    left_mouse: K_LEFTMOUSE,
    zero_key: K_ZERO,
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
