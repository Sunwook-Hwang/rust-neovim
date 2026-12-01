//! Startup and shutdown ordering for the editor's main event loop.
use super::{channel, loop_state, multiqueue, proc, proc_host, runtime, server, stream};
use crate::{
    autocmd::commands as autocmd_commands,
    environment::reovim_env_init,
    input::os as os_input,
    os_signal::{reovim_signal_init, reovim_signal_teardown},
    storage::memline::lifecycle as memline_lifecycle,
    terminal::{reovim_terminal_init, reovim_terminal_teardown},
    ui,
};
use core::{ffi::c_void, ptr};

use crate::ui::retired::ui_call_stop;
use crate::ui_client::retired::ui_client_stop;

use crate::value::expression::evaluator::retired::timer_teardown;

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
        ui::init();
    }
}

/// # Safety
/// The caller owns the main loop and passes its current event queue, possibly null during startup.
pub unsafe extern "C" fn reovim_event_teardown(
    main_loop: *mut c_void,
    events: *mut c_void,
) -> bool {
    crate::regex::dump_regcomp_stats_if_requested();
    crate::search::patterns::dump_search_index_stats();
    crate::regex::dump_regex_ic_stats();
    crate::runtime_rs::lsp::rpc::dump_send_stats();
    crate::regex::dump_nfa_prefilter_stats();
    crate::popupmenu::dump_pum_width_stats();
    crate::lua::converter::executor::dump_lua_hotpath_stats();
    crate::fuzzy::dump_fuzzy_stats();
    crate::value::indent::dump_breakindent_stats();
    #[cfg(feature = "steel")]
    crate::runtime::steel_loader::dump_require_stats();
    crate::value::expression::evaluator::userfunc::dump_userfunc_stats();
    crate::value::window::frame::dump_write_copy_stats();
    #[cfg(feature = "steel")]
    crate::steel::defaults::dump_defaults_stats();
    crate::runtime::script_bytes::dump_source_stats();
    #[cfg(feature = "steel")]
    crate::runtime_rs::filetype::dump_filetype_stats();
    crate::highlight::core::dump_hl_inspect_stats();
    crate::options::dump_set_option_copy_stats();
    crate::runtime_rs::lsp::api::dump_dispatch_stats();
    crate::autocmd::engine::dump_fire_stats();
    unsafe {
        if events.is_null() {
            os_input::stop();
            multiqueue::drain_item_freelist(runtime::runtime_hf::allocation());
            return true;
        }
        let host = runtime::native_host();
        multiqueue::reovim_multiqueue_process_events(
            events.cast(),
            runtime::runtime_hf::allocation(),
        );
        loop_state::reovim_event_loop_loop_poll_events(main_loop, 0, host);
        os_input::stop();
        server::teardown_native();
        channel::reovim_channel_channel_teardown(channel::native_host());
        proc::reovim_event_proc_proc_teardown(main_loop, proc_host::native_host());
        crate::runtime_rs::uv::discard_scheduled();
        crate::runtime_rs::lsp::state::terminate_remaining();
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
            ui::flush();
            ui_call_stop();
        }
        if !teardown() && status == 0 {
            status = 1;
        }
        // Teardown can dispatch queued events. Read the live channel again.
        if ui_client_channel_id() != 0 {
            drain_output();
        } else {
            memline_lifecycle::close_all(true);
        }
        if used_stdin() {
            stream::set_blocking(0, true);
        }
        status
    }
}

pub mod leave;
