//! Retired `os/pty_proc_unix.c` (`REOVIM_RUST_CORE`): exports `reovim_unix_pty` and all 8
//! non-static Unix PTY C entry points. `reovim_unix_pty_spawn` is Rust-internal.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

pub use super::spawn::reovim_pty_proc_spawn as pty_proc_spawn;
use super::{Config as PtyConfig, spawn::Config as SpawnConfig};
pub use super::{
    reovim_pty_proc_close as pty_proc_close, reovim_pty_proc_close_master as pty_proc_close_master,
    reovim_pty_proc_flush_master as pty_proc_flush_master,
    reovim_pty_proc_resize as pty_proc_resize, reovim_pty_proc_resume as pty_proc_resume,
    reovim_pty_proc_teardown as pty_proc_teardown, reovim_pty_proc_tty_name as pty_proc_tty_name,
};
use core::{
    ffi::{c_ulong, c_void},
    ptr,
};
use reovim_base::SyncCell;

#[cfg(target_os = "macos")]
type SpeedT = c_ulong;
#[cfg(not(target_os = "macos"))]
type SpeedT = u32;

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(not(target_os = "macos"))]
use crate::ffi::libc_ext::environ;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::{__error, _NSGetEnviron};
use crate::ffi::libc_ext::{cfsetispeed, cfsetospeed, forkpty, signal};

// `sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux.
static REOVIM_DEFAULT_TERMIOS: SyncCell<[u64; 9]> = SyncCell::new([0; 9]);

unsafe extern "C" fn reovim_pty_errno() -> *mut i32 {
    #[cfg(target_os = "macos")]
    // SAFETY: `__error()` returns the thread-local errno pointer on macOS.
    unsafe {
        __error()
    }
    #[cfg(target_os = "linux")]
    // SAFETY: `__errno_location()` returns the thread-local errno pointer on Linux.
    unsafe {
        __errno_location()
    }
}

unsafe extern "C" fn reovim_pty_reset_signal(sig: i32) {
    // SAFETY: Resetting a child signal handler to SIG_DFL (0) is safe after fork.
    unsafe {
        // SIG_DFL == 0 on macOS and Linux.
        let _ = signal(sig, 0);
    }
}

unsafe extern "C" fn reovim_pty_speeds(t: *mut c_void, speed: u32) {
    // SAFETY: Caller passes a valid `termios` pointer.
    unsafe {
        let _ = cfsetispeed(t, speed as SpeedT);
        let _ = cfsetospeed(t, speed as SpeedT);
    }
}

unsafe extern "C" fn reovim_pty_fork(master: *mut i32, t: *mut c_void, w: *mut c_void) -> i32 {
    // SAFETY: Caller passes valid `master`, `termios`, and `winsize` pointers to `forkpty`.
    unsafe { forkpty(master, ptr::null_mut(), t, w) }
}

unsafe extern "C" fn reovim_pty_environ() -> *mut *mut c_void {
    #[cfg(target_os = "macos")]
    // SAFETY: `_NSGetEnviron()` returns a valid pointer to the process `environ` global.
    unsafe {
        _NSGetEnviron().cast()
    }
    #[cfg(not(target_os = "macos"))]
    {
        &raw mut environ
    }
}

unsafe extern "C" fn reovim_pty_wstopped(s: i32) -> i32 {
    #[cfg(target_os = "macos")]
    {
        i32::from((s & 0x7f) == 0x7f && (s >> 8) != 0x13)
    }
    #[cfg(not(target_os = "macos"))]
    {
        i32::from((s & 0xff) == 0x7f)
    }
}

unsafe extern "C" fn reovim_pty_wcontinued(s: i32) -> i32 {
    #[cfg(target_os = "macos")]
    {
        i32::from((s & 0x7f) == 0x7f && (s >> 8) == 0x13)
    }
    #[cfg(not(target_os = "macos"))]
    {
        i32::from(s == 0xffff)
    }
}

unsafe extern "C" fn reovim_pty_wexited(s: i32) -> i32 {
    i32::from((s & 0x7f) == 0)
}

unsafe extern "C" fn reovim_pty_wexitstatus(s: i32) -> i32 {
    (s >> 8) & 0xff
}

unsafe extern "C" fn reovim_pty_wsignaled(s: i32) -> i32 {
    i32::from((s & 0x7f) != 0x7f && (s & 0x7f) != 0)
}

unsafe extern "C" fn reovim_pty_wtermsig(s: i32) -> i32 {
    s & 0x7f
}

// SAFETY: PTY config tables are immutable and point to process-lifetime statics/functions.
unsafe impl Sync for PtyConfig {}
unsafe impl Sync for SpawnConfig {}

pub static reovim_unix_pty: PtyConfig = PtyConfig {
    size: 1472,
    fd: 1468,
    width: 1456,
    height: 1458,
    winsize: 1460,
    #[cfg(target_os = "macos")]
    set_winsize: 0x8008_7467,
    #[cfg(target_os = "linux")]
    set_winsize: 0x5414,
    #[cfg(target_os = "macos")]
    cont: 19,
    #[cfg(target_os = "linux")]
    cont: 18,
    interrupted: 4,
};

pub static reovim_unix_pty_spawn: SpawnConfig = SpawnConfig {
    defaults: REOVIM_DEFAULT_TERMIOS.get().cast(),
    state_cb: 1416,
    #[cfg(target_os = "macos")]
    flag_width: 8,
    #[cfg(target_os = "linux")]
    flag_width: 4,
    #[cfg(target_os = "macos")]
    flag_offsets: [0, 8, 16, 24],
    #[cfg(target_os = "linux")]
    flag_offsets: [0, 4, 8, 12],
    #[cfg(target_os = "macos")]
    cc: 32,
    #[cfg(target_os = "linux")]
    cc: 17,
    #[cfg(target_os = "macos")]
    initial: [768, 3, 2816, 1422],
    #[cfg(target_os = "linux")]
    initial: [0x0500, 0x0005, 0x00b0, 0x803b],
    #[cfg(target_os = "macos")]
    extra: [16384, 0, 0, 65],
    #[cfg(target_os = "linux")]
    extra: [0x4000, 0, 0, 0x0a00],
    #[cfg(target_os = "macos")]
    cc_index: [8, 9, 3, 5, 0, 1, 2, 12, 13, 10, 6, 4, 14, 16, 17],
    #[cfg(target_os = "linux")]
    cc_index: [0, 1, 2, 3, 4, 11, 16, 8, 9, 10, 12, 14, 15, 6, 5],
    #[cfg(target_os = "macos")]
    disabled: 255,
    #[cfg(target_os = "linux")]
    disabled: 0,
    #[cfg(target_os = "macos")]
    reset_signals: [20, 1, 2, 3, 15, 14],
    #[cfg(target_os = "linux")]
    reset_signals: [17, 1, 2, 3, 15, 14],
    #[cfg(target_os = "macos")]
    wait_flags: 19,
    #[cfg(target_os = "linux")]
    wait_flags: 11,
    getfl: 3,
    setfl: 4,
    #[cfg(target_os = "macos")]
    nonblock: 4,
    #[cfg(target_os = "linux")]
    nonblock: 2048,
    getfd: 1,
    setfd: 2,
    cloexec: 1,
    error_number: reovim_pty_errno,
    reset_signal: reovim_pty_reset_signal,
    speeds: reovim_pty_speeds,
    fork_pty: reovim_pty_fork,
    environment: reovim_pty_environ,
    wstopped: reovim_pty_wstopped,
    wcontinued: reovim_pty_wcontinued,
    wexited: reovim_pty_wexited,
    wexitstatus: reovim_pty_wexitstatus,
    wsignaled: reovim_pty_wsignaled,
    wtermsig: reovim_pty_wtermsig,
};
