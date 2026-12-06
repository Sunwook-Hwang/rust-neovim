//! Startup and shutdown ordering for the editor's main event loop.
use super::{channel, loop_state, multiqueue, proc, runtime, server, stream};
use crate::{
    autocmd::commands as autocmd_commands,
    environment::reovim_env_init,
    os_signal::{reovim_signal_init, reovim_signal_teardown},
    upcalls_l2_storage::reovim_upcall_l2s_ml_close_all,
    upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_init as reovim_terminal_init,
        reovim_upcall_l6g_terminal_teardown as reovim_terminal_teardown,
    },
};
use core::{ffi::c_void, ptr};

use crate::upcalls_l6_ui::reovim_upcall_l6u_c_stop as ui_call_stop;
use crate::upcalls_l6_ui::reovim_upcall_l6u_cl_stop as ui_client_stop;

use crate::upcalls_l4_eval::reovim_upcall_l4e_e_timer_teardown as timer_teardown;

fn resolve_exit_status(
    initial: i32,
    ui_client_id: u64,
    ui_client_status: i32,
    teardown_ok: bool,
) -> i32 {
    let mut status = initial;
    if ui_client_id != 0 && status == 0 {
        status = ui_client_status;
    }
    if !teardown_ok && status == 0 {
        status = 1;
    }
    status
}

#[inline]
unsafe fn set_exiting(val: bool) {
    // SAFETY: Accessed on the editor main thread during process exit.
    unsafe {
        *crate::startup::globals_retired::exiting
            .get()
            .cast::<bool>() = val;
    }
}

#[inline]
unsafe fn ui_client_channel_id() -> u64 {
    // SAFETY: Accessed on the editor main thread during process exit.
    unsafe {
        *crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast_const()
            .cast::<u64>()
    }
}

#[inline]
unsafe fn used_stdin() -> bool {
    // SAFETY: Accessed on the editor main thread during process exit.
    unsafe {
        *crate::startup::globals_retired::used_stdin
            .get()
            .cast_const()
            .cast::<bool>()
    }
}

/// # Safety
/// The three pointers refer to the native main loop, its events field and the resize queue slot.
pub unsafe extern "C" fn reovim_event_init(
    main_loop: *mut c_void,
    events: *const *mut c_void,
    resize_events: *mut *mut c_void,
) {
    // SAFETY: Called once during main-thread startup with valid loop and queue pointers.
    unsafe {
        let _host = runtime::native_host();
        loop_state::reovim_event_loop_loop_init(main_loop, ptr::null_mut());
        reovim_env_init();
        *resize_events = multiqueue::reovim_multiqueue_new_child((*events).cast()).cast();
        autocmd_commands::init();
        reovim_signal_init();
        channel::reovim_channel_channel_init();
        reovim_terminal_init();
        crate::upcalls_l6_ui::reovim_upcall_l6u_init();
    }
}

/// # Safety
/// The caller owns the main loop and passes its current event queue, possibly null during startup.
pub unsafe extern "C" fn reovim_event_teardown(
    main_loop: *mut c_void,
    events: *mut c_void,
) -> bool {
    // SAFETY: Exit-time L3 stats dump has no preconditions.
    unsafe { crate::upcalls_l3::reovim_upcall_l3_dump_exit_stats() };
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_dump_pum_width_stats() };
    crate::script::lua_abi::dump_lua_hotpath_stats();
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_i_dump_breakindent_stats() };
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_dump_userfunc_stats() };
    crate::value::window::frame::dump_write_copy_stats();
    // SAFETY: Exit-time L2 highlight stats dump has no preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_dump_hl_inspect_stats() };
    crate::options::dump_set_option_copy_stats();
    // SAFETY: Exit-time L6 API dispatch stats dump has no preconditions.
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_dump_dispatch_stats() };
    crate::autocmd::engine::dump_fire_stats();
    // SAFETY: Exit-time L5 cinkeys stats dump has no preconditions.
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_ci_dump_cinkeys_stats() };
    // SAFETY: Called once during main-thread teardown with exclusive ownership of `main_loop`.
    unsafe {
        if events.is_null() {
            crate::upcalls_l5_input::reovim_upcall_l5i_os_stop();
            multiqueue::drain_item_freelist();
            return true;
        }
        let _host = runtime::native_host();
        multiqueue::reovim_multiqueue_process_events(events.cast());
        loop_state::reovim_event_loop_loop_poll_events(main_loop, 0);
        crate::upcalls_l5_input::reovim_upcall_l5i_os_stop();
        server::teardown_native();
        channel::reovim_channel_channel_teardown();
        proc::reovim_event_proc_proc_teardown(main_loop);
        crate::runtime_rs::uv::discard_scheduled();
        crate::runtime_rs::uv::teardown_processes(main_loop);
        timer_teardown();
        reovim_signal_teardown();
        reovim_terminal_teardown();
        let closed = loop_state::reovim_event_loop_loop_close(main_loop, true);
        multiqueue::drain_item_freelist();
        closed
    }
}

/// # Safety
/// Called during process exit with valid native event and platform terminal services.
pub unsafe extern "C" fn reovim_os_exit(
    status: i32,
    teardown: unsafe extern "C" fn() -> bool,
    drain_output: unsafe extern "C" fn(),
) -> i32 {
    // SAFETY: Called once during process exit on the main thread with valid teardown callbacks.
    unsafe {
        set_exiting(true);
        let client_id = ui_client_channel_id();
        let client_status = if client_id != 0 {
            ui_client_stop();
            *crate::startup::globals_retired::ui_client_exit_status
                .get()
                .cast::<i32>()
        } else {
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            ui_call_stop();
            0
        };
        let teardown_ok = teardown();
        let final_status = resolve_exit_status(status, client_id, client_status, teardown_ok);
        // Teardown can dispatch queued events. Read the live channel again.
        if ui_client_channel_id() != 0 {
            drain_output();
        } else {
            reovim_upcall_l2s_ml_close_all(true);
        }
        if used_stdin() {
            stream::set_blocking(0, true);
        }
        final_status
    }
}

pub mod leave;

#[cfg(test)]
mod tests {
    use super::resolve_exit_status;

    #[test]
    fn resolve_exit_status_preserves_explicit_nonzero_and_propagates_failures() {
        assert_eq!(resolve_exit_status(0, 0, 0, true), 0);
        assert_eq!(resolve_exit_status(0, 0, 0, false), 1);
        assert_eq!(resolve_exit_status(2, 0, 0, false), 2);
        assert_eq!(resolve_exit_status(0, 3, 5, true), 5);
        assert_eq!(resolve_exit_status(0, 3, 0, false), 1);
        assert_eq!(resolve_exit_status(7, 3, 5, false), 7);
    }
}
