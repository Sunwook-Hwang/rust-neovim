//! Retired `sign.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`sign_map`, `sign_ns`, `expand_what`, the message/error text tables, the number
//! scratch buffer) and the `reovim_sign_host` table now live here. Every scalar is the
//! value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/misc_retired_sign_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Definition, builtins, commands};
use crate::value::{List, Value};
use core::ffi::c_void;

pub(super) use crate::fold::retired::entry_foldOpenCursor as foldOpenCursor;

/// `reovim_sign_error_texts` (the `N_()` markers are no-ops).
pub(super) static ERROR_TEXTS: [&core::ffi::CStr; 14] = [
    c"E239: Invalid sign text: %s",
    c"E155: Unknown sign: %s",
    reovim_base::errors::E_DICTREQ,
    c"E885: Not possible to change sign %s",
    reovim_base::errors::E_INVARG,
    reovim_base::errors::E_LISTREQ,
    c"E934: Cannot jump to a buffer that does not have a name",
    c"E159: Missing sign number",
    reovim_base::errors::E_ARGREQ,
    reovim_base::errors::E_INVARG2,
    reovim_base::errors::E_TRAILING_ARG,
    reovim_base::errors::E_INVALID_BUFFER_NAME_STR,
    c"E160: Unknown sign command: %s",
    c"E156: Missing sign name",
];

// C entry points of the retired `sign.c`, calling the Rust controllers directly.

/// # Safety
/// `buf` has at least `2 * MAX_SCHAR_SIZE + 1` writable bytes.
#[unsafe(export_name = "describe_sign_text")]
pub unsafe extern "C-unwind" fn describe_sign_text(buf: *mut u8, sign_text: &[u32; 2]) -> usize {
    let need = crate::grid::controller::schar_len(sign_text[0])
        + if sign_text[0] == 0 {
            0
        } else {
            crate::grid::controller::schar_len(sign_text[1])
        }
        + 1;
    // SAFETY: Caller supplies a writable output buffer of at least `need` bytes.
    let out = unsafe { core::slice::from_raw_parts_mut(buf, need) };
    super::describe_sign_text_into(out, sign_text)
}

/// # Safety
/// `text` is a writable NUL-terminated C string.
#[unsafe(export_name = "init_sign_text")]
pub unsafe extern "C-unwind" fn init_sign_text(
    sp: *mut Definition,
    sign_text: &mut [u32; 2],
    text: *mut u8,
) -> i32 {
    // SAFETY: Caller passes writable NUL-terminated `text`.
    let buffer = unsafe {
        let len = core::ffi::CStr::from_ptr(text.cast()).count_bytes();
        core::slice::from_raw_parts_mut(text, len + 1)
    };
    i32::from(super::init_sign_text_in_place(
        buffer,
        !sp.is_null(),
        sign_text,
    ))
}
