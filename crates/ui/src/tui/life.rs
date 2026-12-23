//! TUI startup, suspension, shutdown and native event-loop integration.
use super::{
    Tui, device, from_callback, log,
    state::{activate, deactivate, with_active},
};
use crate::{
    event::{loop_state as lp, multiqueue as q, runtime, watchers},
    input::tui::stream::{controller::tinput_init, tinput_destroy, tinput_start, tinput_stop},
    runtime_rs::uv::legacy,
    terminfo::entries::{Cap, TermCaps},
    ui_client::{reovim_ui_client_attach, reovim_ui_client_detach},
};
use core::{ffi::c_void, ptr, time::Duration};
use reovim_base::editor_globals as globals;
use std::{ffi::CString, time::Instant};

#[cfg(unix)]
use crate::ffi::libc_ext::kill;

#[cfg(unix)]
const SIGWINCH: i32 = 28;
#[cfg(windows)]
const SIGWINCH: i32 = 0;

#[cfg(target_os = "macos")]
const SIGSTOP: i32 = 17;
#[cfg(all(unix, not(target_os = "macos")))]
const SIGSTOP: i32 = 19;

/// What the UI client needs to attach: the terminal's size, name and color depth.
pub(crate) struct Started {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) term: CString,
    pub(crate) rgb: bool,
}

fn main_loop() -> *mut c_void {
    crate::startup::globals_retired::main_loop.get().cast()
}

/// Create the TUI, take over the terminal and wait for its first event.
pub(crate) fn start() -> Started {
    let loop_ = main_loop();
    let data = activate(Tui::new(loop_));
    // SAFETY: `main_loop` is initialized before the UI client runs. The handles live in the box
    // `activate` leaked, at a stable address, until `free_all_mem`.
    unsafe {
        let tui = from_callback(data.cast());
        let signal = (&raw mut tui.winch_handle).cast();
        watchers::reovim_event_signal_signal_watcher_init(loop_, signal, data.cast());
        watchers::reovim_event_signal_signal_watcher_start(signal, winch_cb, SIGWINCH);
        tui.input.tk_ti_hook_fn = Some(device::tk_ti_getstr);
        tui.input.tui_data = data.cast();
        tui.terminal_start();
        let timer = (&raw mut tui.startup_delay_timer).cast();
        legacy::init_timer(legacy::raw_loop(loop_), timer);
        legacy::set_handle_data(timer, data.cast());
        legacy::start_timer(timer, legacy::tui_startup_timeout, 100, 0);
        lp::reovim_event_loop_loop_poll_events(loop_, 1);
        from_callback(data.cast()).started()
    }
}

/// Shut the TUI down once the terminal has answered every outstanding query.
pub(crate) fn stop() {
    if with_active(Tui::begin_stop) != Some(true) {
        return;
    }
    let loop_ = main_loop();
    let deadline = Instant::now() + Duration::from_secs(1);
    let done = || with_active(|tui| tui.stopped || tui.input.did_eof()).unwrap_or(true);
    while !done() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            log(
                3,
                c"tui_stop",
                format_args!("TUI: timed out waiting for DA1 response"),
            );
            break;
        }
        // SAFETY: `main_loop` outlives the TUI, and no borrow of the TUI is live here.
        unsafe {
            let events = *loop_.byte_add(runtime::LOOP_EVENTS).cast::<*mut q::Queue>();
            if !events.is_null() && !q::reovim_multiqueue_empty(events) {
                q::reovim_multiqueue_process_events(events);
            } else {
                // Round up: a zero timeout would spin until the deadline.
                let ms = remaining.as_millis() as i64 + 1;
                lp::reovim_event_loop_loop_poll_events(loop_, ms);
            }
        }
    }
    with_active(Tui::finish_stop);
}

pub(crate) fn free_all_mem() {
    super::attrs::clear_urls();
    drop(deactivate());
}

impl Tui {
    fn started(&self) -> Started {
        Started {
            width: self.width,
            height: self.height,
            term: self.term.clone(),
            rgb: self.rgb,
        }
    }

    fn input_ptr(&mut self) -> *mut c_void {
        (&raw mut self.input).cast()
    }

    fn terminal_start(&mut self) {
        self.print_attr_id = -1;
        self.terminfo_start();
        let input = self.input_ptr();
        // SAFETY: `input` and `ti` stay at these addresses until `tinput_destroy`.
        unsafe {
            if self.input.loop_.is_null() {
                let ti = ptr::from_ref(self.ti.entry()).cast_mut().cast();
                tinput_init(input, main_loop(), ti);
            }
            self.guess_size();
            tinput_start(input);
        }
    }

    fn terminal_after_startup(&mut self) {
        self.out(self.enable_focus_reporting);
        self.flush_buf();
    }

    fn terminfo_disable(&mut self) {
        if self.mode_theme_updates {
            self.set_term_mode(2031, false);
        }
        self.mode_change(0);
        self.mouse_off();
        for cap in [
            Cap::ExitAttributeMode,
            Cap::CursorNormal,
            Cap::ResetCursorStyle,
            Cap::KeypadLocal,
        ] {
            self.terminfo_out(cap);
        }
        self.reset_key_encoding();
        if self.mode_resize_events {
            self.set_term_mode(2048, false);
        }
        if self.mode_grapheme_clusters {
            self.set_term_mode(2027, false);
        }
        self.set_title(b"");
        if self.cursor_has_color {
            self.terminfo_out(Cap::ResetCursorColor);
        }
        self.set_term_mode(2004, false);
        self.out(self.disable_focus_reporting);
        self.out(b"\x1b[c");
        self.flush_buf();
    }

    fn terminal_stop(&mut self) {
        // SAFETY: `tinput_start` ran on this input.
        unsafe { tinput_stop(self.input_ptr()) };
        let error_exit = globals::ui_client_error_exit().max(0);
        if globals::ui_client_exit_status() == 0 {
            // The server announced its exit code; this process exits with it.
            globals::set_ui_client_exit_status(error_exit);
        }
        if globals::ui_client_exit_status() == error_exit {
            self.cursor_goto(self.height - 1, 0);
            self.terminfo_out(Cap::ExitCaMode);
        }
        self.flush_buf();
        legacy::reset_tty_mode();
        self.tty.close();
        self.ti = TermCaps::new();
    }

    /// Ask the terminal for a last response. `false` when the TUI has already stopped.
    fn begin_stop(&mut self) -> bool {
        if self.tty.is_closing() {
            log(4, c"tui_stop", format_args!("TUI already stopped (race?)"));
            self.stopped = true;
            return false;
        }
        self.input.primary_device_attr_cb = Some(stop_cb);
        self.terminfo_disable();
        true
    }

    fn finish_stop(&mut self) {
        self.stopped = true;
        self.terminal_stop();
        self.input.set_blocking(true);
        let signal = (&raw mut self.winch_handle).cast();
        // SAFETY: `start` initialized the input and both handles, and this runs once.
        unsafe {
            tinput_destroy(self.input_ptr());
            watchers::reovim_event_signal_signal_watcher_stop(signal);
            watchers::reovim_event_signal_signal_watcher_close(signal, None);
            legacy::close_handle((&raw mut self.startup_delay_timer).cast(), None);
        }
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped
    }

    pub(crate) fn suspend(&mut self) {
        if cfg!(unix) {
            reovim_ui_client_detach();
            self.mouse_enabled_save = self.mouse_enabled;
            self.input.primary_device_attr_cb = Some(suspend_cb);
            self.terminfo_disable();
        }
    }

    fn stop_and_resume(&mut self) {
        self.terminal_stop();
        self.input.set_blocking(true);
        #[cfg(unix)]
        // SAFETY: a plain signal to this process group; execution continues here on SIGCONT.
        unsafe {
            kill(0, SIGSTOP);
        }
        self.terminal_start();
        self.terminal_after_startup();
        if self.mouse_enabled_save {
            self.mouse_on();
        }
        self.input.set_blocking(false);
        let Started {
            width,
            height,
            term,
            rgb,
        } = self.started();
        // SAFETY: `term` lives through the call, which copies it into the request.
        unsafe { reovim_ui_client_attach(width, height, term.as_ptr().cast(), rgb) };
    }
}

unsafe extern "C" fn winch_cb(_: *mut c_void, _: i32, data: *mut c_void) {
    // SAFETY: the watcher's data is the TUI that owns it, and signals arrive from the event loop.
    unsafe { from_callback(data) }.sigwinch();
}
pub(crate) unsafe fn handle_tui_startup_timeout(timer: *mut c_void) {
    // SAFETY: `start` set the timer's data to the TUI that owns it.
    unsafe { from_callback(legacy::handle_data(timer)) }.terminal_after_startup();
}
unsafe extern "C" fn stop_cb(data: *mut c_void) {
    // SAFETY: the input stream passes its `tui_data`, from the event loop.
    unsafe { from_callback(data) }.stopped = true;
}
unsafe extern "C" fn suspend_cb(data: *mut c_void) {
    // SAFETY: the input stream passes its `tui_data`, from the event loop.
    unsafe { from_callback(data) }.stop_and_resume();
}
