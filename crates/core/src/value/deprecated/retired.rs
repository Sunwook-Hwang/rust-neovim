//! Retired `eval/deprecated.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its
//! four builtins, `reovim_deprecated_host` and the static C callbacks the table named live
//! here. Every scalar host field is the value of the original C initializer on the build
//! target (checked by `tests/evalrpc_retired_deprecated_buffer_verify.py`).
#![allow(non_upper_case_globals)]
use super::DeprecatedHost;
use crate::garray::GArray;
use crate::value::expression::evaluator::CallbackReader;
use crate::value::{Callback, Value, ValueHost};
use core::ffi::{c_char, c_void};

// C globals, and C functions the host fields name or the ported callbacks call. Other
// modules declare some of the same symbols with other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: u8;
    static e_invarg: c_char;
    static e_invarg2: c_char;
    static e_api_spawn_failed: c_char;
    static mut firstbuf: *mut c_void;

    fn check_secure() -> bool;
    fn semsg(format: *const u8, ...) -> bool;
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
const B_NEXT: usize = 120;
const B_FNUM: usize = 0;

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
unsafe extern "C" fn native_item_error(index: i32) {
    unsafe {
        semsg(
            c"E5010: List item %d of the second argument is not a string"
                .as_ptr()
                .cast(),
            index,
        );
    }
}
unsafe extern "C" fn native_expected_dict() {
    unsafe {
        semsg(
            (&raw const e_invarg2).cast(),
            c"expected dictionary".as_ptr(),
        );
    }
}
unsafe extern "C" fn native_job_start(argv: *mut *mut u8, status: *mut i64) -> *mut c_void {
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
unsafe extern "C" fn native_create_event(channel: *mut c_void, source: *const u8) {
    unsafe { channel_create_event(channel, source) }
}
unsafe extern "C" fn native_find_job(id: u64, report: bool) -> *mut c_void {
    unsafe { find_job(id, report) }
}
unsafe extern "C" fn native_close_rpc(id: u64, error: *mut *const u8) -> bool {
    unsafe { channel_close(id, CHANNEL_PART_RPC, error) }
}
unsafe extern "C" fn native_jobstop(args: *mut Value, ret: *mut Value, data: *mut c_void) {
    unsafe { f_jobstop(args, ret, data) }
}
unsafe extern "C" fn native_jobstart(args: *mut Value, ret: *mut Value, data: *mut c_void) {
    unsafe { f_jobstart(args, ret, data) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for the retirement test.
#[unsafe(no_mangle)]
pub static reovim_deprecated_native_callbacks: [NativeCallback; 8] = [
    NativeCallback(native_item_error as *const ()),
    NativeCallback(native_expected_dict as *const ()),
    NativeCallback(native_job_start as *const ()),
    NativeCallback(native_create_event as *const ()),
    NativeCallback(native_find_job as *const ()),
    NativeCallback(native_close_rpc as *const ()),
    NativeCallback(native_jobstop as *const ()),
    NativeCallback(native_jobstart as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for DeprecatedHost {}
#[unsafe(no_mangle)]
pub static reovim_deprecated_host: DeprecatedHost = DeprecatedHost {
    values: (&raw const reovim_value_host).cast::<ValueHost>(),
    secure: check_secure,
    invalid_argument: (&raw const e_invarg).cast(),
    spawn_failed: (&raw const e_api_spawn_failed).cast(),
    item_error: native_item_error,
    expected_dict: native_expected_dict,
    job_start: native_job_start,
    create_event: native_create_event,
    find_job: native_find_job,
    close_rpc: native_close_rpc,
    jobstop: native_jobstop,
    jobstart: native_jobstart,
    first_buffer: &raw mut firstbuf,
    buffer_next: B_NEXT,
    buffer_number: B_FNUM,
};

// C entry points of the retired file.
const HOST: *const DeprecatedHost = &raw const reovim_deprecated_host;
macro_rules! entry {
    ($c:literal, $name:ident, $kernel:ident) => {
        /// # Safety
        /// Retains the C builtin of the retired `eval/deprecated.c`; same contract.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name(args: *mut Value, ret: *mut Value, data: *mut c_void) {
            unsafe { super::$kernel(HOST, args, ret, data) }
        }
    };
}
entry!("f_rpcstart", entry_f_rpcstart, reovim_deprecated_rpcstart);
entry!("f_rpcstop", entry_f_rpcstop, reovim_deprecated_rpcstop);
entry!(
    "f_last_buffer_nr",
    entry_f_last_buffer_nr,
    reovim_deprecated_last_buffer_nr
);
entry!("f_termopen", entry_f_termopen, reovim_deprecated_termopen);
