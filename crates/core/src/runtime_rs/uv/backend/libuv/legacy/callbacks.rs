//! libuv callback entry points for inline editor objects.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

pub(in crate::runtime_rs::uv) fn run_trampoline(f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        // This legacy C ABI aborts on a panic already. Returning is unsafe for e.g.
        // a buffer allocation callback whose output may be uninitialized.
        std::process::abort();
    }
}

macro_rules! trampoline {
    ($name:ident($($arg:ident: $ty:ty),* $(,)?) => $handler:path) => {
        pub unsafe extern "C" fn $name($($arg: $ty),*) {
            run_trampoline(|| {
                // SAFETY: libuv passes this operation's arguments while the editor-owned
                // handle or request and its data are still live.
                unsafe { $handler($($arg),*) }
            });
        }
    };
}

trampoline!(process_closed(handle: *mut c_void) => crate::event::libuv_proc::handle_process_closed);
trampoline!(process_exited(handle: *mut c_void, status: i64, signal: i32) => crate::event::libuv_proc::handle_process_exited);
trampoline!(socket_connection(handle: *mut c_void, status: i32) => crate::event::socket::handle_socket_connection);
trampoline!(socket_closed(handle: *mut c_void) => crate::event::socket::handle_socket_closed);
trampoline!(socket_retry_closed(handle: *mut c_void) => crate::event::socket::handle_socket_retry_closed);

#[cfg(windows)]
trampoline!(win_pty_free_console(console: *mut c_void) => crate::os_win_conpty::reovim_os_conpty_free);
