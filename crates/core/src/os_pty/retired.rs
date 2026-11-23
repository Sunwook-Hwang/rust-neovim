//! Retired `os/pty_proc_unix.c` (`REOVIM_RUST_CORE`): exports `reovim_unix_pty`,
//! `reovim_unix_pty_spawn`, and all 8 non-static Unix PTY C entry points.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Config as PtyConfig, reovim_pty_proc_close, reovim_pty_proc_close_master,
    reovim_pty_proc_flush_master, reovim_pty_proc_resize, reovim_pty_proc_resume,
    reovim_pty_proc_teardown, reovim_pty_proc_tty_name,
    spawn::{Config as SpawnConfig, reovim_pty_proc_spawn},
};
use core::{
    ffi::{c_ulong, c_void},
    ptr,
};

#[cfg(target_os = "macos")]
type SpeedT = c_ulong;
#[cfg(not(target_os = "macos"))]
type SpeedT = u32;

unsafe extern "C" {
    #[cfg(target_os = "macos")]
    fn __error() -> *mut i32;
    #[cfg(target_os = "linux")]
    fn __errno_location() -> *mut i32;
    fn signal(sig: i32, handler: usize) -> usize;
    fn cfsetispeed(termios: *mut c_void, speed: SpeedT) -> i32;
    fn cfsetospeed(termios: *mut c_void, speed: SpeedT) -> i32;
    fn forkpty(amaster: *mut i32, name: *mut u8, termp: *const c_void, winp: *const c_void) -> i32;
    #[cfg(target_os = "macos")]
    fn _NSGetEnviron() -> *mut *mut *mut u8;
    #[cfg(not(target_os = "macos"))]
    static mut environ: *mut c_void;
}

// `sizeof(struct termios)` is 72 bytes on macOS arm64 and 60 bytes on Linux.
static mut REOVIM_DEFAULT_TERMIOS: [u64; 9] = [0; 9];

unsafe extern "C" fn reovim_pty_errno() -> *mut i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        __error()
    }
    #[cfg(target_os = "linux")]
    unsafe {
        __errno_location()
    }
}

unsafe extern "C" fn reovim_pty_reset_signal(sig: i32) {
    unsafe {
        // SIG_DFL == 0 on macOS and Linux.
        let _ = signal(sig, 0);
    }
}

unsafe extern "C" fn reovim_pty_speeds(t: *mut c_void, speed: u32) {
    unsafe {
        let _ = cfsetispeed(t, speed as SpeedT);
        let _ = cfsetospeed(t, speed as SpeedT);
    }
}

unsafe extern "C" fn reovim_pty_fork(master: *mut i32, t: *mut c_void, w: *mut c_void) -> i32 {
    unsafe { forkpty(master, ptr::null_mut(), t, w) }
}

unsafe extern "C" fn reovim_pty_environ() -> *mut *mut c_void {
    #[cfg(target_os = "macos")]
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

#[unsafe(export_name = "reovim_unix_pty")]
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

#[unsafe(export_name = "reovim_unix_pty_spawn")]
pub static reovim_unix_pty_spawn: SpawnConfig = SpawnConfig {
    defaults: (&raw mut REOVIM_DEFAULT_TERMIOS).cast(),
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

#[unsafe(export_name = "pty_proc_spawn")]
pub unsafe extern "C" fn pty_proc_spawn(ptyproc: *mut c_void) -> i32 {
    unsafe { reovim_pty_proc_spawn(ptyproc) }
}

#[unsafe(export_name = "pty_proc_tty_name")]
pub unsafe extern "C" fn pty_proc_tty_name(ptyproc: *mut c_void) -> *const u8 {
    unsafe { reovim_pty_proc_tty_name(ptyproc) }
}

#[unsafe(export_name = "pty_proc_resize")]
pub unsafe extern "C" fn pty_proc_resize(ptyproc: *mut c_void, width: u16, height: u16) {
    unsafe { reovim_pty_proc_resize(ptyproc, width, height) }
}

#[unsafe(export_name = "pty_proc_resume")]
pub unsafe extern "C" fn pty_proc_resume(ptyproc: *mut c_void) {
    unsafe { reovim_pty_proc_resume(ptyproc) }
}

#[unsafe(export_name = "pty_proc_flush_master")]
pub unsafe extern "C" fn pty_proc_flush_master(ptyproc: *mut c_void) {
    unsafe { reovim_pty_proc_flush_master(ptyproc) }
}

#[unsafe(export_name = "pty_proc_close")]
pub unsafe extern "C" fn pty_proc_close(ptyproc: *mut c_void) {
    unsafe { reovim_pty_proc_close(ptyproc) }
}

#[unsafe(export_name = "pty_proc_close_master")]
pub unsafe extern "C" fn pty_proc_close_master(ptyproc: *mut c_void) {
    unsafe { reovim_pty_proc_close_master(ptyproc) }
}

#[unsafe(export_name = "pty_proc_teardown")]
pub unsafe extern "C" fn pty_proc_teardown(loop_: *mut c_void) {
    unsafe { reovim_pty_proc_teardown(loop_) }
}
