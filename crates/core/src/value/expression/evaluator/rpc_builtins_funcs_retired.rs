//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_rpc_builtin_host`,
//! `reovim_server_builtin_host`, their static callbacks, `api_wrapper()` and the RPC/server
//! builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;
use crate::decoration::ApiString;
use crate::message::FormatArg;
use core::ffi::CStr;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `VIML_INTERNAL_CALL`: the internal-call channel id.
const VIML_INTERNAL_CALL: u64 = 1 << 63;

/// `semsg(_(e_invarg2), text)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_invalid(text: *const u8) {
    unsafe {
        crate::message::semsg_fmt(&raw const e_invarg2, &[FormatArg::Str(text)]);
    }
}
/// `semsg_multiline("emsg", e_api_error, text)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_api_error(text: *const u8) {
    unsafe {
        let format = CStr::from_ptr((&raw const e_api_error).cast());
        funcs_retired::semsg_multiline(c"emsg", format, &[FormatArg::Str(text)]);
    }
}
/// Reports the error of an `rpcrequest()` of `method` on `channel` (client `name`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_error(
    method: *const u8,
    channel: u64,
    name: *const u8,
    text: *const u8,
) {
    unsafe {
        if name.is_null() {
            funcs_retired::semsg_multiline(
                c"rpc_error",
                c"Invoking '%s' on channel %llu:\n%s",
                &[
                    FormatArg::Str(method),
                    FormatArg::Unsigned(channel),
                    FormatArg::Str(text),
                ],
            );
        } else {
            funcs_retired::semsg_multiline(
                c"rpc_error",
                c"Invoking '%s' on channel %llu (%s):\n%s",
                &[
                    FormatArg::Str(method),
                    FormatArg::Unsigned(channel),
                    FormatArg::Str(name),
                    FormatArg::Str(text),
                ],
            );
        }
    }
}
/// The peers `vim._core.server` lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_server_peers(
    args: ApiArray,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiObject {
    const CODE: &CStr = c"return require('vim._core.server').serverlist(...)";
    unsafe {
        crate::lua::converter::executor::nlua_exec(
            ApiString {
                data: CODE.as_ptr().cast_mut().cast(),
                size: CODE.count_bytes(),
            },
            ptr::null(),
            args,
            funcs_retired::K_RET_OBJECT,
            arena,
            err,
        )
    }
}
/// `ELOG("vim._core.serverlist failed: %s", text)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_server_log_error(text: *const u8) {
    unsafe {
        crate::logging::log_fmt(
            // LOGLVL_ERR
            4,
            ptr::null(),
            c"reovim_server_log_error",
            9804,
            true,
            format_args!(
                "vim._core.serverlist failed: {}",
                crate::logging::cstr_lossy(text)
            ),
        );
    }
}

// SAFETY: the hosts only name immutable tables and C services.
unsafe impl Sync for Host {}
unsafe impl Sync for ServerHost {}

#[unsafe(no_mangle)]
pub static reovim_rpc_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    provider: &raw const reovim_provider_host,
    allocation: &raw const reovim_allocation_host,
    to_object: reovim_api_vim_to_object_native,
    to_value: reovim_api_object_to_vim_native,
    take_value: reovim_api_object_to_vim_take_luaref_native,
    metadata: reovim_api_api_metadata_native,
    free_object: reovim_api_api_free_object_native,
    clear_error: reovim_api_api_clear_error_native,
    invalid: reovim_rpc_invalid,
    api_error: reovim_rpc_api_error,
    event: rpc_send_event,
    request: rpc_send_call,
    find_channel: reovim_channel_find_native,
    client_name: get_client_info,
    rpc_error: reovim_rpc_error,
    internal_id: VIML_INTERNAL_CALL,
};

#[unsafe(no_mangle)]
pub static reovim_server_builtin_host: ServerHost = ServerHost {
    rpc: &raw const reovim_rpc_builtin_host,
    addresses: server_address_list,
    peers: reovim_server_peers,
    log_error: reovim_server_log_error,
};

/// `api_wrapper()`: the table entry of every API function callable from Vimscript.
///
/// # Safety
/// `fptr.api_handler` is the entry's `method_handlers[]` element.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn api_wrapper(args: *mut Value, ret: *mut Value, fptr: funcs_retired::Data) {
    unsafe { super::reovim_rpc_api(args, ret, fptr.api_handler.cast(), &reovim_rpc_builtin_host) }
}

/// `"api_info()"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_api_info(_: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    unsafe { super::reovim_rpc_api_info(ret, &reovim_rpc_builtin_host) }
}

/// `"windowsversion()"` function.
///
/// # Safety
/// As every builtin.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_windowsversion(_: *mut Value, ret: *mut Value, _: funcs_retired::Data) {
    unsafe {
        super::reovim_rpc_windowsversion(
            ret,
            (&raw const windowsVersion).cast(),
            &reovim_rpc_builtin_host,
        )
    }
}

funcs_retired::builtin_wrappers!(@last &raw const reovim_rpc_builtin_host;
    f_rpcnotify => super::reovim_rpc_notify,
    f_rpcrequest => super::reovim_rpc_request,
);
funcs_retired::builtin_wrappers!(@last &raw const reovim_server_builtin_host;
    f_serverlist => super::reovim_rpc_serverlist,
);
