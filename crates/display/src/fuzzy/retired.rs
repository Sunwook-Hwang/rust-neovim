//! Retired `fuzzy.c` (REOVIM_RUST_CORE): its C entry points live here.
use super::StringMatch;
use crate::{
    garray::GArray,
    value::{Value, mbyte::Position},
};
use core::ffi::{CStr, c_void};

pub(super) enum FuzzyError<'a> {
    ListArg(&'a CStr),
    InvArg2(Option<&'a CStr>),
    InvArgNVal {
        name: &'a CStr,
        value: Option<&'a CStr>,
    },
    InvArgVal(&'a CStr),
}

pub(super) fn report_fuzzy_error(error: FuzzyError<'_>) {
    use crate::message::{FormatArg, semsg_fmt};
    match error {
        FuzzyError::ListArg(name) => {
            semsg_fmt(reovim_base::errors::E_LISTARG, &[FormatArg::Str(name)]);
        }
        FuzzyError::InvArg2(name) => {
            semsg_fmt(reovim_base::errors::E_INVARG2, &[FormatArg::from(name)]);
        }
        FuzzyError::InvArgNVal { name, value } => {
            semsg_fmt(
                reovim_base::errors::E_INVARGNVAL,
                &[FormatArg::Str(name), FormatArg::from(value)],
            );
        }
        FuzzyError::InvArgVal(name) => {
            semsg_fmt(reovim_base::errors::E_INVARGVAL, &[FormatArg::Str(name)]);
        }
    }
}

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
