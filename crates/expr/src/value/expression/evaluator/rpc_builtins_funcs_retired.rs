//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_rpc_builtin_host`,
//! their static callbacks, `api_wrapper()` and the RPC/server
//! builtin table wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
pub(super) use super::*;
pub(super) use crate::decoration::ApiString;
pub(super) use crate::message::FormatArg;
pub(super) use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `VIML_INTERNAL_CALL`: the internal-call channel id.
pub(super) const VIML_INTERNAL_CALL: u64 = 1 << 63;

/// `semsg(_(e_invarg2), text)`.
pub(crate) fn rpc_invalid(text: &CStr) {
    // SAFETY: `e_invarg2` is static and `text` is a valid NUL-terminated C string.
    unsafe {
        crate::message::semsg_fmt(
            (&raw const e_invarg2).cast(),
            &[FormatArg::Str(text.as_ptr().cast())],
        );
    }
}
/// `semsg_multiline("emsg", e_api_error, text)`.
pub(super) fn rpc_api_error(text: &CStr) {
    // SAFETY: `e_api_error` is static and `text` is a valid NUL-terminated C string.
    unsafe {
        let format = CStr::from_ptr((&raw const e_api_error).cast());
        funcs_retired::semsg_multiline(c"emsg", format, &[FormatArg::Str(text.as_ptr().cast())]);
    }
}
/// Reports the error of an `rpcrequest()` of `method` on `channel` (client `name`).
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
pub(super) unsafe fn server_peers(
    args: ApiArray,
    arena: &mut Arena,
    err: &mut ApiError,
) -> ApiObject {
    const CODE: &CStr = c"return require('vim._core.server').serverlist(...)";
    // SAFETY: `args`, `arena`, and `err` satisfy the `nlua_exec` contract on the main thread.
    unsafe {
        crate::upcalls::nlua_exec(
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
pub(super) fn server_log_error(text: &CStr) {
    // SAFETY: Logging subsystem is live on the editor main thread.
    unsafe {
        crate::logging::log_fmt(
            // LOGLVL_ERR
            4,
            ptr::null(),
            c"reovim_server_log_error",
            9804,
            true,
            format_args!("vim._core.serverlist failed: {}", text.to_string_lossy()),
        );
    }
}

/// `api_wrapper()`: the table entry of every API function callable from Vimscript.
///
/// # Safety
/// `fptr.api_handler` is the entry's `method_handlers[]` element.
pub unsafe extern "C" fn api_wrapper(args: *mut Value, ret: *mut Value, fptr: Data) {
    // SAFETY: Builtin caller supplies valid 21-slot `args`, writable `ret`, and `api_handler` descriptor.
    let (args, ret, handler) = unsafe {
        (
            &mut *args.cast::<[Value; 21]>(),
            &mut *ret,
            &*fptr.api_handler.cast(),
        )
    };
    super::reovim_rpc_api(args, ret, handler);
}

/// `"api_info()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_api_info(_: *mut Value, ret: *mut Value, _: Data) {
    // SAFETY: Builtin caller supplies a valid writable `ret` Value on the editor thread.
    let ret = unsafe { &mut *ret };
    super::reovim_rpc_api_info(ret);
}

/// `"windowsversion()"` function.
///
/// # Safety
/// As every builtin.
pub unsafe extern "C" fn f_windowsversion(_: *mut Value, ret: *mut Value, _: Data) {
    // SAFETY: Builtin caller supplies writable `ret` Value and `windowsVersion` is a static C string.
    let (ret, version) = unsafe {
        (
            &mut *ret,
            CStr::from_ptr((&raw const windowsVersion).cast()),
        )
    };
    super::reovim_rpc_windowsversion(ret, version);
}

funcs_retired::builtin_wrappers!(@nohost;
    f_rpcnotify => super::reovim_rpc_notify,
    f_rpcrequest => super::reovim_rpc_request,
);
funcs_retired::builtin_wrappers!(@nohost;
    f_serverlist => super::reovim_rpc_serverlist,
);
