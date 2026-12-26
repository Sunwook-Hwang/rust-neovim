//! libuv callback entry points for inline editor objects.

use core::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

fn run_trampoline(f: impl FnOnce()) {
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

pub extern "C" fn loop_poll_timeout(handle: *mut c_void) {
    run_trampoline(|| crate::event::loop_state::handle_loop_poll_timeout(handle));
}

pub extern "C" fn loop_poll_timer_closed(handle: *mut c_void) {
    run_trampoline(|| crate::event::loop_state::handle_loop_poll_timer_closed(handle));
}

pub extern "C" fn loop_wakeup(_handle: *mut c_void) {
    run_trampoline(crate::event::loop_state::handle_loop_wakeup);
}
trampoline!(loop_close_walk(handle: *mut c_void, data: *mut c_void) => crate::event::loop_state::handle_loop_close_walk);
trampoline!(time_watcher_tick(handle: *mut c_void) => crate::event::watchers::handle_time_watcher_tick);
trampoline!(time_watcher_closed(handle: *mut c_void) => crate::event::watchers::handle_time_watcher_closed);
trampoline!(signal_watcher_notification(handle: *mut c_void, number: i32) => crate::event::watchers::handle_signal_watcher_notification);
trampoline!(signal_watcher_closed(handle: *mut c_void) => crate::event::watchers::handle_signal_watcher_closed);
trampoline!(process_closed(handle: *mut c_void) => crate::event::libuv_proc::handle_process_closed);
trampoline!(process_exited(handle: *mut c_void, status: i64, signal: i32) => crate::event::libuv_proc::handle_process_exited);
pub extern "C" fn process_exit_delay(_handle: *mut c_void) {
    run_trampoline(crate::event::proc::handle_process_exit_delay);
}
pub extern "C" fn process_kill_timer(_handle: *mut c_void) {
    run_trampoline(crate::event::proc::handle_process_kill_timer);
}
trampoline!(read_buffer(handle: *mut c_void, suggested: usize, buf: *mut c_void) => crate::event::rstream::handle_read_buffer);
trampoline!(read_complete(handle: *mut c_void, count: isize, buf: *const c_void) => crate::event::rstream::handle_read_complete);
trampoline!(read_file_idle(handle: *mut c_void) => crate::event::rstream::handle_read_file_idle);
trampoline!(stream_closed(handle: *mut c_void) => crate::event::stream::handle_stream_closed);
trampoline!(stream_write_complete(req: *mut c_void, status: i32) => crate::event::wstream::handle_stream_write_complete);
trampoline!(socket_connection(handle: *mut c_void, status: i32) => crate::event::socket::handle_socket_connection);
trampoline!(socket_closed(handle: *mut c_void) => crate::event::socket::handle_socket_closed);
trampoline!(socket_connect_complete(req: *mut c_void, status: i32) => crate::event::socket::handle_socket_connect_complete);
trampoline!(socket_retry_closed(handle: *mut c_void) => crate::event::socket::handle_socket_retry_closed);
pub extern "C" fn tui_startup_timeout(timer: *mut c_void) {
    run_trampoline(|| crate::upcalls_l6_grid::reovim_upcall_l6g_tui_startup_timeout(timer));
}
trampoline!(tui_input_timeout(timer: *mut c_void) => crate::upcalls_l5_input::reovim_upcall_l5i_tui_input_timeout);
trampoline!(tui_bg_query_timeout(timer: *mut c_void) => crate::upcalls_l5_input::reovim_upcall_l5i_tui_bg_query_timeout);
#[cfg(unix)]
trampoline!(pty_child_signal(handle: *mut c_void, _signal: i32) => crate::upcalls_features::reovim_upcall_feat_handle_pty_child_signal);
#[cfg(windows)]
trampoline!(win_pty_connect_complete(req: *mut c_void, status: i32) => crate::upcalls_features::reovim_upcall_feat_handle_win_pty_connect_complete);

#[cfg(windows)]
trampoline!(win_pty_free_console(console: *mut c_void) => crate::os_win_conpty::reovim_os_conpty_free);
