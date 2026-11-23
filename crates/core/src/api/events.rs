//! API terminal responses validate before updating the canonical Vim variable owner.
use super::helpers;
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};
use core::ffi::CStr;

/// `VV_TERMRESPONSE`
const VV_TERMRESPONSE: i32 = 11;

unsafe extern "C-unwind" {
    fn do_termresponse_autocmd(sequence: String);
}
unsafe extern "C" {
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

unsafe extern "C" fn log_error(channel: u64, _kind: i64, message: String) {
    // ELOG(...) from the retired api/events.c helper (LOGLVL_ERR == 4).
    let text: *const u8 = if message.size != 0 {
        message.data
    } else {
        c"".as_ptr().cast()
    };
    unsafe {
        logmsg(
            4,
            core::ptr::null(),
            c"reovim_api_event_log".as_ptr().cast(),
            92,
            true,
            c"async error on channel %lld: %s".as_ptr().cast(),
            channel as i64,
            text,
        );
    }
}

/// # Safety
/// Retains the Neovim `nvim_error_event` entry point contract.
#[unsafe(export_name = "nvim_error_event")]
pub unsafe extern "C" fn nvim_error_event(channel: u64, kind: i64, message: String) {
    unsafe { log_error(channel, kind, message) }
}

/// # Safety
/// Retains the Neovim `nvim_ui_term_event` entry point contract.
#[unsafe(export_name = "nvim_ui_term_event")]
pub unsafe extern "C-unwind" fn nvim_ui_term_event(
    _channel: u64,
    event: String,
    value: Object,
    error: *mut Error,
) {
    unsafe {
        if CStr::from_ptr(event.data.cast()).to_bytes() != b"termresponse" {
            return;
        }
        let helpers = &helpers::reovim_api_helpers_host;
        if value.kind != 4 {
            helpers::expected(
                helpers,
                error,
                c"termresponse".as_ptr().cast(),
                helpers::reovim_api_api_typename(4),
                helpers::reovim_api_api_typename(value.kind),
            );
            return;
        }
        let response = value.data.string;
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            helpers.evaluator,
            VV_TERMRESPONSE,
            response.data,
            response.size as isize,
        );
        do_termresponse_autocmd(response);
    }
}
