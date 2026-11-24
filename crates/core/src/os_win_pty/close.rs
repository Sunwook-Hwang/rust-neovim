//! Keep reading the ConPTY output while a worker closes its pseudoconsole.
use crate::os_win_conpty::reovim_os_conpty_free;
use core::{ffi::c_void, ptr};

type Handle = *mut c_void;
unsafe extern "C" {
    fn uv_thread_create(thread: *mut Handle, run: unsafe extern "C" fn(Handle), arg: Handle)
    -> i32;
    fn uv_thread_detach(thread: *mut Handle) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForSingleObject(handle: Handle, timeout: u32) -> u32;
}

// False leaves the caller owning the console. It can close it once the read end is gone.
pub(super) unsafe fn close_and_drain(
    console: Handle,
    mut pump_output: impl FnMut() -> bool,
) -> bool {
    unsafe {
        let mut thread = ptr::null_mut();
        if uv_thread_create(&mut thread, reovim_os_conpty_free, console) != 0 {
            return false;
        }
        while WaitForSingleObject(thread, 0) == 258 && pump_output() {}
        uv_thread_detach(&mut thread);
        true
    }
}

pub(super) unsafe fn finish_after_pipe_close(console: &mut Handle) {
    unsafe { reovim_os_conpty_free(core::mem::replace(console, ptr::null_mut())) };
}
