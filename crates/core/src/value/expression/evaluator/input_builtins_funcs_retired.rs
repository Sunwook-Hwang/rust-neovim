//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_evaluator_input_host`, the
//! `inputsave()` stack and `inputsecret()` flag, and the input builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `ga_userinput`: the `inputsave()` stack of `tasave_T` items.
#[unsafe(no_mangle)]
pub static mut ga_userinput: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: TASAVE_SIZE,
    growsize: 4,
    data: ptr::null_mut(),
};
/// `inputsecret_flag`: set while `inputsecret()` reads.
#[unsafe(no_mangle)]
pub static mut inputsecret_flag: bool = false;

/// `kUIMessages`.
pub(crate) const K_UI_MESSAGES: i32 = 4;
/// `sizeof(tasave_T)`.
pub(crate) const TASAVE_SIZE: i32 = 192;

/// `ui_has(kUIMessages)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_evaluator_input_messages() -> bool {
    unsafe { ui_has(K_UI_MESSAGES) }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for InputBuiltinHost {}

#[unsafe(no_mangle)]
pub static reovim_evaluator_input_host: InputBuiltinHost = InputBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    options: &raw const reovim_option_host,
    buffer: &raw const reovim_input_buffer_host,
    saved: &raw mut ga_userinput,
    secret: &raw mut inputsecret_flag,
    stars: (&raw mut cmdline_star).cast(),
    verbose: (&raw const p_verbose).cast(),
    row: (&raw mut msg_row).cast(),
    rows: (&raw const Rows).cast(),
    lines_left: (&raw mut lines_left).cast(),
    scroll: (&raw mut msg_scroll).cast(),
    command_row: (&raw const cmdline_row).cast(),
    mouse_row: (&raw const mouse_row).cast(),
};

funcs_retired::builtin_wrappers!(&raw const reovim_evaluator_input_host;
    f_feedkeys => super::reovim_f_feedkeys,
    f_fnameescape => super::reovim_f_fnameescape,
    f_input => super::reovim_f_input,
    f_inputdialog => super::reovim_f_inputdialog,
    f_inputlist => super::reovim_f_inputlist,
    f_inputrestore => super::reovim_f_inputrestore,
    f_inputsave => super::reovim_f_inputsave,
    f_inputsecret => super::reovim_f_inputsecret,
);
