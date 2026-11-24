//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_register_builtin_host`, its static
//! callbacks, and the register builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_register_unnamed_name() -> i32 {
    register_name(unsafe { get_unname_register() })
}
/// `get_yank_register(name, YREG_YANK)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_register_select_yank(name: i32) {
    unsafe {
        get_yank_register(name, YREG_YANK);
    }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for RegisterHost {}

#[unsafe(no_mangle)]
pub static reovim_register_builtin_host: RegisterHost = RegisterHost {
    evaluator: &raw const reovim_evaluator_host,
    text: &raw const reovim_text_host,
    // VV_REG
    vim_register: 32,
    // kGRegExprSrc, kGRegList
    flags: [2, 4],
    // kMTCharWise, kMTLineWise, kMTBlockWise, kMTUnknown
    motions: [0, 1, 2, -1],
    contents: get_reg_contents,
    register_type: get_reg_type,
    format_type: format_reg_type,
    unnamed_name: reovim_register_unnamed_name,
    executing: &raw const reg_executing,
    recording: &raw const reg_recording,
    recorded: &raw const reg_recorded,
    write_list: write_reg_contents_lst,
    write_string: write_reg_contents_ex,
    select_yank: reovim_register_select_yank,
    previous: op_reg_set_previous,
};

funcs_retired::builtin_wrappers!(&raw const reovim_register_builtin_host;
    f_getreg => super::reovim_f_getreg,
    f_getreginfo => super::reovim_f_getreginfo,
    f_getregtype => super::reovim_f_getregtype,
    f_reg_executing => super::reovim_f_reg_executing,
    f_reg_recorded => super::reovim_f_reg_recorded,
    f_reg_recording => super::reovim_f_reg_recording,
    f_setreg => super::reovim_f_setreg,
);
