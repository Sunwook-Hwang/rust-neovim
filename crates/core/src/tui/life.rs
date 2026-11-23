//! TUI startup, suspension, shutdown and native event-loop integration.
use super::{
    Tui, device, logmsg, out,
    output::{self, reovim_tui_terminfo_out as ti},
    read, render, reovim_tui_modes, reovim_tui_mouse_off, reovim_tui_mouse_on,
    reovim_tui_reset_key_encoding, reovim_tui_set_term_mode, style, write,
};
use crate::{
    allocation::{
        AllocationHost, Arena, reovim_arena_finish, reovim_arena_mem_free, reovim_xcalloc,
        reovim_xfree, reovim_xmalloc,
    },
    decoration::ApiString,
    event::{loop_state as lp, multiqueue as q, rpc_channel, runtime, watchers},
    garray::ArrayHost,
    grid::tui::{ugrid_free, ugrid_init},
    highlight::HlAttrs,
    maps::{Set, reovim_set_destroy},
    storage::updates::Vector,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Life {
    loop_: usize,
    winch_handle: usize,
    startup_delay_timer: usize,
    attrs: usize,
    input: usize,
    tk_ti_hook_fn: usize,
    input_loop: usize,
    did_eof: usize,
    in_fd: usize,
    grid: usize,
    term: usize,
    ti: usize,
    rgb: usize,
    width: usize,
    height: usize,
    is_starting: usize,
    stopped: usize,
    url: usize,
    invalid_regions: usize,
    urlbuf: usize,
    output_handle: usize,
    write_loop: usize,
    ti_arena: usize,
    enable_focus_reporting: usize,
    disable_focus_reporting: usize,
    cursor_has_color: usize,
    mouse_enabled_save: usize,
    size: usize,
    ti_size: usize,
    exit_attribute_mode: i32,
    cursor_normal: i32,
    reset_cursor_style: i32,
    keypad_local: i32,
    reset_cursor_color: i32,
    exit_ca_mode: i32,
    winch: i32,
    stop: i32,
    start: unsafe extern "C" fn(Tui),
}
unsafe extern "C" {
    static reovim_tui_life: Life;
    static reovim_rpc_channel_host: rpc_channel::Host;
    static reovim_allocation_host: AllocationHost;
    static reovim_array_host: ArrayHost;
    static reovim_tui_urls: *mut Set;
    static mut ui_client_exit_status: i32;
    static ui_client_error_exit: i32;
    fn tinput_init(input: Tui, loop_: Tui, ti: Tui);
    fn tinput_start(input: Tui);
    fn tinput_stop(input: Tui);
    fn tinput_destroy(input: Tui);
    fn stream_set_blocking(fd: i32, blocking: bool) -> i32;
    fn uv_tty_reset_mode() -> i32;
    fn ui_client_detach();
    fn ui_client_attach(width: i32, height: i32, term: *mut u8, rgb: bool);
    #[cfg(unix)]
    fn kill(pid: i32, signal: i32) -> i32;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_start(
    tui_p: *mut Tui,
    width: *mut i32,
    height: *mut i32,
    term: *mut *mut u8,
    rgb: *mut bool,
) {
    unsafe {
        let h = &reovim_tui_life;
        let a = &raw const reovim_allocation_host;
        let uv = runtime::native_host();
        let tui = reovim_xcalloc(1, h.size, a);
        let loop_ = reovim_rpc_channel_host.main_loop;
        write(tui, h.is_starting, true);
        write(tui, h.loop_, loop_);
        write(tui, h.url, -1i32);
        let sig = tui.byte_add(h.winch_handle);
        watchers::reovim_event_signal_signal_watcher_init(loop_, sig, tui, uv);
        watchers::reovim_event_signal_signal_watcher_start(sig, winch_cb, h.winch, uv);
        let attrs = tui.byte_add(h.attrs).cast::<Vector<HlAttrs>>();
        (*attrs).capacity = 8;
        (*attrs).size = 1;
        (*attrs).items = reovim_xmalloc(8 * size_of::<HlAttrs>(), a).cast();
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
        (uv.timer_init)(loop_.byte_add(uv.loop_uv), timer);
        write(timer, uv.handle_data, tui);
        (uv.timer_start)(timer, reovim_tui_after_startup_cb, 100, 0);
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_terminal_start(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
        write(tui, reovim_tui_modes.attr, -1i32);
        (h.start)(tui);
        let input = tui.byte_add(h.input);
        if read::<Tui>(tui, h.input_loop).is_null() {
            tinput_init(input, reovim_rpc_channel_host.main_loop, tui.byte_add(h.ti));
        }
        device::reovim_tui_guess_size(tui);
        tinput_start(input);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_after_startup_cb(timer: Tui) {
    unsafe {
        reovim_tui_terminal_after_startup(read(timer, runtime::native_host().handle_data));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_terminal_after_startup(tui: Tui) {
    unsafe {
        output::reovim_tui_out_len(tui, read(tui, reovim_tui_life.enable_focus_reporting));
        output::reovim_tui_flush_buf(tui);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_terminfo_disable(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
        let m = &reovim_tui_modes;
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_terminfo_stop(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
        let uv = runtime::native_host();
        let a = &raw const reovim_allocation_host;
        if ui_client_exit_status == 0 && ui_client_error_exit > 0 {
            ui_client_exit_status = ui_client_error_exit;
        }
        if ui_client_exit_status == ui_client_error_exit.max(0) {
            render::reovim_tui_cursor_goto(tui, read::<i32>(tui, h.height) - 1, 0);
            ti(tui, h.exit_ca_mode);
        }
        output::reovim_tui_flush_buf(tui);
        uv_tty_reset_mode();
        (uv.close)(tui.byte_add(h.output_handle), None);
        let loop_ = tui.byte_add(h.write_loop);
        (uv.run)(loop_, uv.run_default);
        if (uv.loop_close)(loop_) != 0 {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_terminal_stop(tui: Tui) {
    unsafe {
        tinput_stop(tui.byte_add(reovim_tui_life.input));
        reovim_tui_terminfo_stop(tui);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_stop_cb(tui: Tui) {
    unsafe {
        write(tui, reovim_tui_life.stopped, true);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_stop(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
        let uv = runtime::native_host();
        if (uv.is_closing)(tui.byte_add(h.output_handle)) != 0 {
            logmsg(
                4,
                ptr::null(),
                c"tui_stop".as_ptr().cast(),
                line!() as i32,
                true,
                c"TUI already stopped (race?)".as_ptr().cast(),
            );
            write(tui, h.stopped, true);
            return;
        }
        write(
            tui,
            reovim_tui_modes.primary_cb,
            Some(reovim_tui_stop_cb as unsafe extern "C" fn(Tui)),
        );
        reovim_tui_terminfo_disable(tui);
        let loop_: Tui = read(tui, h.loop_);
        let mut remaining = 1000i64;
        let mut before = (uv.hrtime)();
        while !read::<bool>(tui, h.stopped) && !read::<bool>(tui, h.did_eof) {
            let events = read::<*mut q::Queue>(loop_, uv.loop_events);
            if !events.is_null() && !q::reovim_multiqueue_empty(events, uv.allocation) {
                q::reovim_multiqueue_process_events(events, uv.allocation);
            } else {
                lp::reovim_event_loop_loop_poll_events(loop_, remaining, uv);
            }
            let now = (uv.hrtime)();
            remaining -= ((now - before) / 1_000_000) as i64;
            before = now;
            if remaining <= 0 {
                break;
            }
        }
        if !read::<bool>(tui, h.stopped) && !read::<bool>(tui, h.did_eof) {
            logmsg(
                3,
                ptr::null(),
                c"tui_stop".as_ptr().cast(),
                line!() as i32,
                true,
                c"TUI: timed out waiting for DA1 response".as_ptr().cast(),
            );
        }
        write(tui, h.stopped, true);
        reovim_tui_terminal_stop(tui);
        stream_set_blocking(read(tui, h.in_fd), true);
        tinput_destroy(tui.byte_add(h.input));
        let sig = tui.byte_add(h.winch_handle);
        watchers::reovim_event_signal_signal_watcher_stop(sig, uv);
        watchers::reovim_event_signal_signal_watcher_close(sig, None, uv);
        (uv.close)(tui.byte_add(h.startup_delay_timer), None);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_suspend(tui: Tui) {
    unsafe {
        if reovim_tui_life.stop != 0 {
            ui_client_detach();
            write(
                tui,
                reovim_tui_life.mouse_enabled_save,
                read::<bool>(tui, reovim_tui_modes.mouse),
            );
            write(
                tui,
                reovim_tui_modes.primary_cb,
                Some(reovim_tui_suspend_cb as unsafe extern "C" fn(Tui)),
            );
            reovim_tui_terminfo_disable(tui);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_suspend_cb(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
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
        ui_client_attach(
            read(tui, h.width),
            read(tui, h.height),
            read(tui, h.term),
            read(tui, h.rgb),
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_free_all_mem(tui: Tui) {
    unsafe {
        let h = &reovim_tui_life;
        let a = &raw const reovim_allocation_host;
        ugrid_free(tui.byte_add(h.grid).cast());
        reovim_xfree(
            (*tui.byte_add(h.invalid_regions).cast::<Vector<u8>>())
                .items
                .cast(),
            a,
        );
        let urls = reovim_tui_urls;
        for i in 0..(*urls).hash.keys as usize {
            reovim_xfree(*(*urls).keys.cast::<*mut c_void>().add(i), a);
        }
        reovim_set_destroy(urls, &raw const reovim_array_host);
        for offset in [h.attrs, h.urlbuf] {
            reovim_xfree((*tui.byte_add(offset).cast::<Vector<u8>>()).items.cast(), a);
        }
        reovim_xfree(tui, a);
    }
}
