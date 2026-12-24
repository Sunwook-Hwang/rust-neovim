//! API terminal responses validate before updating the canonical Vim variable owner.
use super::helpers;
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};
use core::ffi::CStr;

/// `VV_TERMRESPONSE`
const VV_TERMRESPONSE: i32 = 11;

use crate::autocmd::retired::do_termresponse_autocmd;

fn log_error(channel: u64, _kind: i64, message: String) {
    // ELOG(...) from the retired api/events.c helper (LOGLVL_ERR == 4).
    let mut text = format!("async error on channel {}: ", channel as i64).into_bytes();
    if message.size != 0 {
        // SAFETY: The data of an API string that is not empty is NUL-terminated.
        text.extend_from_slice(unsafe { CStr::from_ptr(message.data.cast()) }.to_bytes());
    }
    crate::logging::log_bytes(4, c"reovim_api_event_log", 92, &text);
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
        let Some(&response) = helpers::expect_string(&value, c"termresponse", &mut *error) else {
            return;
        };
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            VV_TERMRESPONSE,
            response.data,
            response.size as isize,
        );
        do_termresponse_autocmd(response);
    }
}
