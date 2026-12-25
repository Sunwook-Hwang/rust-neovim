//! Retired `viml/parser/parser.c` helpers used by the Rust VimL parser.
#![allow(unused_imports, non_upper_case_globals)]

// One block for both retired files: the C objects their host initializers named.
#[inline]
pub(super) fn reovim_text_gettext(message: &'static core::ffi::CStr) -> *const u8 {
    crate::text::strings_retired::reovim_text_gettext(message.as_ptr().cast()).cast_const()
}

pub(super) use crate::ffi::libc_ext::stderr;

/// `static void reovim_viml_check(bool condition) { assert(condition); }`: the Release
/// build defines NDEBUG, so the assertion is compiled out.
pub(crate) extern "C" fn reovim_viml_check(_condition: bool) {}
