//! Retired `event/libuv_proc.c` (`REOVIM_RUST_CORE`): exports `libuv_proc_spawn`,
//! `libuv_proc_close`, `reovim_libuv_proc_host`, and 6 of the 7 event-layer host tables
//! previously hosted in `event/libuv_proc.c` (`reovim_event_runtime_host`, `reovim_stream_host`,
//! `reovim_rstream_host`, `reovim_wstream_host`, `reovim_proc_host`, `reovim_socket_host`).
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    dead_code
)]

pub use super::{
    reovim_event_libuv_proc_libuv_proc_close as libuv_proc_close,
    reovim_event_libuv_proc_libuv_proc_spawn as libuv_proc_spawn,
};
use crate::runtime_rs::uv::error::UvError;
use crate::{
    event::socket,
    startup::{
        globals_retired as globals,
        main_retired::{os_exit, preserve_exit},
    },
};
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicI32},
};

pub use crate::logging::retired::log_uv_handles;
pub use crate::upcalls_features::{
    reovim_upcall_feat_pty_proc_close as pty_proc_close,
    reovim_upcall_feat_pty_proc_close_master as pty_proc_close_master,
    reovim_upcall_feat_pty_proc_flush_master as pty_proc_flush_master,
    reovim_upcall_feat_pty_proc_resize as pty_proc_resize,
    reovim_upcall_feat_pty_proc_resume as pty_proc_resume,
    reovim_upcall_feat_pty_proc_spawn as pty_proc_spawn,
    reovim_upcall_feat_pty_proc_teardown as pty_proc_teardown,
    reovim_upcall_feat_pty_proc_tty_name as pty_proc_tty_name,
};

const LOGLVL_WRN: i32 = 3;
const LOGLVL_ERR: i32 = 4;

const IOSIZE: usize = 1025;
const K_XDG_RUNTIME_DIR: i32 = 4;
const VV_SEND_SERVER: i32 = 28;

// File-scope statics previously defined in `event/libuv_proc.c`.
pub(crate) static REOVIM_PROC_IS_TEARING_DOWN: AtomicBool = AtomicBool::new(false);
pub(crate) static REOVIM_EXIT_NEED_DELAY: AtomicI32 = AtomicI32::new(0);

// Static callbacks previously defined in `event/libuv_proc.c`.

pub unsafe extern "C" fn reovim_libuv_is_cmd(_name: *const c_void) -> bool {
    false
}

pub unsafe extern "C" fn reovim_libuv_to_env(dict: *mut c_void) -> *mut c_void {
    unsafe { crate::value::typval_retired::entry_tv_dict_to_env(dict.cast()).cast() }
}

// `NVIM_LOG_DEBUG` is off in this build, so `DLOG`/`ILOG` callbacks are no-ops.
pub(crate) unsafe extern "C" fn reovim_event_loop_report_hang(uv: *mut c_void) {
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

pub(crate) unsafe extern "C" fn reovim_proc_os_exit(r: i32) {
    unsafe {
        os_exit(r);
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
                let err = crate::logging::cstr_lossy(UvError(result).message_ptr());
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
        )
    }
}

pub(crate) unsafe extern "C" fn reovim_server_runtime_dir() -> *mut u8 {
    unsafe { crate::environment::stdpaths::entry_stdpaths_get_xdg_var(K_XDG_RUNTIME_DIR) }
}

pub unsafe extern "C" fn reovim_server_primary() -> *const u8 {
    // SAFETY: `VV_SEND_SERVER` is a valid vimvar index; returns borrowed NUL-terminated string.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_SEND_SERVER).cast_const() }
}

pub(crate) unsafe extern "C" fn reovim_server_primary_set(value: *const u8) {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_SEND_SERVER, value, -1) }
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
                let err = crate::logging::cstr_lossy(UvError(status).message_ptr());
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
                let err = crate::logging::cstr_lossy(UvError(status).message_ptr());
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
                    truncate_server_address(core::ffi::CStr::from_ptr(text.cast()).to_bytes())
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

/// Pure Safe Rust truncation of a server address for diagnostic logging (max 40 bytes).
pub fn truncate_server_address(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.len().min(40)]
}

/// Pure Safe Rust format template selector for server initialization errors.
pub fn server_init_error_fmt(supplied: bool) -> &'static core::ffi::CStr {
    if supplied {
        c"Failed to --listen: %s: \"%s\""
    } else {
        c"Failed $NVIM_LISTEN_ADDRESS: %s: \"%s\""
    }
}

/// Pure Safe Rust fallback reason for non-libuv server initialization errors.
pub fn server_init_non_uv_reason(status: i32) -> &'static core::ffi::CStr {
    if status == 1 { c"empty address" } else { c"?" }
}

/// Pure Safe Rust formatter for server initialization errors into a NUL-terminated byte buffer.
pub fn format_server_init_error(
    supplied: bool,
    reason: &[u8],
    address: &[u8],
    dst: &mut [u8],
) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let prefix: &[u8] = if supplied {
        b"Failed to --listen: "
    } else {
        b"Failed $NVIM_LISTEN_ADDRESS: "
    };
    let max_len = dst.len() - 1;
    let mut pos = 0usize;
    for part in [prefix, reason, b": \"", address, b"\""] {
        let take = part.len().min(max_len.saturating_sub(pos));
        dst[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    dst[pos] = 0;
    pos
}

pub(crate) unsafe extern "C" fn reovim_server_init_error(
    supplied: bool,
    status: i32,
    address: *const u8,
) {
    // SAFETY: `IObuff` is a valid global buffer of size `IOSIZE`; `address` is a NUL-terminated string.
    unsafe {
        let reason_ptr: *const u8 = if status < 0 {
            UvError(status).message_ptr()
        } else {
            server_init_non_uv_reason(status).as_ptr().cast()
        };
        let reason = core::ffi::CStr::from_ptr(reason_ptr.cast()).to_bytes();
        let addr = if address.is_null() {
            b""
        } else {
            core::ffi::CStr::from_ptr(address.cast()).to_bytes()
        };
        let io_buf = core::slice::from_raw_parts_mut(globals::IObuff.get().cast::<u8>(), IOSIZE);
        format_server_init_error(supplied, reason, addr, io_buf);
    }
}

#[cfg(test)]
mod libuv_proc_retired_safe_tests {
    use super::{
        format_server_init_error, server_init_error_fmt, server_init_non_uv_reason,
        truncate_server_address,
    };

    #[test]
    fn server_diagnostic_helpers_format_and_truncate_safely() {
        assert_eq!(truncate_server_address(b"short"), b"short");
        let long = [b'x'; 64];
        assert_eq!(truncate_server_address(&long).len(), 40);
        assert_eq!(
            server_init_error_fmt(true),
            c"Failed to --listen: %s: \"%s\""
        );
        assert_eq!(
            server_init_error_fmt(false),
            c"Failed $NVIM_LISTEN_ADDRESS: %s: \"%s\""
        );
        assert_eq!(server_init_non_uv_reason(1), c"empty address");
        assert_eq!(server_init_non_uv_reason(0), c"?");
        assert_eq!(server_init_non_uv_reason(2), c"?");

        let mut buf = [0u8; 64];
        let n = format_server_init_error(true, b"empty address", b"/tmp/s", &mut buf);
        assert_eq!(
            &buf[..=n],
            b"Failed to --listen: empty address: \"/tmp/s\"\0"
        );
        let mut small = [0u8; 16];
        let m = format_server_init_error(false, b"bad", b"addr", &mut small);
        assert_eq!(m, 15);
        assert_eq!(&small, b"Failed $NVIM_LI\0");
    }
}
