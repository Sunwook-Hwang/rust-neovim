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

// The api/events.c host table and entry points now live here.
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
unsafe impl Sync for Host {}
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_events_host: Host = Host {
    helpers: &raw const helpers::reovim_api_helpers_host,
    // VV_TERMRESPONSE
    termresponse_index: 11,
    termresponse: do_termresponse_autocmd,
    log_error,
};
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
    channel: u64,
    event: String,
    value: Object,
    error: *mut Error,
) {
    unsafe {
        reovim_api_events_terminal(
            &crate::api::events::reovim_api_events_host,
            channel,
            event,
            value,
            error,
        )
    }
}
