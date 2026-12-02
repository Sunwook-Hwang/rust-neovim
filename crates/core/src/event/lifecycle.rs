//! Startup and shutdown ordering for the editor's main event loop.
use super::{channel, loop_state, multiqueue, proc, proc_host, runtime, server, stream};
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

#[inline]
unsafe fn set_exiting(val: bool) {
    unsafe {
        *(&raw mut crate::startup::globals_retired::exiting).cast::<bool>() = val;
    }
}

#[inline]
unsafe fn ui_client_channel_id() -> u64 {
    unsafe { *(&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>() }
}

#[inline]
unsafe fn used_stdin() -> bool {
    unsafe { *(&raw const crate::startup::globals_retired::used_stdin).cast::<bool>() }
}

/// # Safety
/// The three pointers refer to the native main loop, its events field and the resize queue slot.
pub unsafe extern "C" fn reovim_event_init(
    main_loop: *mut c_void,
    events: *const *mut c_void,
    resize_events: *mut *mut c_void,
) {
    unsafe {
        let host = runtime::native_host();
        loop_state::reovim_event_loop_loop_init(main_loop, ptr::null_mut(), host);
        reovim_env_init();
        *resize_events = multiqueue::reovim_multiqueue_new_child(
            (*events).cast(),
            runtime::runtime_hf::allocation(),
        )
        .cast();
        autocmd_commands::init();
        reovim_signal_init();
        channel::reovim_channel_channel_init(channel::native_host());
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
    crate::upcalls_l8_l9::lsp_dump_send_stats();
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_dump_pum_width_stats() };
    crate::script::lua_abi::dump_lua_hotpath_stats();
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l5_edit::reovim_upcall_l5e_i_dump_breakindent_stats() };
    #[cfg(feature = "steel")]
    crate::runtime::steel_loader::dump_require_stats();
    // SAFETY: Shutdown diagnostics dump is safe to invoke on the main editor thread.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_e_dump_userfunc_stats() };
    crate::value::window::frame::dump_write_copy_stats();
    #[cfg(feature = "steel")]
    crate::script::steel_hooks::dump_defaults_stats();
    // SAFETY: Exit-time L4 runtime source stats dump has no preconditions.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_dump_source_stats() };
    #[cfg(feature = "steel")]
    crate::upcalls_l8_l9::dump_filetype_stats();
    // SAFETY: Exit-time L2 highlight stats dump has no preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_dump_hl_inspect_stats() };
    crate::options::dump_set_option_copy_stats();
    // SAFETY: Exit-time L6 API dispatch stats dump has no preconditions.
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_dump_dispatch_stats() };
    crate::autocmd::engine::dump_fire_stats();
    unsafe {
        if events.is_null() {
            crate::upcalls_l5_input::reovim_upcall_l5i_os_stop();
            multiqueue::drain_item_freelist(runtime::runtime_hf::allocation());
            return true;
        }
        let host = runtime::native_host();
        multiqueue::reovim_multiqueue_process_events(
            events.cast(),
            runtime::runtime_hf::allocation(),
        );
        loop_state::reovim_event_loop_loop_poll_events(main_loop, 0, host);
        crate::upcalls_l5_input::reovim_upcall_l5i_os_stop();
        server::teardown_native();
        channel::reovim_channel_channel_teardown(channel::native_host());
        proc::reovim_event_proc_proc_teardown(main_loop, proc_host::native_host());
        crate::runtime_rs::uv::discard_scheduled();
        crate::upcalls_l8_l9::lsp_terminate_remaining();
        crate::runtime_rs::uv::teardown_processes(main_loop);
        timer_teardown();
        reovim_signal_teardown();
        reovim_terminal_teardown();
        let closed = loop_state::reovim_event_loop_loop_close(main_loop, true, host);
        multiqueue::drain_item_freelist(runtime::runtime_hf::allocation());
        closed
    }
}

/// # Safety
/// Called during process exit with valid native event and platform terminal services.
pub unsafe extern "C" fn reovim_os_exit(
    mut status: i32,
    teardown: unsafe extern "C" fn() -> bool,
    drain_output: unsafe extern "C" fn(),
) -> i32 {
    unsafe {
        set_exiting(true);
        if ui_client_channel_id() != 0 {
            ui_client_stop();
            if status == 0 {
                status = *(&raw mut crate::startup::globals_retired::ui_client_exit_status)
                    .cast::<i32>();
            }
        } else {
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            ui_call_stop();
        }
        if !teardown() && status == 0 {
            status = 1;
        }
        // Teardown can dispatch queued events. Read the live channel again.
        if ui_client_channel_id() != 0 {
            drain_output();
        } else {
            reovim_upcall_l2s_ml_close_all(true);
        }
        if used_stdin() {
            stream::set_blocking(0, true);
        }
        status
    }
}

pub mod leave;
