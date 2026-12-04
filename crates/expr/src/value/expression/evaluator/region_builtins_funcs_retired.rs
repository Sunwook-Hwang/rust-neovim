//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_region_builtin_host`, its static
//! callbacks, and the `getregion()`/`getregionpos()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use crate::message::FormatArg;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// Reports an invalid `getregion()` argument.
pub unsafe extern "C" fn reovim_region_diagnostic(kind: i32, number: i32, text: *const u8) {
    unsafe {
        match kind {
            0 => {
                crate::message::emsg((&raw const e_buffer_is_not_loaded).cast());
            }
            1 => {
                let n = FormatArg::Signed(i64::from(number));
                crate::message::semsg_fmt((&raw const e_invalid_line_number_nr).cast(), &[n]);
            }
            2 => {
                let n = FormatArg::Signed(i64::from(number));
                crate::message::semsg_fmt((&raw const e_invalid_column_number_nr).cast(), &[n]);
            }
            _ => {
                let args = [
                    FormatArg::Str(c"type".as_ptr().cast()),
                    FormatArg::Str(text),
                ];
                crate::message::semsg_fmt((&raw const e_invargNval).cast(), &args);
            }
        }
    }
}
/// `assert(condition)`.
pub extern "C" fn reovim_region_assert(condition: bool) {
    debug_assert!(condition);
}

funcs_retired::builtin_wrappers!(@nohost;
    f_getregion => super::reovim_region_strings,
    f_getregionpos => super::reovim_region_ranges,
);
