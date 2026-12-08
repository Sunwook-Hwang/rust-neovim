//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_register_builtin_host`, its static
//! callbacks, and the register builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `YREG_YANK`, `DELETION_REGISTER`, `STAR_REGISTER`, `PLUS_REGISTER`.
pub(crate) const YREG_YANK: i32 = 1;
pub(crate) const DELETION_REGISTER: i32 = 36;
pub(crate) const STAR_REGISTER: i32 = 37;
pub(crate) const PLUS_REGISTER: i32 = 38;

/// `get_register_name()` (register.h): the character name of register number `num`.
fn register_name(num: i32) -> i32 {
    match num {
        -1 => i32::from(b'"'),
        0..=9 => num + i32::from(b'0'),
        DELETION_REGISTER => i32::from(b'-'),
        STAR_REGISTER => i32::from(b'*'),
        PLUS_REGISTER => i32::from(b'+'),
        _ => num + i32::from(b'a') - 10,
    }
}

/// `get_register_name(get_unname_register())`.
pub(super) fn unnamed_name() -> i32 {
    // SAFETY: L5 register lookup on the main thread.
    let raw = unsafe { get_unname_register() };
    register_name(raw)
}
/// `get_yank_register(name, YREG_YANK)`.
pub(super) fn select_yank(name: i32) {
    // SAFETY: L5 register selection on the main thread.
    unsafe {
        get_yank_register(name, YREG_YANK);
    }
}

funcs_retired::builtin_wrappers!(@typed;
    f_getreg => super::reovim_f_getreg,
    f_getreginfo => super::reovim_f_getreginfo,
    f_getregtype => super::reovim_f_getregtype,
    f_setreg => super::reovim_f_setreg,
);
funcs_retired::builtin_wrappers!(@ret;
    f_reg_executing => super::reovim_f_reg_executing,
    f_reg_recorded => super::reovim_f_reg_recorded,
    f_reg_recording => super::reovim_f_reg_recording,
);
