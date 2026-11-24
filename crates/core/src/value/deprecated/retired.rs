//! Retired `eval/deprecated.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its
//! four builtins, `reovim_deprecated_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use crate::garray::GArray;
use crate::value::expression::evaluator::CallbackReader;
use crate::value::{Callback, Value, ValueHost};
use core::ffi::{c_char, c_void};

// C globals, and C functions the ported callbacks call. Other
// modules declare some of the same symbols with other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: u8;
    static e_invarg: c_char;
    static e_invarg2: c_char;
    static e_api_spawn_failed: c_char;
    static mut firstbuf: *mut c_void;

    pub(super) fn check_secure() -> bool;
    fn channel_job_start(
        argv: *mut *mut u8,
        exepath: *const u8,
        on_stdout: CallbackReader,
        on_stderr: CallbackReader,
        on_exit: Callback,
        pty: bool,
        rpc: bool,
        overlapped: bool,
        detach: bool,
        stdin_mode: i32,
        cwd: *const u8,
        pty_width: u16,
        pty_height: u16,
        env: *mut c_void,
        status_out: *mut i64,
    ) -> *mut c_void;
    fn channel_create_event(channel: *mut c_void, source: *const u8);
    fn find_job(id: u64, show_error: bool) -> *mut c_void;
    fn channel_close(id: u64, part: i32, error: *mut *const u8) -> bool;
    fn f_jobstop(args: *mut Value, ret: *mut Value, data: *mut c_void);
    fn f_jobstart(args: *mut Value, ret: *mut Value, data: *mut c_void);
}

/// `kChannelStdinPipe` (channel_defs.h) and `kChannelPartRpc` (channel.h).
const CHANNEL_STDIN_PIPE: i32 = 0;
const CHANNEL_PART_RPC: i32 = 3;
// `buf_T` field offsets of the original initializer.
pub(super) const B_NEXT: usize = 120;
pub(super) const B_FNUM: usize = 0;

pub(super) const fn values() -> *const ValueHost {
    (&raw const reovim_value_host).cast::<ValueHost>()
}
pub(super) const fn invalid_argument() -> *const u8 {
    (&raw const e_invarg).cast()
}
pub(super) const fn spawn_failed() -> *const u8 {
    (&raw const e_api_spawn_failed).cast()
}
pub(super) const fn first_buffer() -> *mut *mut c_void {
    &raw mut firstbuf
}

/// `CALLBACK_NONE` (typval_defs.h): only `type = kCallbackNone` (0) is set.
const fn callback_none() -> Callback {
    // SAFETY: an all-zero `Callback` is `kCallbackNone` with a null payload.
    unsafe { core::mem::zeroed() }
}
/// `CALLBACK_READER_INIT` (channel_defs.h); `GA_EMPTY_INIT_VALUE` is `{0, 0, 0, 1, NULL}`.
fn callback_reader_init() -> CallbackReader {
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

// Static C callbacks of the retired file, ported. `_()` does not translate in this build
// (`ENABLE_LIBINTL=OFF`).
pub(super) unsafe fn native_item_error(index: i32) {
    let text = format!("E5010: List item {index} of the second argument is not a string");
    unsafe {
        crate::message::semsg_bytes(text.as_bytes());
    }
}
pub(super) unsafe fn native_expected_dict() {
    unsafe {
        crate::message::semsg_fmt(
            (&raw const e_invarg2).cast(),
            &[crate::message::FormatArg::Str(
                c"expected dictionary".as_ptr().cast(),
            )],
        );
    }
}
pub(super) unsafe fn native_job_start(argv: *mut *mut u8, status: *mut i64) -> *mut c_void {
    unsafe {
        channel_job_start(
            argv,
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
            core::ptr::null_mut(),
            status,
        )
    }
}
pub(super) unsafe fn native_create_event(channel: *mut c_void, source: *const u8) {
    unsafe { channel_create_event(channel, source) }
}
pub(super) unsafe fn native_find_job(id: u64, report: bool) -> *mut c_void {
    unsafe { find_job(id, report) }
}
pub(super) unsafe fn native_close_rpc(id: u64, error: *mut *const u8) -> bool {
    unsafe { channel_close(id, CHANNEL_PART_RPC, error) }
}
pub(super) unsafe fn native_jobstop(args: *mut Value, ret: *mut Value, data: *mut c_void) {
    unsafe { f_jobstop(args, ret, data) }
}
pub(super) unsafe fn native_jobstart(args: *mut Value, ret: *mut Value, data: *mut c_void) {
    unsafe { f_jobstart(args, ret, data) }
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
