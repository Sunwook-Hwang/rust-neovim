//! API terminal responses validate before updating the canonical Vim variable owner.
use super::helpers::{self, array_items, string_bytes};
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};

/// `VV_TERMRESPONSE`
const VV_TERMRESPONSE: i32 = 11;

use crate::autocmd::retired::do_termresponse_autocmd;
use crate::event_args::ApiValue;
use reovim_base::clipboard_screens;

fn log_error(channel: u64, _kind: i64, message: String) {
    // ELOG(...) from the retired api/events.c helper (LOGLVL_ERR == 4).
    let mut text = format!("async error on channel {}: ", channel as i64).into_bytes();
    text.extend_from_slice(helpers::text_bytes(&message));
    crate::logging::log_bytes(4, c"reovim_api_event_log", 92, &text);
}

/// `nvim_error_event()`.
pub extern "C" fn nvim_error_event(channel: u64, kind: i64, message: String) {
    log_error(channel, kind, message);
}

/// `nvim_ui_term_event("clipboard", [request, text, reason])`: what a screen with the option `rvim_clipboard` answers
/// to the event `clipboard_get`. Without a text it could not tell, for the reason, if it gives one. With the request 0:
/// `[0, nil, "changed"]` says the clipboard on that screen changed outside of rvim; any other reason is a warning for
/// the user. This runs also while the editor waits for an answer.
fn clipboard_answer(channel: u64, value: &Object) {
    let Some(ApiValue::Array(items)) = ApiValue::decode(value) else {
        return;
    };
    let [request, text, reason] = array_items(items) else {
        return;
    };
    let bytes = |value| match ApiValue::decode(value) {
        Some(ApiValue::String(text)) => Some(string_bytes(text).to_vec()),
        _ => None,
    };
    match ApiValue::decode(request) {
        Some(ApiValue::Integer(0)) => {
            let reason_bytes = bytes(reason).unwrap_or_default();
            if bytes(text).is_none() && reason_bytes == b"changed" {
                clipboard_screens::mark_outside_changed(channel);
                return;
            }
            let reason = std::ffi::CString::new(reason_bytes).unwrap_or_default();
            crate::event::loop_state::queue(move || {
                crate::message::give_warning_cstr(&reason, true, true);
            });
        }
        Some(ApiValue::Integer(request)) => {
            clipboard_screens::answered(clipboard_screens::Answer {
                request,
                text: bytes(text),
                reason: bytes(reason),
            })
        }
        _ => {}
    }
}

/// `nvim_ui_term_event()`.
pub extern "C-unwind" fn nvim_ui_term_event(
    channel: u64,
    event: String,
    value: Object,
    error: &mut Error,
) {
    if helpers::text_bytes(&event) == b"clipboard" {
        clipboard_answer(channel, &value);
        return;
    }
    if helpers::text_bytes(&event) != b"termresponse" {
        return;
    }
    let Some(response) = helpers::expect_string(&value, c"termresponse", error) else {
        return;
    };
    crate::value::expression::evaluator::vars::set_vim_string(
        VV_TERMRESPONSE,
        helpers::text_or_null(response),
    );
    do_termresponse_autocmd(helpers::string_bytes(response));
}
