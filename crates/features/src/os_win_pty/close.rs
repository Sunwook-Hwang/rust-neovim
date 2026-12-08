//! Keep reading the ConPTY output while a worker closes its pseudoconsole.
use crate::os_win_conpty::reovim_os_conpty_free;
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};

type Handle = *mut c_void;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForSingleObject(handle: Handle, timeout: u32) -> u32;
}

// False leaves the caller owning the console. It can close it once the read end is gone.
pub(super) fn close_and_drain(console: Handle, mut pump_output: impl FnMut() -> bool) -> bool {
    // SAFETY: `console` is an owned ConPTY handle closed on the detached worker thread.
    unsafe {
        let mut thread = ptr::null_mut();
        if legacy::create_thread(&mut thread, legacy::win_pty_free_console, console) != 0 {
            return false;
        }
        while WaitForSingleObject(thread, 0) == 258 && pump_output() {}
        legacy::detach_thread(&mut thread);
        true
    }
}

pub(super) fn finish_after_pipe_close(console: &mut Handle) {
    // SAFETY: `*console` is an owned ConPTY handle (or null) freed once.
    unsafe { reovim_os_conpty_free(core::mem::replace(console, ptr::null_mut())) };
}
