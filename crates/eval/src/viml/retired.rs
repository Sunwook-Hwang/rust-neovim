//! Retired `viml/parser/parser.c` (REOVIM_RUST_CORE): its exported C entry points and the
//! `reovim_viml_reader_host` table now live here. Every pointer field names the same
//! object or function as the original C initializer (checked by
//! `tests/evalrpc_retired_viml_verify.py`).
#![allow(unused_imports, non_upper_case_globals)]
use super::{Line, State};
use core::ffi::c_void;

// One block for both retired files: the C objects their host initializers named.
#[inline]
pub(super) fn reovim_text_gettext(message: &'static core::ffi::CStr) -> *const u8 {
    // SAFETY: `&'static CStr` is guaranteed to be valid and NUL-terminated for `'static`.
    unsafe {
        crate::text::strings_retired::reovim_text_gettext(message.as_ptr().cast()).cast_const()
    }
}

pub(super) use crate::ffi::libc_ext::stderr;

/// `static void reovim_viml_check(bool condition) { assert(condition); }`: the Release
/// build defines NDEBUG, so the assertion is compiled out.
pub(crate) extern "C" fn reovim_viml_check(_condition: bool) {}

/// # Safety
/// Cookie points to the caller's live cursor into an array of ParserLine records.
pub unsafe extern "C" fn parser_simple_get_line(cookie: *mut c_void, ret_pline: *mut Line) {
    // SAFETY: Caller satisfies `reovim_viml_simple_line` cursor/line contract.
    unsafe { super::reovim_viml_simple_line(cookie, ret_pline) }
}

/// # Safety
/// Parser state was initialized by `viml_parser_init` and is not used afterwards.
pub unsafe extern "C" fn viml_parser_destroy(pstate: *mut State) {
    // SAFETY: Caller satisfies `reovim_viml_destroy` state ownership contract.
    unsafe { super::reovim_viml_destroy(pstate) }
}
