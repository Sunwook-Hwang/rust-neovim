//! Retired `event/libuv_proc.c` (`REOVIM_RUST_CORE`): exports `libuv_proc_spawn`,
//! `libuv_proc_close`, `reovim_libuv_proc_host`, and the 7 event-layer host tables previously
//! hosted in `event/libuv_proc.c` (`reovim_event_runtime_host`, `reovim_stream_host`,
//! `reovim_rstream_host`, `reovim_wstream_host`, `reovim_proc_host`, `reovim_socket_host`,
//! `reovim_server_host`).
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{reovim_event_libuv_proc_libuv_proc_close, reovim_event_libuv_proc_libuv_proc_spawn};
use crate::{
    event::{
        libuv_proc_host, proc_host, rstream_host, runtime, server, socket, socket_host,
        stream_host, wstream,
    },
    ffi::{
        libc_ext::snprintf,
        libuv::{
            uv_fs_read, uv_fs_req_cleanup, uv_fs_write, uv_getaddrinfo, uv_strerror,
            uv_tcp_getsockname, uv_write as libuv_uv_write,
        },
    },
    foundations::{garray_retired::reovim_array_host, memory_retired::reovim_allocation_host},
    garray::GArray,
    startup::{
        globals_retired as globals,
        main_retired::{os_exit, preserve_exit},
    },
};
use core::{
    ffi::{c_int, c_void},
    mem, ptr,
};

unsafe extern "C" {
    #[allow(clashing_extern_declarations)]
    fn log_uv_handles(uv: *mut c_void);
    pub(crate) fn pty_proc_spawn(ptyproc: *mut c_void) -> i32;
    pub(crate) fn pty_proc_close(ptyproc: *mut c_void);
    pub(crate) fn pty_proc_close_master(ptyproc: *mut c_void);
    pub(crate) fn pty_proc_flush_master(ptyproc: *mut c_void);
    pub(crate) fn pty_proc_teardown(loop_: *mut c_void);
    pub(crate) fn pty_proc_tty_name(ptyproc: *mut c_void) -> *const u8;
    pub(crate) fn pty_proc_resize(ptyproc: *mut c_void, width: u16, height: u16);
    pub(crate) fn pty_proc_resume(ptyproc: *mut c_void);
}

#[repr(C)]
struct UvBuf {
    base: *mut c_void,
    len: usize,
}

#[repr(C)]
struct RawFileResult {
    error: i32,
    result: isize,
}

const LOGLVL_WRN: i32 = 3;
const LOGLVL_ERR: i32 = 4;

// Verified C struct layouts and libuv/OS constants (macOS arm64 / LP64).
const UV_FS_RESULT_OFFSET: usize = 88;
const UV_GETADDRINFO_ADDRINFO_OFFSET: usize = 144;
const AI_SIZE: usize = 48;
const AI_FLAGS_OFFSET: usize = 0;
const AI_FAMILY_OFFSET: usize = 4;
const AI_SOCKTYPE_OFFSET: usize = 8;
#[cfg(target_os = "macos")]
const AI_NUMERICSERV: i32 = 4096;
#[cfg(target_os = "linux")]
const AI_NUMERICSERV: i32 = 1024;
const SOCK_STREAM: i32 = 1;
const AF_UNSPEC: i32 = 0;
const IOSIZE: usize = 1025;
const K_XDG_RUNTIME_DIR: i32 = 4;
const VV_SEND_SERVER: i32 = 28;

// File-scope statics previously defined in `event/libuv_proc.c`.
static mut REOVIM_PROC_IS_TEARING_DOWN: bool = false;
static mut REOVIM_EXIT_NEED_DELAY: i32 = 0;
static mut REOVIM_SERVER_WATCHERS: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut REOVIM_SERVER_COUNT: u32 = 0;

// Static callbacks previously defined in `event/libuv_proc.c`.

unsafe extern "C" fn reovim_libuv_is_cmd(_name: *const c_void) -> bool {
    false
}

unsafe extern "C" fn reovim_libuv_to_env(dict: *mut c_void) -> *mut c_void {
    unsafe { crate::value::typval_retired::entry_tv_dict_to_env(dict.cast()).cast() }
}

// `NVIM_LOG_DEBUG` is off in this build, so `DLOG`/`ILOG` callbacks are no-ops.
unsafe extern "C" fn reovim_event_loop_report_hang(uv: *mut c_void) {
    unsafe {
        crate::logging::log_cstr(
            LOGLVL_ERR,
            ptr::null(),
            c"reovim_event_loop_report_hang",
            336,
            true,
            c"uv_loop_close() hang?",
        );
        log_uv_handles(uv);
    }
}

pub(crate) unsafe extern "C" fn reovim_stream_log_unwritten(stream: *mut c_void, size: usize) {
    unsafe {
        crate::logging::log_fmt(
            LOGLVL_WRN,
            ptr::null(),
            c"reovim_stream_log_unwritten",
            354,
            true,
            format_args!("closed Stream ({stream:p}) with {size} unwritten bytes"),
        );
    }
}

pub(crate) unsafe extern "C" fn reovim_rstream_fill_buf(
    buf: *mut c_void,
    data: *mut u8,
    size: usize,
) {
    unsafe {
        buf.cast::<UvBuf>().write(UvBuf {
            base: data.cast(),
            len: size,
        });
    }
}

pub(crate) unsafe extern "C" fn reovim_rstream_file_read(
    loop_: *mut c_void,
    fd: i32,
    buf: *mut c_void,
    position: i64,
) -> isize {
    unsafe {
        let mut req = [0u64; 55];
        uv_fs_read(
            loop_,
            req.as_mut_ptr().cast(),
            fd,
            buf,
            1,
            position,
            ptr::null(),
        );
        uv_fs_req_cleanup(req.as_mut_ptr().cast());
        req.as_ptr()
            .cast::<u8>()
            .add(UV_FS_RESULT_OFFSET)
            .cast::<isize>()
            .read()
    }
}

pub(crate) unsafe extern "C" fn reovim_proc_os_exit(r: i32) {
    unsafe {
        os_exit(r);
    }
}

pub(crate) unsafe extern "C" fn reovim_wstream_uv_write(
    req: *mut c_void,
    stream: *mut c_void,
    data: *mut c_void,
    size: usize,
    cb: unsafe extern "C" fn(*mut c_void, i32),
) -> i32 {
    unsafe {
        let buf = UvBuf {
            base: data,
            len: size,
        };
        libuv_uv_write(req, stream, (&raw const buf).cast(), 1, cb as *const c_void)
    }
}

pub(crate) unsafe extern "C" fn reovim_wstream_file_write(
    loop_: *mut c_void,
    fd: i32,
    data: *mut c_void,
    size: usize,
    position: i64,
) -> wstream::FileResult {
    unsafe {
        let buf = UvBuf {
            base: data,
            len: size,
        };
        let mut req = [0u64; 55];
        let error = uv_fs_write(
            loop_,
            req.as_mut_ptr().cast(),
            fd,
            (&raw const buf).cast(),
            1,
            position,
            ptr::null(),
        );
        uv_fs_req_cleanup(req.as_mut_ptr().cast());
        let result = req
            .as_ptr()
            .cast::<u8>()
            .add(UV_FS_RESULT_OFFSET)
            .cast::<isize>()
            .read();
        mem::transmute::<RawFileResult, wstream::FileResult>(RawFileResult { error, result })
    }
}

pub(crate) unsafe extern "C" fn reovim_proc_tree_kill(pid: i32, sig: i32) {
    unsafe {
        let _ = crate::os_proc::os_proc_tree_kill(pid, sig);
    }
}

pub(crate) unsafe extern "C" fn reovim_proc_preserve_exit() {
    unsafe {
        preserve_exit(ptr::null());
    }
}

pub(crate) unsafe extern "C" fn reovim_socket_lookup(
    loop_: *mut c_void,
    host: *const u8,
    port: *const u8,
    numeric: bool,
    result: *mut *mut c_void,
) -> i32 {
    unsafe {
        let mut req = [0u64; 20];
        let mut hints = [0u8; AI_SIZE];
        hints
            .as_mut_ptr()
            .add(AI_FLAGS_OFFSET)
            .cast::<i32>()
            .write(if numeric { AI_NUMERICSERV } else { 0 });
        hints
            .as_mut_ptr()
            .add(AI_FAMILY_OFFSET)
            .cast::<i32>()
            .write(AF_UNSPEC);
        hints
            .as_mut_ptr()
            .add(AI_SOCKTYPE_OFFSET)
            .cast::<i32>()
            .write(SOCK_STREAM);
        let status = uv_getaddrinfo(
            loop_,
            req.as_mut_ptr().cast(),
            ptr::null(),
            host,
            port,
            hints.as_ptr().cast(),
        );
        if status == 0 {
            *result = req
                .as_ptr()
                .cast::<u8>()
                .add(UV_GETADDRINFO_ADDRINFO_OFFSET)
                .cast::<*mut c_void>()
                .read();
        }
        status
    }
}

pub(crate) unsafe extern "C" fn reovim_socket_get_port(tcp: *mut c_void) -> u16 {
    unsafe {
        let mut sas = [0u8; 128];
        let mut len: c_int = sas.len() as c_int;
        uv_tcp_getsockname(tcp, sas.as_mut_ptr().cast(), &mut len);
        // Both `sockaddr_in.sin_port` and `sockaddr_in6.sin6_port` sit at byte offset 2 (big-endian).
        u16::from_be_bytes([sas[2], sas[3]])
    }
}

pub(crate) unsafe extern "C" fn reovim_socket_log(event: i32, address: *const u8, result: i32) {
    unsafe {
        let addr = crate::logging::cstr_lossy(address);
        match event {
            0 => {
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_socket_log",
                    429,
                    true,
                    format_args!("Invalid port: {addr}"),
                );
            }
            1 => {
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_socket_log",
                    429,
                    true,
                    format_args!("Host lookup failed: {addr}"),
                );
            }
            2 => {}
            3 => {
                let err = crate::logging::cstr_lossy(uv_strerror(result));
                crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"reovim_socket_log",
                    429,
                    true,
                    format_args!("Failed to remove stale socket {addr}: {err}"),
                );
            }
            4 => {
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_socket_log",
                    429,
                    true,
                    format_args!("Socket already in use by another Nvim instance: {addr}"),
                );
            }
            _ => {}
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_socket_alive_scratch(
    loop_: *mut c_void,
    addr: *const u8,
) -> bool {
    unsafe {
        let mut stream = [0u64; 58];
        let mut req = [0u64; 12];
        socket::reovim_event_socket_alive(
            loop_,
            addr,
            stream.as_mut_ptr().cast(),
            req.as_mut_ptr().cast(),
            &raw const reovim_socket_host,
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_server_runtime_dir() -> *mut u8 {
    unsafe { crate::environment::stdpaths::entry_stdpaths_get_xdg_var(K_XDG_RUNTIME_DIR) }
}

pub(crate) unsafe extern "C" fn reovim_server_primary() -> *const u8 {
    unsafe {
        crate::value::expression::evaluator::vars::retired::entry_get_vim_var_str(VV_SEND_SERVER)
            .cast_const()
    }
}

pub(crate) unsafe extern "C" fn reovim_server_primary_set(value: *const u8) {
    unsafe {
        crate::value::expression::evaluator::vars::retired::entry_set_vim_var_string(
            VV_SEND_SERVER,
            value,
            -1,
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_server_log(kind: i32, text: *const u8, status: i32) {
    unsafe {
        match kind {
            0 => {
                crate::logging::log_cstr(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    c"Empty or NULL address",
                );
            }
            1 => {
                let text_s = crate::logging::cstr_lossy(text);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    format_args!("Already listening on {text_s}"),
                );
            }
            2 => {
                let err = crate::logging::cstr_lossy(uv_strerror(status));
                let text_s = crate::logging::cstr_lossy(text);
                crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    format_args!("Failed to start server: {err}: {text_s}"),
                );
            }
            3 => {
                let err = crate::logging::cstr_lossy(uv_strerror(status));
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    format_args!("Failed to accept connection: {err}"),
                );
            }
            4 => {
                let bytes = if text.is_null() {
                    b"(null)".as_slice()
                } else {
                    let b = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                    &b[..b.len().min(40)]
                };
                let trunc = String::from_utf8_lossy(bytes);
                crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    format_args!("truncated server address: {trunc}..."),
                );
            }
            5 => {
                crate::logging::log_cstr(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    c"test log message",
                );
            }
            6 => {
                let text_s = crate::logging::cstr_lossy(text);
                crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"reovim_server_log",
                    441,
                    true,
                    format_args!("Not listening on {text_s}"),
                );
            }
            _ => {}
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_server_init_error(
    supplied: bool,
    status: i32,
    address: *const u8,
) {
    unsafe {
        let fmt = if supplied {
            c"Failed to --listen: %s: \"%s\""
        } else {
            c"Failed $NVIM_LISTEN_ADDRESS: %s: \"%s\""
        };
        let reason: *const u8 = if status < 0 {
            uv_strerror(status)
        } else if status == 1 {
            c"empty address".as_ptr().cast()
        } else {
            c"?".as_ptr().cast()
        };
        let _ = snprintf(
            (&raw mut globals::IObuff).cast(),
            IOSIZE,
            fmt.as_ptr().cast(),
            reason,
            address,
        );
    }
}

// SAFETY: host descriptor tables are immutable and point to process-lifetime statics/functions.
unsafe impl Sync for libuv_proc_host::Host {}
unsafe impl Sync for runtime::Host {}
unsafe impl Sync for stream_host::Host {}
unsafe impl Sync for rstream_host::Host {}
unsafe impl Sync for wstream::Host {}
unsafe impl Sync for proc_host::Host {}
unsafe impl Sync for socket_host::Host {}
unsafe impl Sync for server::Host {}

#[unsafe(export_name = "reovim_libuv_proc_host")]
pub static reovim_libuv_proc_host: libuv_proc_host::Host = libuv_proc_host::Host {
    proc: &raw const reovim_proc_host,
    forward_stdin: (&raw const globals::ui_client_forward_stdin).cast(),
    object_size: 1720,
    proc_cwd: 48,
    proc_exepath: 64,
    proc_env: 72,
    to_env: reovim_libuv_to_env,
    is_cmd: reovim_libuv_is_cmd,
};

#[unsafe(export_name = "reovim_event_runtime_host")]
pub static reovim_event_runtime_host: runtime::Host = runtime::Host {
    allocation: &raw const reovim_allocation_host,
    loop_uv: 0,
    loop_events: 1072,
    loop_thread_events: 1080,
    loop_fast_events: 1088,
    children_size: 1096,
    children_capacity: 1104,
    children_items: 1112,
    children_watcher: 1120,
    children_kill_timer: 1272,
    poll_timer: 1424,
    exit_delay_timer: 1576,
    async_handle: 1728,
    mutex: 1856,
    recursive: 1920,
    closing: 1924,
    uv_data: 0,
    handle_data: 0,
    handle_loop: 8,
    time_uv: 0,
    time_data: 152,
    time_cb: 160,
    time_close_cb: 168,
    time_events: 176,
    time_blockable: 184,
    signal_uv: 0,
    signal_data: 152,
    signal_cb: 160,
    signal_close_cb: 168,
    signal_events: 176,
    signal_number: 104,
    report_hang: reovim_event_loop_report_hang,
    run_once: 1,
    run_nowait: 2,
    run_default: 0,
    busy: -16,
    exitfree: cfg!(feature = "exitfree"),
};

#[unsafe(export_name = "reovim_stream_host")]
pub static reovim_stream_host: stream_host::Host = stream_host::Host {
    runtime: &raw const reovim_event_runtime_host,
    uv: 8,
    fd: 296,
    before_close_cb: 320,
    internal_close_cb: 336,
    internal_data: 352,
    closed: 0,
    windows: cfg!(windows),
};

#[unsafe(export_name = "reovim_rstream_host")]
pub static reovim_rstream_host: rstream_host::Host = rstream_host::Host {
    stream: &raw const reovim_stream_host,
    did_eof: 400,
    read_pos: 416,
    num_bytes: 456,
};

#[unsafe(export_name = "reovim_wstream_host")]
pub static reovim_wstream_host: wstream::Host = wstream::Host {
    stream: &raw const reovim_stream_host,
};

#[unsafe(export_name = "reovim_proc_host")]
pub static reovim_proc_host: proc_host::Host = proc_host::Host {
    status: 28,
    stopped_time: 40,
    read: &raw const reovim_rstream_host,
    tearing_down: &raw mut REOVIM_PROC_IS_TEARING_DOWN,
    exit_delay: &raw mut REOVIM_EXIT_NEED_DELAY,
    got_int: (&raw mut globals::got_int).cast(),
    exiting: (&raw mut globals::exiting).cast(),
    main_loop: (&raw mut globals::main_loop).cast(),
    ui_channel: (&raw mut globals::ui_client_channel_id).cast(),
    ui_status: (&raw mut globals::ui_client_exit_status).cast(),
    windows: cfg!(windows),
};

#[unsafe(export_name = "reovim_socket_host")]
pub static reovim_socket_host: socket_host::Host = socket_host::Host {
    base: &raw const reovim_stream_host,
    main_loop: (&raw mut globals::main_loop).cast(),
};

#[unsafe(export_name = "reovim_server_host")]
pub static reovim_server_host: server::Host = server::Host {
    allocation: &raw const reovim_allocation_host,
    array: &raw const reovim_array_host,
    socket: &raw const reovim_socket_host,
    watchers: &raw mut REOVIM_SERVER_WATCHERS,
    count: &raw mut REOVIM_SERVER_COUNT,
    name: (&raw const globals::NameBuff).cast(),
    test_log: c"__NVIM_TEST_LOG".as_ptr().cast(),
    windows: cfg!(windows),
};

#[unsafe(export_name = "libuv_proc_spawn")]
pub unsafe extern "C" fn libuv_proc_spawn(uvproc: *mut c_void) -> i32 {
    unsafe { reovim_event_libuv_proc_libuv_proc_spawn(uvproc, &raw const reovim_libuv_proc_host) }
}

#[unsafe(export_name = "libuv_proc_close")]
pub unsafe extern "C" fn libuv_proc_close(uvproc: *mut c_void) {
    unsafe { reovim_event_libuv_proc_libuv_proc_close(uvproc, &raw const reovim_libuv_proc_host) }
}
