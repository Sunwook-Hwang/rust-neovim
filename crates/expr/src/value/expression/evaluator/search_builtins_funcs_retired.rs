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
pub(super) unsafe fn reovim_search_restore_option(value: *const u8) {
    // SAFETY: `value` is null or a valid NUL-terminated `'cpoptions'` string on the main thread.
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
            spat, mpat, epat, dir, skip, flags, match_pos, lnum_stop, time_limit,
        )
    }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_search => super::reovim_f_search,
    f_searchpair => super::reovim_f_searchpair,
    f_searchpairpos => super::reovim_f_searchpairpos,
    f_searchpos => super::reovim_f_searchpos,
);
