//! Retired `channel.c` (`REOVIM_RUST_CORE`): owns the file-scope statics (`DID_STDIO`,
//! `NEXT_CHAN_ID`), OS/message shims, and the `#[no_mangle]` `channel_close` FFI export.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use crate::{
    ffi::libc_ext::{dup2, fcntl, freopen, stderr},
    runtime_rs::uv::error::UvError,
};
use core::{
    ffi::CStr,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

pub(super) use crate::upcalls_l6_grid::{
    reovim_upcall_l6g_terminal_buf as terminal_buf,
    reovim_upcall_l6g_terminal_close as terminal_close,
    reovim_upcall_l6g_terminal_destroy as terminal_destroy,
};
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cl_attach_to_restarted_server as ui_client_attach_to_restarted_server;

const LOGLVL_ERR: i32 = 4;
#[cfg(target_os = "macos")]
const F_DUPFD_CLOEXEC: i32 = 67;
#[cfg(target_os = "linux")]
const F_DUPFD_CLOEXEC: i32 = 1030;

// File-scope statics previously defined in `channel.c`.
pub(super) static DID_STDIO: AtomicBool = AtomicBool::new(false);
/// Next free id for a job or rpc channel (`CHAN_STDERR + 1` == 3).
pub(super) static NEXT_CHAN_ID: AtomicU64 = AtomicU64::new(3);

#[inline]
pub(super) fn next_chan_id() -> u64 {
    NEXT_CHAN_ID.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_next_chan_id(v: u64) {
    NEXT_CHAN_ID.store(v, Ordering::Relaxed);
}

#[inline]
pub(super) fn did_stdio() -> bool {
    DID_STDIO.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_did_stdio(v: bool) {
    DID_STDIO.store(v, Ordering::Relaxed);
}

pub(super) fn stderr_redirect() {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    // SAFETY: `/dev/null` and `"w"` are valid NUL-terminated static strings and `stderr` is the libc stream.
    unsafe {
        let _ = freopen(c"/dev/null".as_ptr(), c"w".as_ptr(), stderr);
    }
}

pub(super) fn fd_duplicate(fd: i32) -> i32 {
    // SAFETY: `fcntl(F_DUPFD_CLOEXEC)` on an integer descriptor is memory-safe (returns `EBADF` if invalid).
    unsafe { fcntl(fd, F_DUPFD_CLOEXEC, 3i32) }
}

pub(super) fn fd_redirect(from: i32, to: i32) -> i32 {
    // SAFETY: `dup2` on integer descriptors is memory-safe (returns `EBADF` if invalid).
    unsafe { dup2(from, to) }
}

pub(super) fn console_noop(_op: i32, _arg: isize) -> isize {
    0
}

/// Writes `bytes` to the descriptor `fd` and says how many of them went out.
pub(super) fn write_all(fd: i32, bytes: &[u8]) -> usize {
    let mut written = 0;
    while written < bytes.len() {
        match crate::runtime_rs::uv::fs::write(fd, &bytes[written..], -1) {
            Ok(0) | Err(_) => break,
            Ok(n) => written += n,
        }
    }
    written
}

pub(super) enum ChannelError<'a> {
    PtyDetach,
    JobSpawn { name: Option<&'a CStr>, errno: i32 },
    DuplicateStreamKey { name: Option<&'a CStr>, id: u64 },
}

pub(super) fn channel_error(err: ChannelError<'_>) {
    use crate::message::{FormatArg, semsg_fmt};
    match err {
        ChannelError::PtyDetach => {
            semsg_fmt(
                reovim_base::errors::E_INVARG2,
                &[FormatArg::Str(c"terminal/pty job cannot be detached")],
            );
        }
        ChannelError::JobSpawn { name, errno } => {
            semsg_fmt(
                reovim_base::errors::E_JOBSPAWN,
                &[FormatArg::Str(UvError(errno).text()), name.into()],
            );
        }
        ChannelError::DuplicateStreamKey { name, id } => {
            semsg_fmt(
                reovim_base::errors::E_STREAMKEY,
                &[name.into(), FormatArg::Unsigned(id)],
            );
        }
    }
}

pub(super) fn log_accept_error(error: i32) {
    let err_s = UvError(error).message();
    crate::logging::log_line(
        LOGLVL_ERR,
        c"reovim_channel_log",
        123,
        true,
        format_args!("Failed to accept connection: {err_s}"),
    );
}

// Exported for plugin `ffi.cdef` callers (fzf-lua).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn channel_close(id: u64, part: i32, error: *mut *const u8) -> bool {
    let closed = super::close(id, part);
    if let Err(message) = closed {
        // SAFETY: `error` is null or writable. The message lives as long as the program.
        if let Some(error) = unsafe { error.as_mut() } {
            *error = message.as_ptr().cast();
        }
    }
    closed.is_ok()
}
