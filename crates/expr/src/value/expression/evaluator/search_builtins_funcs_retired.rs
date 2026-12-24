//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_search_builtin_host`, its static
//! callbacks, `do_searchpair()` and the `search*()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `kOptCpoptions`, `kOptValTypeString`.
pub(crate) use crate::options::ids::K_OPT_CPOPTIONS;
pub(crate) const K_OPT_VAL_TYPE_STRING: i32 = 2;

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

funcs_retired::builtin_wrappers!(@typed;
    f_search => super::reovim_f_search,
    f_searchpair => super::reovim_f_searchpair,
    f_searchpairpos => super::reovim_f_searchpairpos,
    f_searchpos => super::reovim_f_searchpos,
);
