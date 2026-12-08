//! API terminal responses validate before updating the canonical Vim variable owner.
use super::helpers;
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};
use core::ffi::CStr;

/// `VV_TERMRESPONSE`
const VV_TERMRESPONSE: i32 = 11;

use crate::autocmd::retired::do_termresponse_autocmd;

fn log_error(channel: u64, _kind: i64, message: String) {
    // ELOG(...) from the retired api/events.c helper (LOGLVL_ERR == 4).
    let text: *const u8 = if message.size != 0 {
        message.data
    } else {
        c"".as_ptr().cast()
    };
    // SAFETY: `text` is either a valid `ApiString` data pointer or a static empty C string.
    unsafe {
        let msg = crate::logging::cstr_lossy(text);
        crate::logging::log_fmt(
            4,
            core::ptr::null(),
            c"reovim_api_event_log",
            92,
            true,
            format_args!("async error on channel {}: {}", channel as i64, msg),
        );
    }
}

/// # Safety
/// Retains the Neovim `nvim_error_event` entry point contract.
pub unsafe extern "C" fn nvim_error_event(channel: u64, kind: i64, message: String) {
    log_error(channel, kind, message);
}

/// # Safety
/// Retains the Neovim `nvim_ui_term_event` entry point contract.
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
        if value.kind != 4 {
            helpers::expected(
                &mut *error,
                c"termresponse".as_ptr().cast(),
                helpers::typename(4),
                helpers::typename(value.kind),
            );
            return;
        }
        let response = value.data.string;
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            VV_TERMRESPONSE,
            response.data,
            response.size as isize,
        );
        do_termresponse_autocmd(response);
    }
}
