//! Retired `eval/deprecated.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its
//! four builtins, `reovim_deprecated_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use crate::allocation::HeapText;
use crate::event::channel::JobRequest;
use core::ffi::CStr;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::event::channel::retired::{
    channel_close, channel_create_event, channel_job_start,
};
pub(super) use crate::value::expression::evaluator::system::reovim_system_find_job as find_job;

/// `kChannelPartRpc` (channel.h).
pub(super) const CHANNEL_PART_RPC: i32 = 3;
/// Starts `argv` as an RPC job. The result is what `rpcstart()` returns: the channel, 0 or -1.
pub(super) fn start_rpc_job(argv: Vec<HeapText>) -> i64 {
    let started = channel_job_start(JobRequest {
        argv: argv.iter().map(|word| (**word).to_owned()).collect(),
        rpc: true,
        ..JobRequest::default()
    });
    match started {
        Ok(id) => {
            channel_create_event(id);
            id as i64
        }
        Err(status) => status,
    }
}

/// Closes the RPC side of channel `id`. `Err` has the error message.
pub(super) fn close_rpc(id: u64) -> Result<(), &'static CStr> {
    channel_close(id, CHANNEL_PART_RPC)
}
