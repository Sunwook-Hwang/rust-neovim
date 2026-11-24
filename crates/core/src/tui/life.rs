//! TUI startup, suspension, shutdown and native event-loop integration.
use super::{
    Tui, device, out,
    output::{self, reovim_tui_terminfo_out as ti},
    read, render, reovim_tui_mouse_off, reovim_tui_mouse_on, reovim_tui_reset_key_encoding,
    reovim_tui_set_term_mode, style, write,
};
use crate::{
    allocation::{
        self, Arena, reovim_arena_finish, reovim_arena_mem_free, xcalloc, xfree, xmalloc,
    },
    decoration::ApiString,
    event::{loop_state as lp, multiqueue as q, runtime, watchers},
    garray::array_host,
    grid::tui::{ugrid_free, ugrid_init},
    highlight::HlAttrs,
    input::tui::stream::{tinput_destroy, tinput_start, tinput_stop},
    maps::reovim_set_destroy,
    storage::updates::Vector,
    ui_client::{reovim_ui_client_attach, reovim_ui_client_detach},
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub(super) struct Life {
    pub(super) loop_: usize,
    pub(super) winch_handle: usize,
    pub(super) startup_delay_timer: usize,
    pub(super) attrs: usize,
    pub(super) input: usize,
    pub(super) tk_ti_hook_fn: usize,
    pub(super) input_loop: usize,
    pub(super) did_eof: usize,
    pub(super) in_fd: usize,
    pub(super) grid: usize,
    pub(super) term: usize,
    pub(super) ti: usize,
    pub(super) rgb: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) is_starting: usize,
    pub(super) stopped: usize,
    pub(super) url: usize,
    pub(super) invalid_regions: usize,
    pub(super) urlbuf: usize,
    pub(super) output_handle: usize,
    pub(super) write_loop: usize,
    pub(super) ti_arena: usize,
    pub(super) enable_focus_reporting: usize,
    pub(super) disable_focus_reporting: usize,
    pub(super) cursor_has_color: usize,
    pub(super) mouse_enabled_save: usize,
    pub(super) size: usize,
    pub(super) ti_size: usize,
    pub(super) exit_attribute_mode: i32,
    pub(super) cursor_normal: i32,
    pub(super) reset_cursor_style: i32,
    pub(super) keypad_local: i32,
    pub(super) reset_cursor_color: i32,
    pub(super) exit_ca_mode: i32,
    pub(super) winch: i32,
    pub(super) stop: i32,
    pub(super) start: unsafe extern "C" fn(Tui),
}
#[cfg(unix)]
use crate::ffi::libc_ext::kill;
use crate::ffi::libuv::uv_tty_reset_mode;
use crate::input::tui::stream::controller::tinput_init;
use crate::{
    event::{
        rpc_channel::retired::reovim_rpc_channel_host,
        stream::entry_stream_set_blocking as stream_set_blocking,
    },
    ui_client::retired::reovim_ui_client_host,
};
pub(crate) unsafe extern "C" fn reovim_tui_start(
    tui_p: *mut Tui,
    width: *mut i32,
    height: *mut i32,
    term: *mut *mut u8,
    rgb: *mut bool,
) {
    unsafe {
        let h = super::retired::life_host();
        let uv = runtime::native_host();
        let tui = xcalloc(1, h.size);
        let loop_ = reovim_rpc_channel_host.main_loop();
        write(tui, h.is_starting, true);
        write(tui, h.loop_, loop_);
        write(tui, h.url, -1i32);
        let sig = tui.byte_add(h.winch_handle);
        watchers::reovim_event_signal_signal_watcher_init(loop_, sig, tui, uv);
        watchers::reovim_event_signal_signal_watcher_start(sig, winch_cb, h.winch, uv);
        let attrs = tui.byte_add(h.attrs).cast::<Vector<HlAttrs>>();
        (*attrs).capacity = 8;
        (*attrs).size = 1;
        (*attrs).items = xmalloc(8 * size_of::<HlAttrs>()).cast();
        (*attrs).items.write(HlAttrs {
            rgb_ae_attr: 0,
            cterm_ae_attr: 0,
            rgb_fg_color: -1,
            rgb_bg_color: -1,
            rgb_sp_color: -1,
            cterm_fg_color: 0,
            cterm_bg_color: 0,
            hl_blend: -1,
            url: -1,
        });
        write(
            tui,
            h.tk_ti_hook_fn,
            device::reovim_tui_tk_ti_getstr
                as unsafe extern "C" fn(*const u8, *const u8, Tui) -> *const u8,
        );
        ugrid_init(tui.byte_add(h.grid).cast());
        reovim_tui_terminal_start(tui);
        let timer = tui.byte_add(h.startup_delay_timer);
        runtime::uv_timer_init(loop_.byte_add(runtime::LOOP_UV), timer);
        write(timer, runtime::HANDLE_DATA, tui);
        runtime::uv_timer_start(timer, reovim_tui_after_startup_cb, 100, 0);
        *tui_p = tui;
        lp::reovim_event_loop_loop_poll_events(loop_, 1, uv);
        *width = read(tui, h.width);
        *height = read(tui, h.height);
        *term = read(tui, h.term);
        *rgb = read(tui, h.rgb);
    }
}
unsafe extern "C" fn winch_cb(_: Tui, _: i32, tui: Tui) {
    unsafe {
        device::reovim_tui_sigwinch_cb(tui);
    }
}
unsafe extern "C" fn reovim_tui_terminal_start(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        write(tui, super::retired::modes().attr, -1i32);
        (h.start)(tui);
        let input = tui.byte_add(h.input);
        if read::<Tui>(tui, h.input_loop).is_null() {
            tinput_init(
                input,
                reovim_rpc_channel_host.main_loop(),
                tui.byte_add(h.ti),
            );
        }
        device::reovim_tui_guess_size(tui);
        tinput_start(input);
    }
}
unsafe extern "C" fn reovim_tui_after_startup_cb(timer: Tui) {
    unsafe {
        reovim_tui_terminal_after_startup(read(timer, runtime::HANDLE_DATA));
    }
}
unsafe extern "C" fn reovim_tui_terminal_after_startup(tui: Tui) {
    unsafe {
        output::reovim_tui_out_len(
            tui,
            read(tui, super::retired::life_host().enable_focus_reporting),
        );
        output::reovim_tui_flush_buf(tui);
    }
}
unsafe extern "C" fn reovim_tui_terminfo_disable(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        let m = super::retired::modes();
        if read::<bool>(tui, m.theme) {
            reovim_tui_set_term_mode(tui, 2031, false);
        }
        style::reovim_tui_mode_change(tui, 0);
        reovim_tui_mouse_off(tui);
        for cap in [
            h.exit_attribute_mode,
            h.cursor_normal,
            h.reset_cursor_style,
            h.keypad_local,
        ] {
            ti(tui, cap);
        }
        reovim_tui_reset_key_encoding(tui);
        if read::<bool>(tui, m.resize) {
            reovim_tui_set_term_mode(tui, 2048, false);
        }
        if read::<bool>(tui, m.grapheme) {
            reovim_tui_set_term_mode(tui, 2027, false);
        }
        style::reovim_tui_set_title(
            tui,
            ApiString {
                data: ptr::null_mut(),
                size: 0,
            },
        );
        if read::<bool>(tui, h.cursor_has_color) {
            ti(tui, h.reset_cursor_color);
        }
        reovim_tui_set_term_mode(tui, 2004, false);
        output::reovim_tui_out_len(tui, read(tui, h.disable_focus_reporting));
        out(tui, b"\x1b[c");
        output::reovim_tui_flush_buf(tui);
    }
}
unsafe extern "C" fn reovim_tui_terminfo_stop(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        let a = allocation::host();
        let exit_status =
            &mut *(&raw mut crate::startup::globals_retired::ui_client_exit_status).cast::<i32>();
        let error_exit =
            *(&raw const crate::startup::globals_retired::ui_client_error_exit).cast::<i32>();
        if *exit_status == 0 && error_exit > 0 {
            *exit_status = error_exit;
        }
        if *exit_status == error_exit.max(0) {
            render::reovim_tui_cursor_goto(tui, read::<i32>(tui, h.height) - 1, 0);
            ti(tui, h.exit_ca_mode);
        }
        output::reovim_tui_flush_buf(tui);
        uv_tty_reset_mode();
        runtime::uv_close(tui.byte_add(h.output_handle), None);
        let loop_ = tui.byte_add(h.write_loop);
        runtime::uv_run(loop_, runtime::RUN_DEFAULT);
        if runtime::uv_loop_close(loop_) != 0 {
            std::process::abort();
        }
        reovim_arena_mem_free(
            reovim_arena_finish(tui.byte_add(h.ti_arena).cast::<Arena>(), a),
            a,
        );
        ptr::write_bytes(tui.byte_add(h.ti).cast::<u8>(), 0, h.ti_size);
        write(tui, h.term, ptr::null_mut::<u8>());
    }
}
unsafe extern "C" fn reovim_tui_terminal_stop(tui: Tui) {
    unsafe {
        tinput_stop(tui.byte_add(super::retired::life_host().input));
        reovim_tui_terminfo_stop(tui);
    }
}
unsafe extern "C" fn reovim_tui_stop_cb(tui: Tui) {
    unsafe {
        write(tui, super::retired::life_host().stopped, true);
    }
}
pub(crate) unsafe extern "C" fn reovim_tui_stop(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        let uv = runtime::native_host();
        if runtime::uv_is_closing(tui.byte_add(h.output_handle)) != 0 {
            crate::logging::log_cstr(
                4,
                ptr::null(),
                c"tui_stop",
                line!(),
                true,
                c"TUI already stopped (race?)",
            );
            write(tui, h.stopped, true);
            return;
        }
        write(
            tui,
            super::retired::modes().primary_cb,
            Some(reovim_tui_stop_cb as unsafe extern "C" fn(Tui)),
        );
        reovim_tui_terminfo_disable(tui);
        let loop_: Tui = read(tui, h.loop_);
        let mut remaining = 1000i64;
        let mut before = crate::os_time::reovim_os_hrtime();
        while !read::<bool>(tui, h.stopped) && !read::<bool>(tui, h.did_eof) {
            let events = read::<*mut q::Queue>(loop_, runtime::LOOP_EVENTS);
            if !events.is_null()
                && !q::reovim_multiqueue_empty(events, runtime::runtime_hf::allocation())
            {
                q::reovim_multiqueue_process_events(events, runtime::runtime_hf::allocation());
            } else {
                lp::reovim_event_loop_loop_poll_events(loop_, remaining, uv);
            }
            let now = crate::os_time::reovim_os_hrtime();
            remaining -= ((now - before) / 1_000_000) as i64;
            before = now;
            if remaining <= 0 {
                break;
            }
        }
        if !read::<bool>(tui, h.stopped) && !read::<bool>(tui, h.did_eof) {
            crate::logging::log_cstr(
                3,
                ptr::null(),
                c"tui_stop",
                line!(),
                true,
                c"TUI: timed out waiting for DA1 response",
            );
        }
        write(tui, h.stopped, true);
        reovim_tui_terminal_stop(tui);
        stream_set_blocking(read(tui, h.in_fd), true);
        tinput_destroy(tui.byte_add(h.input));
        let sig = tui.byte_add(h.winch_handle);
        watchers::reovim_event_signal_signal_watcher_stop(sig, uv);
        watchers::reovim_event_signal_signal_watcher_close(sig, None, uv);
        runtime::uv_close(tui.byte_add(h.startup_delay_timer), None);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_suspend(tui: Tui) {
    unsafe {
        if super::retired::life_host().stop != 0 {
            reovim_ui_client_detach(&raw const reovim_ui_client_host);
            write(
                tui,
                super::retired::life_host().mouse_enabled_save,
                read::<bool>(tui, super::retired::modes().mouse),
            );
            write(
                tui,
                super::retired::modes().primary_cb,
                Some(reovim_tui_suspend_cb as unsafe extern "C" fn(Tui)),
            );
            reovim_tui_terminfo_disable(tui);
        }
    }
}
unsafe extern "C" fn reovim_tui_suspend_cb(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        reovim_tui_terminal_stop(tui);
        stream_set_blocking(read(tui, h.in_fd), true);
        #[cfg(unix)]
        kill(0, h.stop);
        reovim_tui_terminal_start(tui);
        reovim_tui_terminal_after_startup(tui);
        if read::<bool>(tui, h.mouse_enabled_save) {
            reovim_tui_mouse_on(tui);
        }
        stream_set_blocking(read(tui, h.in_fd), false);
        reovim_ui_client_attach(
            read(tui, h.width),
            read(tui, h.height),
            read(tui, h.term),
            read(tui, h.rgb),
            &raw const reovim_ui_client_host,
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_tui_free_all_mem(tui: Tui) {
    unsafe {
        let h = super::retired::life_host();
        ugrid_free(tui.byte_add(h.grid).cast());
        xfree(
            (*tui.byte_add(h.invalid_regions).cast::<Vector<u8>>())
                .items
                .cast(),
        );
        let urls = super::retired::urls();
        for i in 0..(*urls).hash.keys as usize {
            xfree(*(*urls).keys.cast::<*mut c_void>().add(i));
        }
        reovim_set_destroy(urls, array_host());
        for offset in [h.attrs, h.urlbuf] {
            xfree((*tui.byte_add(offset).cast::<Vector<u8>>()).items.cast());
        }
        xfree(tui);
    }
}
