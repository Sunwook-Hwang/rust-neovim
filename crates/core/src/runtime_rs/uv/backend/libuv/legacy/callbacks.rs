//! libuv callback entry points for inline editor objects.

#[cfg(windows)]
use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub(in crate::runtime_rs::uv) fn run_trampoline(f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        // This legacy C ABI aborts on a panic already. Returning is unsafe for e.g.
        // a buffer allocation callback whose output may be uninitialized.
        std::process::abort();
    }
}

#[cfg(windows)]
pub unsafe extern "C" fn win_pty_free_console(console: *mut c_void) {
    run_trampoline(|| {
        // SAFETY: libuv passes this operation's arguments while the editor-owned
        // handle or request and its data are still live.
        unsafe { crate::os_win_conpty::reovim_os_conpty_free(console) }
    });
}
