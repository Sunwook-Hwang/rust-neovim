//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_region_builtin_host`, its static
//! callbacks, and the `getregion()`/`getregionpos()` table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// Reports an invalid `getregion()` argument.
pub(super) fn reovim_region_diagnostic(kind: i32, number: i32, text: Option<&core::ffi::CStr>) {
    use crate::value::expression::safe_tv;
    match kind {
        0 => safe_tv::emit_error(c"E681: Buffer is not loaded"),
        1 => safe_tv::emit_number_error(c"E966: Invalid line number: %ld", i64::from(number)),
        2 => safe_tv::emit_number_error(c"E964: Invalid column number: %ld", i64::from(number)),
        _ => safe_tv::emit_string_error(
            c"E475: Invalid value for argument type: %s",
            text.unwrap_or(c"[NULL]"),
        ),
    }
}

funcs_retired::builtin_wrappers!(@typed;
    f_getregion => super::reovim_region_strings,
    f_getregionpos => super::reovim_region_ranges,
);
