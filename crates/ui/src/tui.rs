//! Terminal capability negotiation and DEC private modes.
mod attrs;
mod device;
mod life;
mod output;
mod profile;
mod render;
pub(crate) mod retired;
mod startup;
mod state;
mod style;
mod tty;

pub(crate) use attrs::add_url;
pub(crate) use life::{Started, free_all_mem, handle_tui_startup_timeout, start, stop};
pub(crate) use state::{Tui, from_callback, with_active};
pub(crate) use style::chdir;

use crate::{runtime_rs::uv::error::UvError, terminfo::entries::Cap};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::borrow::Cow;

/// `&p_ttimeout`
const P_TTIMEOUT: *const i32 = crate::startup::globals_retired::p_ttimeout
    .get()
    .cast_const()
    .cast();
/// `&p_ttm`
const P_TTM: *const i64 = crate::startup::globals_retired::p_ttm
    .get()
    .cast_const()
    .cast();

#[track_caller]
fn log(level: i32, func: &CStr, message: core::fmt::Arguments<'_>) {
    let line = core::panic::Location::caller().line();
    // SAFETY: a null context is allowed; the other arguments are safe references.
    unsafe {
        crate::logging::log_fmt(level, ptr::null(), func, line, true, message);
    }
}

fn uv_message(code: i32) -> Cow<'static, str> {
    // SAFETY: libuv's error messages are static NUL-terminated strings.
    unsafe { CStr::from_ptr(UvError(code).message_ptr().cast()) }.to_string_lossy()
}

/// The value of environment variable `name`, unless unset or empty.
fn env(name: &str) -> Option<Vec<u8>> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(std::ffi::OsString::into_encoded_bytes)
}

impl Tui {
    fn request_term_mode(&mut self, mode: i32) {
        self.out_fmt(format_args!("\x1b[?{mode}$p"));
    }
    fn set_term_mode(&mut self, mode: i32, set: bool) {
        self.out_fmt(format_args!("\x1b[?{mode}{}", if set { 'h' } else { 'l' }));
    }

    pub(crate) fn handle_term_mode(&mut self, mode: i32, state: i32) {
        if !matches!(state, 0..=4) {
            return;
        }
        let detected = matches!(state, 1..=3);
        if !reovim_base::editor_globals::nvim_testing() {
            let status = if detected { "detected" } else { "unavailable" };
            log(
                3,
                c"tui_handle_term_mode",
                format_args!("TUI: terminal mode {mode} {status}, state {state}"),
            );
        }
        if !detected {
            return;
        }
        match mode {
            2026 => self.has_sync_mode = true,
            69 => self.has_left_and_right_margin_mode = true,
            2027 | 2031 | 2048 => {
                if state == 2 {
                    self.set_term_mode(mode, true);
                    match mode {
                        2027 => self.mode_grapheme_clusters = true,
                        2031 => self.mode_theme_updates = true,
                        _ => self.mode_resize_events = true,
                    }
                }
                if mode == 2048 {
                    self.resize_events_enabled = true;
                }
            }
            _ => {}
        }
    }

    fn query_extended_underline(&mut self) {
        self.out(b"\x1b[0m\x1b[4:3m\x1bP$qm\x1b\\");
        self.print_attr_id = -1;
    }
    pub(crate) fn enable_extended_underline(&mut self) {
        self.ti
            .set_if_missing(Cap::SetUnderlineStyle, c"\x1b[4:%p1%dm");
        self.can_set_underline_color = true;
    }

    fn query_kitty_keyboard(&mut self) {
        self.input.primary_device_attr_cb = Some(set_key_encoding_cb);
        self.out(b"\x1b[?u\x1b[c");
    }
    fn set_key_encoding(&mut self) {
        match self.input.key_encoding {
            1 => self.out(b"\x1b[>3u"),
            2 => self.out(b"\x1b[>4;2m"),
            _ => {}
        }
    }
    fn reset_key_encoding(&mut self) {
        match self.input.key_encoding {
            1 => self.out(b"\x1b[<u"),
            2 => self.out(b"\x1b[>4;0m"),
            _ => {}
        }
    }

    fn query_bg_color_noflush(&mut self) {
        self.out(b"\x1b]11;?\x07\x1b[5n");
    }
    pub(crate) fn query_bg_color(&mut self) {
        self.query_bg_color_noflush();
        self.flush_buf();
    }

    pub(crate) fn mouse_on(&mut self) {
        if self.mouse_enabled {
            return;
        }
        self.set_term_mode(1002, true);
        self.set_term_mode(1006, true);
        if self.mouse_move_enabled {
            self.set_term_mode(1003, true);
        }
        self.mouse_enabled = true;
    }
    pub(crate) fn mouse_off(&mut self) {
        if !self.mouse_enabled {
            return;
        }
        if self.mouse_move_enabled {
            self.set_term_mode(1003, false);
        }
        self.set_term_mode(1002, false);
        self.set_term_mode(1006, false);
        self.mouse_enabled = false;
    }
}

unsafe extern "C" fn set_key_encoding_cb(tui: *mut c_void) {
    // SAFETY: the input stream passes its `tui_data`, from the event loop.
    unsafe { from_callback(tui) }.set_key_encoding();
}
