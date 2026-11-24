//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_screen_builtin_host` and the screen
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

// SAFETY: the host only names immutable tables and C services.
unsafe impl Sync for ScreenBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_screen_builtin_host: ScreenBuiltinHost = ScreenBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    flush: msg_scroll_flush,
    grid: ui_comp_get_grid_at_coord,
    character: grid_getchar,
    decode: schar_get,
    current_row: ui_current_row,
    current_column: ui_current_col,
};

funcs_retired::builtin_wrappers!(&raw const reovim_screen_builtin_host;
    f_screenattr => super::reovim_f_screenattr,
    f_screenchar => super::reovim_f_screenchar,
    f_screenchars => super::reovim_f_screenchars,
    f_screencol => super::reovim_f_screencol,
    f_screenrow => super::reovim_f_screenrow,
    f_screenstring => super::reovim_f_screenstring,
);
