//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_search_builtin_host`, its static
//! callbacks, `do_searchpair()` and the `search*()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use crate::options::{OptionData, OptionString, OptionValue};
pub(super) use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `kOptCpoptions`, `kOptValTypeString`.
pub(crate) use crate::options::ids::K_OPT_CPOPTIONS;
pub(crate) const K_OPT_VAL_TYPE_STRING: i32 = 2;

/// `set_option_value_give_err(kOptCpoptions, CSTR_AS_OPTVAL(value), 0)`.
pub(super) fn reovim_search_restore_option(value: Option<&CStr>) {
    let (data, size) = match value {
        Some(s) => (s.as_ptr().cast_mut().cast(), s.count_bytes()),
        None => (ptr::null_mut(), 0),
    };
    let opt = OptionValue {
        kind: K_OPT_VAL_TYPE_STRING,
        data: OptionData {
            string: OptionString { data, size },
        },
    };
    // SAFETY: `K_OPT_CPOPTIONS` is a valid string option id and `opt` holds a valid C string or null.
    unsafe {
        set_option_value_give_err(K_OPT_CPOPTIONS, opt, 0);
    }
}

/// # Safety
/// As the C function.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn do_searchpair(
    spat: *const u8,
    mpat: *const u8,
    epat: *const u8,
    dir: i32,
    skip: *const Value,
    flags: i32,
    match_pos: *mut Position,
    lnum_stop: i32,
    time_limit: i64,
) -> i32 {
    // SAFETY: Caller supplies valid search pattern/skip/position pointers on the main thread.
    unsafe {
        super::reovim_search_pair(
            CStr::from_ptr(spat.cast()),
            CStr::from_ptr(mpat.cast()),
            CStr::from_ptr(epat.cast()),
            dir,
            skip.as_ref(),
            flags,
            match_pos.as_mut(),
            lnum_stop,
            time_limit,
        )
    }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_search => super::reovim_f_search,
    f_searchpair => super::reovim_f_searchpair,
    f_searchpairpos => super::reovim_f_searchpairpos,
    f_searchpos => super::reovim_f_searchpos,
);
