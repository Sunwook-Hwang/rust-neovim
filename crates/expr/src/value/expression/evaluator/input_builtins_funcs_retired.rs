//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_evaluator_input_host`, the
//! `inputsave()` stack and `inputsecret()` flag, and the input builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

thread_local! {
    /// `ga_userinput`: the `inputsave()` stack of `tasave_T` items.
    static GA_USERINPUT: core::cell::UnsafeCell<GArray> = const {
        core::cell::UnsafeCell::new(GArray {
            len: 0,
            maxlen: 0,
            itemsize: TASAVE_SIZE,
            growsize: 4,
            data: ptr::null_mut(),
        })
    };
    /// `inputsecret_flag`: set while `inputsecret()` reads.
    static INPUTSECRET_FLAG: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

#[inline]
pub fn ga_userinput_ptr() -> *mut GArray {
    GA_USERINPUT.with(core::cell::UnsafeCell::get)
}

#[inline]
pub fn inputsecret_get() -> bool {
    INPUTSECRET_FLAG.get()
}

#[inline]
pub fn inputsecret_set(val: bool) {
    INPUTSECRET_FLAG.set(val);
}

/// `kUIMessages`.
pub(crate) const K_UI_MESSAGES: i32 = 4;
/// `sizeof(tasave_T)`.
pub(crate) const TASAVE_SIZE: i32 = 192;

/// `ui_has(kUIMessages)`.
pub use crate::upcalls_l6_ui::ui_has_messages as reovim_evaluator_input_messages;

funcs_retired::builtin_wrappers!(@nohost;
    f_input => super::reovim_f_input,
    f_inputdialog => super::reovim_f_inputdialog,
    f_inputsecret => super::reovim_f_inputsecret,
);
funcs_retired::builtin_wrappers!(@typed;
    f_feedkeys => super::reovim_f_feedkeys,
    f_fnameescape => super::reovim_f_fnameescape,
    f_inputlist => super::reovim_f_inputlist,
);
funcs_retired::builtin_wrappers!(@ret;
    f_inputrestore => super::reovim_f_inputrestore,
);
funcs_retired::builtin_wrappers!(@safe;
    f_inputsave => super::reovim_f_inputsave,
);
