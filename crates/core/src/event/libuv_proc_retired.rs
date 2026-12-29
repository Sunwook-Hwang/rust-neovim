//! Retired `event/libuv_proc.c` (`REOVIM_RUST_CORE`): typed socket/server diagnostic loggers,
//! process teardown flags, and event/server host shims.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc,
    dead_code
)]

use crate::runtime_rs::uv::error::UvError;
use core::ffi::c_void;
use std::ffi::CString;

pub(crate) use crate::logging::file::log_uv_handles;
const LOGLVL_WRN: i32 = 3;
const LOGLVL_ERR: i32 = 4;

const IOSIZE: usize = 1025;
const VV_SEND_SERVER: i32 = 28;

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

/// The entries of a dictionary as `NAME=value`, the environment of a new process. A value that has no
/// text is empty there, after an error message unless `quiet`.
pub fn environment_texts(dict: &crate::value::Dict, quiet: bool) -> Vec<CString> {
    // A value without a text shows a message, which can run script code.
    dict.read()
        .items()
        .map(|(item, _)| {
            let mut number = [0; 65];
            let value = (!quiet || item.value.has_text())
                .then(|| item.value.text(&mut number))
                .flatten()
                .unwrap_or_default();
            [item.name().to_bytes(), b"=", value.to_bytes()].concat()
        })
        .map(|entry| CString::new(entry).unwrap_or_default())
        .collect()
}

// `NVIM_LOG_DEBUG` is off in this build, so `DLOG`/`ILOG` callbacks are no-ops.
pub(crate) fn reovim_event_loop_report_hang() {
    crate::logging::log_line(
        LOGLVL_ERR,
        c"reovim_event_loop_report_hang",
        336,
        true,
        format_args!("uv_loop_close() hang?"),
    );
    log_uv_handles();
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
    f(&crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_text(
        VV_SEND_SERVER,
    ))
}

pub(crate) fn reovim_server_primary_set(value: Option<&core::ffi::CStr>) {
    let value = value.map(core::ffi::CStr::to_bytes);
    crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_text(VV_SEND_SERVER, value);
}

/// Pure Safe Rust truncation of a server address for diagnostic logging (max 40 bytes).
pub fn truncate_server_address(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.len().min(40)]
}

/// Pure Safe Rust fallback reason for non-libuv server initialization errors.
pub fn server_init_non_uv_reason(status: i32) -> &'static core::ffi::CStr {
    if status == 1 { c"empty address" } else { c"?" }
}

/// The text of a server initialization error, cut where nvim's `IObuff` ends.
pub fn format_server_init_error(supplied: bool, reason: &[u8], address: &[u8]) -> CString {
    let prefix: &[u8] = if supplied {
        b"Failed to --listen: "
    } else {
        b"Failed $NVIM_LISTEN_ADDRESS: "
    };
    let mut text = [prefix, reason, b": \"", address, b"\""].concat();
    text.truncate(IOSIZE - 1);
    CString::new(text).expect("the parts are C strings")
}

pub(crate) fn server_init_error(
    supplied: bool,
    status: i32,
    address: Option<&core::ffi::CStr>,
) -> CString {
    let reason = if status < 0 {
        UvError(status).text()
    } else {
        server_init_non_uv_reason(status)
    };
    let addr = address.map_or(b"".as_slice(), core::ffi::CStr::to_bytes);
    format_server_init_error(supplied, reason.to_bytes(), addr)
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

        assert_eq!(
            format_server_init_error(true, b"empty address", b"/tmp/s").as_c_str(),
            c"Failed to --listen: empty address: \"/tmp/s\""
        );
        let long = format_server_init_error(false, b"bad", &[b'a'; 2000]);
        assert_eq!(long.as_bytes().len(), 1024);
        assert!(
            long.as_bytes()
                .starts_with(b"Failed $NVIM_LISTEN_ADDRESS: bad: \"aaa")
        );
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
