//! Retired `eval/deprecated.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its
//! four builtins, `reovim_deprecated_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use crate::allocation::HeapText;
use crate::garray::GArray;
use crate::value::Callback;
use crate::value::expression::evaluator::CallbackReader;
use core::ffi::CStr;

pub(super) use crate::command::ex_cmds_retired::retired_check_secure as check_secure;
pub(super) use crate::event::channel::retired::{
    channel_close, channel_create_event, channel_job_start,
};
pub(super) use crate::value::expression::evaluator::system::reovim_system_find_job as find_job;

/// `kChannelStdinPipe` (channel_defs.h) and `kChannelPartRpc` (channel.h).
pub(super) const CHANNEL_STDIN_PIPE: i32 = 0;
pub(super) const CHANNEL_PART_RPC: i32 = 3;
/// `CALLBACK_NONE` (typval_defs.h): only `type = kCallbackNone` (0) is set.
pub(super) const fn callback_none() -> Callback {
    Callback::None
}
/// `CALLBACK_READER_INIT` (channel_defs.h); `GA_EMPTY_INIT_VALUE` is `{0, 0, 0, 1, NULL}`.
pub(super) fn callback_reader_init() -> CallbackReader {
    CallbackReader {
        callback: callback_none(),
        dict: crate::value::DictHandle::new(core::ptr::null_mut()),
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

/// Starts `argv` as an RPC job. The result is what `rpcstart()` returns: the channel, 0 or -1.
pub(super) fn start_rpc_job(argv: Vec<HeapText>) -> i64 {
    let mut status = 0;
    // SAFETY: the job owns the array, which ends with null, and the texts in it.
    unsafe {
        let words = crate::allocation::xmalloc((argv.len() + 1) * size_of::<*mut u8>());
        let words = words.cast::<*mut u8>();
        words.add(argv.len()).write(core::ptr::null_mut());
        for (index, word) in argv.into_iter().enumerate() {
            words.add(index).write(word.into_raw());
        }
        let channel = channel_job_start(
            words,
            core::ptr::null(),
            callback_reader_init(),
            callback_reader_init(),
            callback_none(),
            false,
            true,
            false,
            false,
            CHANNEL_STDIN_PIPE,
            core::ptr::null(),
            0,
            0,
            crate::value::DictHandle::new(core::ptr::null_mut()),
            &mut status,
        );
        if !channel.is_null() {
            channel_create_event(channel, core::ptr::null());
        }
    }
    status
}

/// Closes the RPC side of channel `id`. `Err` has the error message.
pub(super) fn close_rpc(id: u64) -> Result<(), &'static CStr> {
    let mut error = core::ptr::null();
    // SAFETY: every message of `channel_close` is a constant.
    unsafe {
        if channel_close(id, CHANNEL_PART_RPC, &mut error) {
            Ok(())
        } else if error.is_null() {
            Err(c"")
        } else {
            Err(CStr::from_ptr(error.cast()))
        }
    }
}
