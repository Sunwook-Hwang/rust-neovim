//! API terminal responses validate before updating the canonical Vim variable owner.
use super::helpers;
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};
use core::ffi::CStr;
#[repr(C)]
pub struct Host {
    pub helpers: *const helpers::Host,
    pub termresponse_index: i32,
    pub termresponse: unsafe extern "C-unwind" fn(String),
    pub log_error: unsafe extern "C" fn(u64, i64, String),
}
/// # Safety
/// Host and borrowed API strings/objects obey Native lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_api_events_terminal(
    host: *const Host,
    _channel: u64,
    event: String,
    value: Object,
    error: *mut Error,
) {
    unsafe {
        let h = &*host;
        if CStr::from_ptr(event.data.cast()).to_bytes() != b"termresponse" {
            return;
        }
        let helpers = &*h.helpers;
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
            h.termresponse_index,
            response.data,
            response.size as isize,
        );
        (h.termresponse)(response);
    }
}
/// # Safety
/// Host and message storage remain valid for the synchronous logging call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_events_error(
    host: *const Host,
    channel: u64,
    kind: i64,
    message: String,
) {
    unsafe { ((*host).log_error)(channel, kind, message) }
}
crate::foundations::layout!(
    reovim_api_events_layout,
    Host {
        helpers,
        termresponse_index,
        termresponse,
        log_error
    }
);
