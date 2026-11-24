//! Retired C entry points and layout metadata for `upstream/neovim/src/nvim/os/pty_proc_win.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::process::{
    Handle, Layout, reovim_pty_proc_close, reovim_pty_proc_close_master,
    reovim_pty_proc_flush_master, reovim_pty_proc_resize, reovim_pty_proc_resume,
    reovim_pty_proc_spawn, reovim_pty_proc_teardown, reovim_pty_proc_tty_name,
};

// 64-bit Windows (`_WIN64`) layout for `PtyProc` and `uv_connect_t` (libuv 1.x):
// - `UV_REQ_FIELDS` = 112 bytes; `uv_connect_t` = 128 bytes with `handle` at offset 120
// - `uv_pipe_t` = 576 bytes (largest arm of `Stream::uv`), `Stream` = 696 bytes,
//   `RStream` = 760 bytes, `Proc` = 2344 bytes (align 8)
// - `PtyProc { Proc proc; uint16_t width, height; conpty_t *conpty; HANDLE finish_wait; HANDLE proc_handle; }`:
//   width=2344, height=2346, conpty=2352, finish_wait=2360, proc_handle=2368, size=2376
// - `UV_RUN_ONCE` = 1, `UV_ENOSYS` = -4054 (Windows `UV__ENOSYS` in `uv/errno.h`)
#[unsafe(no_mangle)]
pub static reovim_win_pty: Layout = Layout {
    size: 2376,          // sizeof(PtyProc)
    width: 2344,         // offsetof(PtyProc, width)
    height: 2346,        // offsetof(PtyProc, height)
    conpty: 2352,        // offsetof(PtyProc, conpty)
    finish_wait: 2360,   // offsetof(PtyProc, finish_wait)
    process: 2368,       // offsetof(PtyProc, proc_handle)
    connect_size: 128,   // sizeof(uv_connect_t)
    connect_handle: 120, // offsetof(uv_connect_t, handle)
    uv_once: 1,          // UV_RUN_ONCE
    unavailable: -4054,  // UV_ENOSYS
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_spawn(ptyproc: Handle) -> i32 {
    unsafe { reovim_pty_proc_spawn(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_tty_name(ptyproc: Handle) -> *const u8 {
    unsafe { reovim_pty_proc_tty_name(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_resize(ptyproc: Handle, width: u16, height: u16) {
    unsafe { reovim_pty_proc_resize(ptyproc, width, height) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_resume(ptyproc: Handle) {
    unsafe { reovim_pty_proc_resume(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_flush_master(ptyproc: Handle) {
    unsafe { reovim_pty_proc_flush_master(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_close(ptyproc: Handle) {
    unsafe { reovim_pty_proc_close(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_close_master(ptyproc: Handle) {
    unsafe { reovim_pty_proc_close_master(ptyproc) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pty_proc_teardown(loop_: Handle) {
    unsafe { reovim_pty_proc_teardown(loop_) }
}
