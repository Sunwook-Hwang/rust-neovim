//! The callbacks that nvim exports by name although other crates define them: a C caller passes an
//! `optset_T`, the Rust functions take an [`OptionSet`].
use super::option_retired::table_callbacks as rust;
use super::*;
use crate::option_callbacks::{self, CallbackUse};
use core::ffi::c_void;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::cstr_arg::CStrArg;
use reovim_base::options_consts::{ErrorRoom, OldValue};

/// nvim's `optset_T` (`spec/option_defs.h`). Only C makes one.
#[repr(C)]
pub struct CallbackArguments<'a> {
    variable: *mut c_void,
    index: i32,
    flags: i32,
    old: [u64; 2],
    /// The new value: the options of these callbacks have a text.
    new: Option<CStrArg<'a>>,
    new_size: usize,
    value_checked: bool,
    value_changed: bool,
    restore_chartab: bool,
    error: *mut u8,
    error_size: usize,
    window: *mut c_void,
    buffer: *mut c_void,
}

const _: () = {
    assert!(size_of::<CallbackArguments<'_>>() == 88);
    assert!(core::mem::offset_of!(CallbackArguments<'_>, value_checked) == 48);
    assert!(core::mem::offset_of!(CallbackArguments<'_>, error) == 56);
    assert!(core::mem::offset_of!(CallbackArguments<'_>, buffer) == 80);
};

/// The callback of an option that every buffer has a function of. It takes the new value from
/// `arguments`, where there may be none, and not from the option.
fn set_function(arguments: Option<&CallbackArguments<'_>>, which: CallbackUse) -> *const u8 {
    let Some(given) = arguments else {
        return ptr::null();
    };
    let Some(buffer) =
        LiveBuffer::find(given.buffer).or_else(reovim_base::live_state::current_buffer)
    else {
        return ptr::null();
    };
    let (buffer, text) = (BufferNumber::of(buffer), CStrArg::text_or_empty(given.new));
    if option_callbacks::set_for_buffer_option(buffer, which, text, given.flags) {
        ptr::null()
    } else {
        INVALID_ARGUMENT.as_ptr().cast()
    }
}

/// Calls the callback of the option `index` for the buffer and the window in `arguments`, or for the
/// current ones. The address of the message that it returns, null for a value that is good.
fn call(
    arguments: Option<&CallbackArguments<'_>>,
    index: i32,
    callback: reovim_base::option_table::DidSetOption,
) -> *const u8 {
    let (flags, buffer, window) = match arguments {
        Some(given) => (given.flags, given.buffer, given.window),
        None => (0, ptr::null_mut(), ptr::null_mut()),
    };
    let buffer = LiveBuffer::find(buffer).or_else(reovim_base::live_state::current_buffer);
    let window = LiveWindow::find(window).or_else(reovim_base::live_state::current_window);
    let (Some(buffer), Some(window)) = (buffer, window) else {
        return ptr::null();
    };
    let owners = OptionOwners {
        buffer: Some(buffer),
        window: Some(window),
    };
    let option = lifecycle::reovim_get_option(index);
    let global = option.global_slot();
    let variable = if option.is_global_local() && flags & 2 == 0 {
        global
    } else {
        LOCAL_VARIABLES[index as usize].slot(owners).or(global)
    };
    let mut set = OptionSet {
        variable: variable.expect("an option has a value"),
        index,
        flags,
        old: OldValue::Unset,
        value_checked: false,
        value_changed: false,
        restore_chartab: false,
        error: ErrorRoom::new(0),
        window: window.to_mut(),
        buffer: buffer.to_mut(),
    };
    match callback(&mut set) {
        None => ptr::null(),
        Some(Cow::Borrowed(message)) => message.as_ptr().cast(),
        // Only 'langmap' makes a message of its own, for a value that is not taken, and C cannot write
        // the variable. So none is lost that the caller's buffer should get.
        Some(Cow::Owned(_)) => INVALID_ARGUMENT.as_ptr().cast(),
    }
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_completefunc(
    arguments: Option<&CallbackArguments<'_>>,
) -> *const u8 {
    set_function(arguments, CallbackUse::Complete)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_findfunc(arguments: Option<&CallbackArguments<'_>>) -> *const u8 {
    call(arguments, ids::K_OPT_FINDFUNC, rust::did_set_findfunc)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_langmap(arguments: Option<&CallbackArguments<'_>>) -> *const u8 {
    call(arguments, ids::K_OPT_LANGMAP, rust::did_set_langmap)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_omnifunc(arguments: Option<&CallbackArguments<'_>>) -> *const u8 {
    set_function(arguments, CallbackUse::Omni)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_operatorfunc(
    arguments: Option<&CallbackArguments<'_>>,
) -> *const u8 {
    call(
        arguments,
        ids::K_OPT_OPERATORFUNC,
        rust::did_set_operatorfunc,
    )
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_quickfixtextfunc(
    arguments: Option<&CallbackArguments<'_>>,
) -> *const u8 {
    call(
        arguments,
        ids::K_OPT_QUICKFIXTEXTFUNC,
        rust::did_set_quickfixtextfunc,
    )
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_runtimepackpath(
    arguments: Option<&CallbackArguments<'_>>,
) -> *const u8 {
    call(
        arguments,
        ids::K_OPT_RUNTIMEPATH,
        rust::did_set_runtimepackpath,
    )
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_tagfunc(arguments: Option<&CallbackArguments<'_>>) -> *const u8 {
    set_function(arguments, CallbackUse::Tag)
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn did_set_thesaurusfunc(
    arguments: Option<&CallbackArguments<'_>>,
) -> *const u8 {
    call(
        arguments,
        ids::K_OPT_THESAURUSFUNC,
        rust::did_set_thesaurusfunc,
    )
}
