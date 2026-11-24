//! Retired `viml/parser/parser.c` (REOVIM_RUST_CORE): its exported C entry points and the
//! `reovim_viml_reader_host` table now live here. Every pointer field names the same
//! object or function as the original C initializer (checked by
//! `tests/evalrpc_retired_viml_verify.py`).
#![allow(unused_imports, non_upper_case_globals)]
use super::{Host, Line, State};
use crate::value::mbyte::MbyteHost;
use core::ffi::c_void;

// One block for both retired files: the C objects their host initializers named.
#[inline]
pub(super) unsafe fn reovim_text_gettext(message: *const u8) -> *const u8 {
    unsafe { crate::text::strings_retired::reovim_text_gettext(message).cast_const() }
}

#[inline]
unsafe extern "C" fn xmalloc(size: usize) -> *mut c_void {
    unsafe { crate::allocation::xmalloc(size) }
}
#[inline]
unsafe extern "C" fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    unsafe { crate::allocation::xrealloc(ptr, size) }
}
#[inline]
unsafe extern "C" fn xfree(ptr: *mut c_void) {
    unsafe { crate::allocation::xfree(ptr) }
}
pub(super) use crate::keycodes::retired::reovim_key_host;
use crate::value::mbyte::retired::reovim_mbyte_host;

unsafe extern "C" {
    // `_()`: the removed static `reovim_viml_translate` was `return _(text);`, which is
    // exactly this remaining C helper.
    #[cfg_attr(target_os = "macos", link_name = "__stderrp")]
    pub(super) static stderr: *mut c_void;
}

/// `static void reovim_viml_check(bool condition) { assert(condition); }`: the Release
/// build defines NDEBUG, so the assertion is compiled out.
unsafe extern "C" fn reovim_viml_check(_condition: bool) {}

#[repr(transparent)]
pub struct ReaderWrap(pub(crate) Host);
unsafe impl Sync for ReaderWrap {}

#[unsafe(no_mangle)]
pub static reovim_viml_reader_host: ReaderWrap = ReaderWrap(Host {
    mbyte: &raw const reovim_mbyte_host,
    malloc: xmalloc,
    realloc: xrealloc,
    free: xfree,
    check: reovim_viml_check,
});

/// The `static` C callbacks the table named, for the layout test.
#[unsafe(no_mangle)]
pub static reovim_viml_reader_native_callbacks: [unsafe extern "C" fn(bool); 1] =
    [reovim_viml_check];

fn host() -> *const Host {
    &raw const reovim_viml_reader_host.0
}

/// # Safety
/// Cookie points to the caller's live cursor into an array of ParserLine records.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn parser_simple_get_line(cookie: *mut c_void, ret_pline: *mut Line) {
    unsafe { super::reovim_viml_simple_line(cookie, ret_pline) }
}

/// # Safety
/// Parser state is initialized and its position is on the final buffered line.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_parser_get_remaining_line(
    pstate: *mut State,
    ret_pline: *mut Line,
) -> bool {
    unsafe { super::reovim_viml_remaining_line(pstate, ret_pline, host()) }
}

/// # Safety
/// Parser state was initialized by `viml_parser_init` and is not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn viml_parser_destroy(pstate: *mut State) {
    unsafe { super::reovim_viml_destroy(pstate, host()) }
}
