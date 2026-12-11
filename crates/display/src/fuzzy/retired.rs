//! Retired `fuzzy.c` (REOVIM_RUST_CORE): its C entry points, the `reovim_fuzzy_host`
//! table and the `static` callbacks the table named now live here. Every scalar host
//! field is the value of the original C initializer and every pointer names the same
//! object or function (checked by `tests/misc_retired_fuzzy_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Item, StringMatch};
use crate::{
    garray::GArray,
    startup::globals_retired,
    value::{Value, mbyte::Position},
};
use core::ffi::{CStr, c_void};

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
pub(crate) unsafe extern "C" fn reovim_fuzzy_native_error(
    kind: i32,
    name: *const u8,
    value: *const u8,
) {
    use crate::message::{FormatArg, semsg_fmt};
    unsafe {
        match kind {
            0 => semsg_fmt(
                reovim_base::errors::E_LISTARG.as_ptr().cast(),
                &[FormatArg::Str(name)],
            ),
            1 => semsg_fmt(
                reovim_base::errors::E_INVARG2.as_ptr().cast(),
                &[FormatArg::Str(name)],
            ),
            2 => semsg_fmt(
                reovim_base::errors::E_INVARGNVAL.as_ptr().cast(),
                &[FormatArg::Str(name), FormatArg::Str(value)],
            ),
            _ => semsg_fmt(
                reovim_base::errors::E_INVARGVAL.as_ptr().cast(),
                &[FormatArg::Str(name)],
            ),
        };
    }
}
unsafe extern "C" fn reovim_fuzzy_native_sort_strings(
    items: *mut StringMatch,
    count: usize,
    functions: bool,
) {
    if count <= 1 || items.is_null() {
        return;
    }
    // SAFETY: Caller passes non-null `items` with at least `count` initialized `StringMatch` elements.
    let slice = unsafe { core::slice::from_raw_parts_mut(items, count) };
    if functions {
        slice.sort_unstable_by(super::string_order::<true>);
    } else {
        slice.sort_unstable_by(super::string_order::<false>);
    }
}
unsafe extern "C" fn reovim_fuzzy_native_sort_items(items: *mut Item, count: usize) {
    if count <= 1 || items.is_null() {
        return;
    }
    // SAFETY: Caller passes non-null `items` with at least `count` initialized `Item` elements.
    let slice = unsafe { core::slice::from_raw_parts_mut(items, count) };
    slice.sort_unstable_by(|a, b| {
        // SAFETY: Every `Item` carries valid NUL-terminated `pattern` and `text` pointers.
        unsafe { super::item_order(a, b, CStr::from_ptr(a.pattern.cast()).count_bytes()) }
    });
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/misc_retired_fuzzy_verify.py`.
pub static reovim_fuzzy_native_callbacks: [NativeCallback; 3] = [
    NativeCallback(reovim_fuzzy_native_error as *const ()),
    NativeCallback(reovim_fuzzy_native_sort_items as *const ()),
    NativeCallback(reovim_fuzzy_native_sort_strings as *const ()),
];

// C entry points of the retired file; each calls the Rust kernel.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg),*) }
        }
    )*};
}
entry! {
    fuzzy_match => reovim_fuzzy_match(text: *mut u8, pat_arg: *const u8, matchseq: bool,
        out_score: *mut i32, matches: *mut u32, max_matches: i32) -> bool;
    f_matchfuzzy => reovim_f_matchfuzzy(argvars: *mut Value, rettv: *mut Value,
        fptr: *mut c_void) -> ();
    f_matchfuzzypos => reovim_f_matchfuzzypos(argvars: *mut Value, rettv: *mut Value,
        fptr: *mut c_void) -> ();
    fuzzy_match_str => reovim_fuzzy_match_str(text: *mut u8, pat: *const u8) -> i32;
    fuzzy_match_str_with_pos => reovim_fuzzy_match_str_with_pos(text: *mut u8, pat: *const u8)
        -> *mut GArray;
    fuzzy_match_str_in_line => reovim_fuzzy_match_str_in_line(ptr: *mut *mut u8, pat: *mut u8,
        len: *mut i32, current_pos: *mut Position, score: *mut i32) -> bool;
    search_for_fuzzy_match => reovim_search_for_fuzzy_match(buf: *mut c_void,
        pos: *mut Position, pattern: *mut u8, dir: i32, start_pos: *mut Position,
        len: *mut i32, ptr: *mut *mut u8, score: *mut i32) -> bool;
    fuzmatch_str_free => reovim_fuzmatch_str_free(fuzmatch: *mut StringMatch, count: i32) -> ();
    fuzzymatches_to_strmatches => reovim_fuzzymatches_to_strmatches(fuzmatch: *mut StringMatch,
        matches: *mut *mut *mut u8, count: i32, funcsort: bool) -> ();
}
