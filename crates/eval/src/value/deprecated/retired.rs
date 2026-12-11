//! Retired `eval/deprecated.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its
//! four builtins, `reovim_deprecated_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use crate::garray::GArray;
use crate::value::expression::evaluator::CallbackReader;
use crate::value::{Callback, Value};
use core::ffi::c_void;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::event::channel::retired::{
    channel_close, channel_create_event, channel_job_start,
};
use crate::startup::globals_retired::{e_api_spawn_failed, firstbuf};
pub(super) use crate::value::expression::evaluator::channel_builtins::channel_builtins_funcs_retired::f_jobstop;
pub(super) use crate::value::expression::evaluator::job_start::job_start_funcs_retired::f_jobstart;
pub(super) use crate::value::expression::evaluator::retired::find_job;

/// `kChannelStdinPipe` (channel_defs.h) and `kChannelPartRpc` (channel.h).
pub(super) const CHANNEL_STDIN_PIPE: i32 = 0;
pub(super) const CHANNEL_PART_RPC: i32 = 3;
// `buf_T` field offsets of the original initializer.
pub(super) const B_NEXT: usize = 120;
pub(super) const B_FNUM: usize = 0;

pub(super) const fn invalid_argument() -> *const u8 {
    reovim_base::errors::E_INVARG.as_ptr().cast()
}
pub(super) const fn invalid_argument2() -> *const u8 {
    reovim_base::errors::E_INVARG2.as_ptr().cast()
}
pub(super) const fn spawn_failed() -> *const u8 {
    (&raw const e_api_spawn_failed).cast()
}
pub(super) const fn first_buffer() -> *mut *mut c_void {
    firstbuf.get().cast()
}

/// `CALLBACK_NONE` (typval_defs.h): only `type = kCallbackNone` (0) is set.
pub(super) const fn callback_none() -> Callback {
    Callback {
        data: crate::value::CallbackPayload {
            pointer: core::ptr::null_mut(),
        },
        kind: 0,
    }
}
/// `CALLBACK_READER_INIT` (channel_defs.h); `GA_EMPTY_INIT_VALUE` is `{0, 0, 0, 1, NULL}`.
pub(super) fn callback_reader_init() -> CallbackReader {
    CallbackReader {
        callback: callback_none(),
        dict: core::ptr::null_mut(),
        buffer: GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 1,
            data: core::ptr::null_mut(),
        },
        eof: false,
        buffered: false,
        forward_error: false,
        kind: core::ptr::null(),
    }
}

// C entry points of the retired file.
macro_rules! entry {
    ($c:literal, $name:ident, $kernel:ident) => {
        /// # Safety
        /// Retains the C builtin of the retired `eval/deprecated.c`; same contract.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name(args: *mut Value, ret: *mut Value, data: *mut c_void) {
            unsafe { super::$kernel(args, ret, data) }
        }
    };
}
entry!("f_rpcstart", entry_f_rpcstart, rpcstart);
entry!("f_rpcstop", entry_f_rpcstop, rpcstop);
entry!("f_last_buffer_nr", entry_f_last_buffer_nr, last_buffer_nr);
entry!("f_termopen", entry_f_termopen, termopen);
