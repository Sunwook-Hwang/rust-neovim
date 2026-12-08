//! Retired `channel.c` (`REOVIM_RUST_CORE`): owns the file-scope statics (`DID_STDIO`,
//! `NEXT_CHAN_ID`), OS/message shims, and the `#[no_mangle]` `channel_close` FFI export.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use crate::{
    ffi::libc_ext::{dup2, fcntl, freopen, stderr},
    runtime_rs::uv::error::UvError,
    startup::globals_retired,
};
use core::{
    ptr,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

pub(super) use crate::event::libuv_proc::retired::{
    pty_proc_close_master, pty_proc_resize, pty_proc_resume, pty_proc_tty_name,
};
pub(super) use crate::filesystem::descriptors::os_write;
pub(super) use crate::upcalls_l6_grid::{
    reovim_upcall_l6g_terminal_buf as terminal_buf,
    reovim_upcall_l6g_terminal_close as terminal_close,
    reovim_upcall_l6g_terminal_destroy as terminal_destroy,
};
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cl_attach_to_restarted_server as ui_client_attach_to_restarted_server;

const LOGLVL_ERR: i32 = 4;
pub(super) const LOOP_EVENTS_OFFSET: usize = 1072;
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

pub(super) unsafe fn stderr_redirect() {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    // SAFETY: `/dev/null` and `"w"` are valid NUL-terminated static strings and `stderr` is the libc stream.
    unsafe {
        let _ = freopen(c"/dev/null".as_ptr(), c"w".as_ptr(), stderr);
    }
}

pub(super) unsafe fn fd_duplicate(fd: i32) -> i32 {
    // SAFETY: Caller passes a valid open file descriptor (0 or 1).
    unsafe { fcntl(fd, F_DUPFD_CLOEXEC, 3i32) }
}

pub(super) unsafe fn fd_redirect(from: i32, to: i32) -> i32 {
    // SAFETY: Caller passes valid file descriptors.
    unsafe { dup2(from, to) }
}

pub(super) fn console_noop(_op: i32, _arg: isize) -> isize {
    0
}

pub(super) unsafe fn channel_error(kind: i32, name: *const u8, number: u64) {
    use crate::message::{FormatArg, semsg_fmt};
    // SAFETY: Format globals are static C strings and `name` is a valid C string when used by `kind` 1 or 2.
    unsafe {
        match kind {
            0 => {
                semsg_fmt(
                    (&raw const globals_retired::e_invarg2).cast(),
                    &[FormatArg::Str(
                        c"terminal/pty job cannot be detached".as_ptr().cast(),
                    )],
                );
            }
            1 => {
                semsg_fmt(
                    (&raw const globals_retired::e_jobspawn).cast(),
                    &[
                        FormatArg::Str(UvError(number as i32).message_ptr()),
                        FormatArg::Str(name),
                    ],
                );
            }
            2 => {
                semsg_fmt(
                    (&raw const globals_retired::e_streamkey).cast(),
                    &[FormatArg::Str(name), FormatArg::Unsigned(number)],
                );
            }
            _ => std::process::abort(),
        }
    }
}

pub(super) unsafe fn log_accept_error(error: i32) {
    // SAFETY: `UvError::message_ptr()` returns a static NUL-terminated string.
    unsafe {
        let err_s = crate::logging::cstr_lossy(UvError(error).message_ptr());
        crate::logging::log_fmt(
            LOGLVL_ERR,
            ptr::null(),
            c"reovim_channel_log",
            123,
            true,
            format_args!("Failed to accept connection: {err_s}"),
        );
    }
}

// Exported for plugin `ffi.cdef` callers (fzf-lua).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn channel_close(id: u64, part: i32, error: *mut *const u8) -> bool {
    // SAFETY: Caller obeys the Neovim `channel_close` C ABI.
    unsafe { super::close(id, part, error) }
}
