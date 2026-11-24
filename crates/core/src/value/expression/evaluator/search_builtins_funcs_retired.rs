//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_search_builtin_host`, its static
//! callbacks, `do_searchpair()` and the `search*()` table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::options::{OptionData, OptionString, OptionValue};
use core::ffi::CStr;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `kOptCpoptions`, `kOptValTypeString`.
pub(crate) const K_OPT_CPOPTIONS: i32 = 61;
pub(crate) const K_OPT_VAL_TYPE_STRING: i32 = 2;

/// `set_option_value_give_err(kOptCpoptions, CSTR_AS_OPTVAL(value), 0)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_search_restore_option(value: *const u8) {
    unsafe {
        let size = if value.is_null() {
            0
        } else {
            CStr::from_ptr(value.cast()).count_bytes()
        };
        let value = OptionValue {
            kind: K_OPT_VAL_TYPE_STRING,
            data: OptionData {
                string: OptionString {
                    data: value.cast_mut(),
                    size,
                },
            },
        };
        set_option_value_give_err(K_OPT_CPOPTIONS, value, 0);
    }
}
/// `assert(condition)`.
#[unsafe(no_mangle)]
pub extern "C" fn reovim_search_assert(condition: bool) {
    debug_assert!(condition);
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_search_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    flags: &raw const remaining_builtins::remaining_builtins_funcs_retired::reovim_search_flag_host,
    wrapscan: &raw mut p_ws,
    cpoptions: &raw mut p_cpo,
    empty_option: &raw mut empty_string_option,
    window: (&raw const curwin).cast(),
    buffer: &raw const curbuf,
    // offsetof(win_T, w_cursor / w_set_curswant)
    cursor: 136,
    wanted: 152,
    clock: os_hrtime,
    search: searchit,
    check: check_cursor,
    mark: setpcmark,
    previous: decl,
    next: incl,
    restore_option: reovim_search_restore_option,
    free_option: free_string_option,
    string: tv_get_string,
    checked_string: tv_get_string_chk,
    invalid: rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid,
    assertion: reovim_search_assert,
};

/// # Safety
/// As the C function.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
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
    unsafe {
        super::reovim_search_pair(
            spat,
            mpat,
            epat,
            dir,
            skip,
            flags,
            match_pos,
            lnum_stop,
            time_limit,
            &reovim_search_builtin_host,
        )
    }
}

funcs_retired::builtin_wrappers!(@last &raw const reovim_search_builtin_host;
    f_search => super::reovim_f_search,
    f_searchpair => super::reovim_f_searchpair,
    f_searchpairpos => super::reovim_f_searchpairpos,
    f_searchpos => super::reovim_f_searchpos,
);
