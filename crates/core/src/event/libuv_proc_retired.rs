//! Retired `event/libuv_proc.c` (`REOVIM_RUST_CORE`): typed socket/server diagnostic loggers,
//! process teardown flags, and event/server host shims.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    dead_code
)]

use crate::runtime_rs::uv::error::UvError;
use crate::startup::globals_retired as globals;
use core::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicI32},
};

pub(crate) use crate::logging::file::log_uv_handles;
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
const VV_SEND_SERVER: i32 = 28;

// File-scope statics previously defined in `event/libuv_proc.c`.
pub(crate) static REOVIM_PROC_IS_TEARING_DOWN: AtomicBool = AtomicBool::new(false);
pub(crate) static REOVIM_EXIT_NEED_DELAY: AtomicI32 = AtomicI32::new(0);

/// Typed socket diagnostic events replacing C integer `event` codes (`0..=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SocketLogEvent<'a> {
    InvalidPort(&'a [u8]),
    HostLookupFailed(&'a [u8]),
    RemoveStaleFailed { addr: &'a [u8], status: i32 },
    AlreadyInUse(&'a [u8]),
}

/// Typed RPC server diagnostic events replacing C integer `kind` codes (`0..=6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServerLogEvent<'a> {
    EmptyAddress,
    AlreadyListening(&'a [u8]),
    StartFailed { addr: &'a [u8], status: i32 },
    AcceptFailed(i32),
    TruncatedAddress(&'a [u8]),
    TestLog,
    NotListening(&'a [u8]),
}

fn format_socket_log_event(
    event: SocketLogEvent<'_>,
    err_str: impl FnOnce(i32) -> String,
) -> (i32, String) {
    match event {
        SocketLogEvent::InvalidPort(port) => (
            LOGLVL_ERR,
            format!("Invalid port: {}", String::from_utf8_lossy(port)),
        ),
        SocketLogEvent::HostLookupFailed(endpoint) => (
            LOGLVL_ERR,
            format!("Host lookup failed: {}", String::from_utf8_lossy(endpoint)),
        ),
        SocketLogEvent::RemoveStaleFailed { addr, status } => (
            LOGLVL_WRN,
            format!(
                "Failed to remove stale socket {}: {}",
                String::from_utf8_lossy(addr),
                err_str(status),
            ),
        ),
        SocketLogEvent::AlreadyInUse(addr) => (
            LOGLVL_ERR,
            format!(
                "Socket already in use by another Nvim instance: {}",
                String::from_utf8_lossy(addr),
            ),
        ),
    }
}

fn format_server_log_event(
    event: ServerLogEvent<'_>,
    err_str: impl FnOnce(i32) -> String,
) -> (i32, String) {
    match event {
        ServerLogEvent::EmptyAddress => (LOGLVL_WRN, "Empty or NULL address".to_owned()),
        ServerLogEvent::AlreadyListening(addr) => (
            LOGLVL_ERR,
            format!("Already listening on {}", String::from_utf8_lossy(addr)),
        ),
        ServerLogEvent::StartFailed { addr, status } => (
            LOGLVL_WRN,
            format!(
                "Failed to start server: {}: {}",
                err_str(status),
                String::from_utf8_lossy(addr),
            ),
        ),
        ServerLogEvent::AcceptFailed(status) => (
            LOGLVL_ERR,
            format!("Failed to accept connection: {}", err_str(status)),
        ),
        ServerLogEvent::TruncatedAddress(addr) => {
            let trunc = String::from_utf8_lossy(truncate_server_address(addr));
            (LOGLVL_ERR, format!("truncated server address: {trunc}..."))
        }
        ServerLogEvent::TestLog => (LOGLVL_ERR, "test log message".to_owned()),
        ServerLogEvent::NotListening(addr) => (
            LOGLVL_WRN,
            format!("Not listening on {}", String::from_utf8_lossy(addr)),
        ),
    }
}

fn uv_error_lossy(status: i32) -> String {
    UvError(status).message().into_owned()
}

pub(crate) fn log_socket_event(event: SocketLogEvent<'_>) {
    let (level, msg) = format_socket_log_event(event, uv_error_lossy);
    crate::logging::log_line(
        level,
        c"reovim_socket_log",
        429,
        true,
        format_args!("{msg}"),
    );
}

pub(crate) fn log_server_event(event: ServerLogEvent<'_>) {
    let (level, msg) = format_server_log_event(event, uv_error_lossy);
    crate::logging::log_line(
        level,
        c"reovim_server_log",
        441,
        true,
        format_args!("{msg}"),
    );
}

pub extern "C" fn reovim_libuv_is_cmd(_name: *const c_void) -> bool {
    false
}

pub unsafe extern "C" fn reovim_libuv_to_env(dict: *mut c_void) -> *mut c_void {
    // SAFETY: Caller passes a valid `dict_T*` (or NULL) on the main thread.
    let dict = unsafe { dict.cast::<crate::value::Dict>().as_ref() };
    let items = dict.into_iter().flat_map(crate::value::Dict::items);
    let entries: Vec<*mut u8> = items
        .map(|(item, _)| {
            let mut number = [0; 65];
            let value = item.value.text(&mut number).unwrap_or_default();
            [item.name().to_bytes(), b"=", value.to_bytes()].concat()
        })
        .map(|entry| crate::value::duplicate_bytes(&entry))
        .chain([core::ptr::null_mut()])
        .collect();
    let size = size_of_val(entries.as_slice());
    // SAFETY: libuv's callers free the array and its texts one by one, so it is a C allocation.
    unsafe { crate::allocation::reovim_xmemdupz(entries.as_ptr().cast(), size).cast() }
}

// `NVIM_LOG_DEBUG` is off in this build, so `DLOG`/`ILOG` callbacks are no-ops.
pub(crate) fn reovim_event_loop_report_hang(lp: crate::event::loop_state::LiveEventLoop<'_>) {
    crate::logging::log_line(
        LOGLVL_ERR,
        c"reovim_event_loop_report_hang",
        336,
        true,
        format_args!("uv_loop_close() hang?"),
    );
    log_uv_handles(lp);
}

pub(crate) fn reovim_stream_log_unwritten(stream: *mut c_void, size: usize) {
    crate::logging::log_line(
        LOGLVL_WRN,
        c"reovim_stream_log_unwritten",
        354,
        true,
        format_args!("closed Stream ({stream:p}) with {size} unwritten bytes"),
    );
}

pub(crate) fn with_server_primary<R>(f: impl FnOnce(&core::ffi::CStr) -> R) -> R {
    // SAFETY: `VV_SEND_SERVER` is a valid vimvar index; the returned NUL-terminated string
    // remains valid for the duration of `f` (which only inspects bytes on the main thread).
    let s = unsafe {
        let ptr = crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(VV_SEND_SERVER);
        if ptr.is_null() {
            c""
        } else {
            core::ffi::CStr::from_ptr(ptr.cast())
        }
    };
    f(s)
}

pub(crate) fn reovim_server_primary_set(value: Option<&core::ffi::CStr>) {
    let ptr = value.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `VV_SEND_SERVER` is a valid vimvar index; `ptr` is null or NUL-terminated.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(VV_SEND_SERVER, ptr, -1) }
}

/// Pure Safe Rust truncation of a server address for diagnostic logging (max 40 bytes).
pub fn truncate_server_address(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.len().min(40)]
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

pub(crate) fn reovim_server_init_error(
    supplied: bool,
    status: i32,
    address: Option<&core::ffi::CStr>,
) {
    let reason = if status < 0 {
        UvError(status).text()
    } else {
        server_init_non_uv_reason(status)
    };
    let addr = address.map_or(b"".as_slice(), core::ffi::CStr::to_bytes);
    // SAFETY: `IObuff` is the main-thread `IOSIZE`-byte diagnostic buffer.
    let io_buf =
        unsafe { core::slice::from_raw_parts_mut(globals::IObuff.get().cast::<u8>(), IOSIZE) };
    format_server_init_error(supplied, reason.to_bytes(), addr, io_buf);
}

#[cfg(test)]
mod libuv_proc_retired_safe_tests {
    use super::{
        LOGLVL_ERR, LOGLVL_WRN, ServerLogEvent, SocketLogEvent, format_server_init_error,
        format_server_log_event, format_socket_log_event, server_init_non_uv_reason,
        truncate_server_address,
    };

    #[test]
    fn server_diagnostic_helpers_format_and_truncate_safely() {
        assert_eq!(truncate_server_address(b"short"), b"short");
        let long = [b'x'; 64];
        assert_eq!(truncate_server_address(&long).len(), 40);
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

    #[test]
    fn typed_socket_and_server_log_events_format_levels_and_messages() {
        let fake_err = |code: i32| format!("ERR({code})");
        assert_eq!(
            format_socket_log_event(SocketLogEvent::InvalidPort(b"99999"), fake_err),
            (LOGLVL_ERR, "Invalid port: 99999".to_owned())
        );
        assert_eq!(
            format_socket_log_event(SocketLogEvent::HostLookupFailed(b"bad:80"), fake_err),
            (LOGLVL_ERR, "Host lookup failed: bad:80".to_owned())
        );
        assert_eq!(
            format_socket_log_event(
                SocketLogEvent::RemoveStaleFailed {
                    addr: b"/tmp/s",
                    status: -13,
                },
                fake_err,
            ),
            (
                LOGLVL_WRN,
                "Failed to remove stale socket /tmp/s: ERR(-13)".to_owned(),
            )
        );
        assert_eq!(
            format_socket_log_event(SocketLogEvent::AlreadyInUse(b"/tmp/s"), fake_err),
            (
                LOGLVL_ERR,
                "Socket already in use by another Nvim instance: /tmp/s".to_owned(),
            )
        );

        assert_eq!(
            format_server_log_event(ServerLogEvent::EmptyAddress, fake_err),
            (LOGLVL_WRN, "Empty or NULL address".to_owned())
        );
        assert_eq!(
            format_server_log_event(ServerLogEvent::AlreadyListening(b"/tmp/a"), fake_err),
            (LOGLVL_ERR, "Already listening on /tmp/a".to_owned())
        );
        assert_eq!(
            format_server_log_event(
                ServerLogEvent::StartFailed {
                    addr: b"/tmp/a",
                    status: -1,
                },
                fake_err,
            ),
            (
                LOGLVL_WRN,
                "Failed to start server: ERR(-1): /tmp/a".to_owned(),
            )
        );
        assert_eq!(
            format_server_log_event(ServerLogEvent::AcceptFailed(-2), fake_err),
            (
                LOGLVL_ERR,
                "Failed to accept connection: ERR(-2)".to_owned(),
            )
        );
        let long_addr = [b'a'; 50];
        let (lvl, trunc) =
            format_server_log_event(ServerLogEvent::TruncatedAddress(&long_addr), fake_err);
        assert_eq!(lvl, LOGLVL_ERR);
        assert_eq!(
            trunc,
            format!("truncated server address: {}...", "a".repeat(40))
        );
        assert_eq!(
            format_server_log_event(ServerLogEvent::TestLog, fake_err),
            (LOGLVL_ERR, "test log message".to_owned())
        );
        assert_eq!(
            format_server_log_event(ServerLogEvent::NotListening(b"/tmp/b"), fake_err),
            (LOGLVL_WRN, "Not listening on /tmp/b".to_owned())
        );
    }
}
