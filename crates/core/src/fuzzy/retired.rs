//! Retired `fuzzy.c` (REOVIM_RUST_CORE): its C entry points, the `reovim_fuzzy_host`
//! table and the `static` callbacks the table named now live here. Every scalar host
//! field is the value of the original C initializer and every pointer names the same
//! object or function (checked by `tests/misc_retired_fuzzy_verify.py`).
#![allow(non_upper_case_globals)]
use super::{FuzzyHost, Item, StringMatch};
use crate::{
    codec::REOVIM_BINARY_CODEC_HOST,
    garray::GArray,
    startup::globals_retired,
    value::{Callback, Value, mbyte::Position},
};
use core::ffi::c_void;

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn callback_call(
        callback: *mut Callback,
        argcount: i32,
        argvars: *mut Value,
        rettv: *mut Value,
    ) -> bool;
    fn callback_free(callback: *mut Callback);
    fn xstrdup(string: *const u8) -> *mut u8;
    fn utf8proc_grapheme_break_stateful(a: i32, b: i32, state: *mut i32) -> bool;
    fn qsort(
        array: *mut c_void,
        count: usize,
        size: usize,
        compare: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
    static reovim_array_host: crate::garray::ArrayHost;
}
use crate::value::expression::text::retired::entry_vim_iswordc as vim_iswordc;
use crate::value::mbyte::retired::{mb_islower, mb_isupper, reovim_unicode_property};
use crate::value::typval_retired::{
    entry_tv_check_for_nonnull_dict_arg as tv_check_for_nonnull_dict_arg,
    entry_tv_dict_get_string as tv_dict_get_string,
};

/// `offsetof(buf_T, b_chartab)` of the original initializer.
const B_CHARTAB: usize = 5592;

// `static` comparators of the retired file: thin wrappers around the Rust kernels, handed
// to `qsort` by the sort callbacks below exactly as the C callbacks did.
unsafe extern "C" fn fuzzy_match_item_compare(s1: *const c_void, s2: *const c_void) -> i32 {
    unsafe { super::reovim_fuzzy_match_item_compare(s1, s2, &raw const reovim_fuzzy_host) }
}
unsafe extern "C" fn fuzzy_match_str_compare(s1: *const c_void, s2: *const c_void) -> i32 {
    unsafe { super::reovim_fuzzy_match_str_compare(s1, s2, &raw const reovim_fuzzy_host) }
}
unsafe extern "C" fn fuzzy_match_func_compare(s1: *const c_void, s2: *const c_void) -> i32 {
    unsafe { super::reovim_fuzzy_match_func_compare(s1, s2, &raw const reovim_fuzzy_host) }
}

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_fuzzy_native_error(kind: i32, name: *const u8, value: *const u8) {
    use crate::message::{FormatArg, semsg_fmt};
    unsafe {
        match kind {
            0 => semsg_fmt(
                (&raw const globals_retired::e_listarg).cast(),
                &[FormatArg::Str(name)],
            ),
            1 => semsg_fmt(
                (&raw const globals_retired::e_invarg2).cast(),
                &[FormatArg::Str(name)],
            ),
            2 => semsg_fmt(
                (&raw const globals_retired::e_invargNval).cast(),
                &[FormatArg::Str(name), FormatArg::Str(value)],
            ),
            _ => semsg_fmt(
                (&raw const globals_retired::e_invargval).cast(),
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
    unsafe {
        qsort(
            items.cast(),
            count,
            size_of::<StringMatch>(),
            if functions {
                fuzzy_match_func_compare
            } else {
                fuzzy_match_str_compare
            },
        )
    }
}
unsafe extern "C" fn reovim_fuzzy_native_sort_items(items: *mut Item, count: usize) {
    unsafe {
        qsort(
            items.cast(),
            count,
            size_of::<Item>(),
            fuzzy_match_item_compare,
        )
    }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/misc_retired_fuzzy_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_fuzzy_native_callbacks: [NativeCallback; 3] = [
    NativeCallback(reovim_fuzzy_native_error as *const ()),
    NativeCallback(reovim_fuzzy_native_sort_items as *const ()),
    NativeCallback(reovim_fuzzy_native_sort_strings as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for FuzzyHost {}

#[unsafe(no_mangle)]
pub static reovim_fuzzy_host: FuzzyHost = FuzzyHost {
    dictionary_string: tv_dict_get_string,
    values: (&raw const crate::value::typval_retired::reovim_value_host).cast(),
    completion: (&raw const crate::input::complete::retired::reovim_complete_host).cast(),
    callback_call,
    callback_free,
    dictionary_argument: tv_check_for_nonnull_dict_arg,
    argument_error: reovim_fuzzy_native_error,
    sort_items: reovim_fuzzy_native_sort_items,
    codecs: &REOVIM_BINARY_CODEC_HOST,
    arrays: &raw const reovim_array_host,
    mbyte: (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast(),
    word: vim_iswordc,
    upper: mb_isupper,
    lower: mb_islower,
    save_string: xstrdup,
    sort_strings: reovim_fuzzy_native_sort_strings,
    property: reovim_unicode_property,
    buffer_chartab: B_CHARTAB,
    breaks: utf8proc_grapheme_break_stateful,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg,)* &raw const reovim_fuzzy_host) }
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
