//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_rpc_builtin_host`,
//! their static callbacks, `api_wrapper()` and the RPC/server
//! builtin table wrappers.
#![allow(non_upper_case_globals, dead_code)]
use super::funcs_retired::Data;
pub(super) use super::*;
pub(super) use crate::decoration::ApiString;
pub(super) use crate::message::FormatArg;
use crate::script::{Call, Keep};
pub(super) use core::ffi::CStr;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `VIML_INTERNAL_CALL`: the internal-call channel id.
pub(super) const VIML_INTERNAL_CALL: u64 = 1 << 63;

/// `semsg(_(e_invarg2), text)`.
pub(crate) fn rpc_invalid(text: &CStr) {
    crate::value::expression::safe_tv::emit_string_error(c"E475: Invalid argument: %s", text);
}
/// `semsg_multiline("emsg", e_api_error, text)`.
pub(super) fn rpc_api_error(text: &CStr) {
    crate::message::semsg_multiline_fmt(
        reovim_base::message_kind::MessageKind::Emsg,
        c"E5555: API call: %s",
        &[FormatArg::Str(text)],
    );
}
/// Reports the error of an `rpcrequest()` of `method` on `channel` (client `name`).
pub(super) fn reovim_rpc_error(
    method: &CStr,
    channel: u64,
    name: Option<&CStr>,
    text: FormatArg<'_>,
) {
    let method = FormatArg::Str(method);
    let channel = FormatArg::Unsigned(channel);
    match name {
        None => crate::message::semsg_multiline_fmt(
            reovim_base::message_kind::MessageKind::RpcError,
            c"Invoking '%s' on channel %llu:\n%s",
            &[method, channel, text],
        ),
        Some(name) => crate::message::semsg_multiline_fmt(
            reovim_base::message_kind::MessageKind::RpcError,
            c"Invoking '%s' on channel %llu (%s):\n%s",
            &[method, channel, FormatArg::Str(name), text],
        ),
    };
}
/// The peers `vim._core.server` lists.
pub(super) fn server_peers(
    args: &[ApiObject],
    arena: &mut Arena,
    err: &mut crate::decoration::ApiError,
) -> ApiObject {
    Call::new(args, Keep::First).chunk_in(
        b"return require('vim._core.server').serverlist(...)",
        Some(arena),
        err,
    )
}
/// `ELOG("vim._core.serverlist failed: %s", text)`.
pub(super) fn server_log_error(text: &CStr) {
    crate::logging::log_line(
        // LOGLVL_ERR
        4,
        c"reovim_server_log_error",
        9804,
        true,
        format_args!("vim._core.serverlist failed: {}", text.to_string_lossy()),
    );
}
