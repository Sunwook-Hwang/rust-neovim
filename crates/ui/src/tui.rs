//! Terminal capability negotiation and DEC private modes.
mod attrs;
mod device;
mod life;
mod output;
mod profile;
mod render;
pub(crate) mod retired;
mod startup;
mod style;

pub(crate) use attrs::reovim_tui_add_url;
pub(crate) use life::{reovim_tui_free_all_mem, reovim_tui_start, reovim_tui_stop};
pub(crate) use render::events::{
    reovim_tui_grid_resize, reovim_tui_is_stopped, reovim_tui_raw_line,
};

use crate::event::loop_state::{read, write};
use core::{ffi::c_void, ptr};
use std::io::Write;

type Tui = *mut c_void;
#[repr(C)]
pub(super) struct Modes {
    pub(super) sync_mode: usize,
    pub(super) margins: usize,
    pub(super) resize_enabled: usize,
    pub(super) grapheme: usize,
    pub(super) theme: usize,
    pub(super) resize: usize,
    pub(super) attr: usize,
    pub(super) underline: usize,
    pub(super) encoding: usize,
    pub(super) primary_cb: usize,
    pub(super) mouse: usize,
    pub(super) mouse_move: usize,
    pub(super) underline_style: i32,
    pub(super) out: unsafe extern "C" fn(Tui, *const u8, usize),
    pub(super) flush: unsafe extern "C" fn(Tui),
    pub(super) set_if_empty: unsafe extern "C" fn(Tui, i32, *const u8),
}
#[cfg(unix)]
use crate::ffi::libc_ext::tcgetattr;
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
unsafe fn out(tui: Tui, bytes: &[u8]) {
    unsafe {
        (retired::modes().out)(tui, bytes.as_ptr(), bytes.len());
    }
}
unsafe fn mode_sequence(tui: Tui, mode: i32, suffix: &[u8]) {
    let mut buf = [0u8; 16];
    let mut bytes = &mut buf[..];
    write!(bytes, "\x1b[?{mode}").unwrap();
    bytes.write_all(suffix).unwrap();
    let n = 16 - bytes.len();
    unsafe {
        out(tui, &buf[..n]);
    }
}

unsafe extern "C" fn reovim_tui_request_term_mode(tui: Tui, mode: i32) {
    unsafe {
        mode_sequence(tui, mode, b"$p");
    }
}
unsafe extern "C" fn reovim_tui_set_term_mode(tui: Tui, mode: i32, set: bool) {
    unsafe {
        mode_sequence(tui, mode, if set { b"h" } else { b"l" });
    }
}
pub unsafe extern "C" fn reovim_tui_handle_term_mode(tui: Tui, mode: i32, state: i32) {
    unsafe {
        let h = retired::modes();
        let detected = matches!(state, 1..=3);
        if !matches!(state, 0..=4) {
            return;
        }
        if !*crate::startup::globals_retired::nvim_testing
            .get()
            .cast_const()
            .cast::<bool>()
        {
            let status = if detected { "detected" } else { "unavailable" };
            crate::logging::log_fmt(
                3,
                ptr::null(),
                c"tui_handle_term_mode",
                line!(),
                true,
                format_args!("TUI: terminal mode {mode} {status}, state {state}"),
            );
        }
        if !detected {
            return;
        }
        match mode {
            2026 => write(tui, h.sync_mode, true),
            69 => write(tui, h.margins, true),
            2027 | 2031 | 2048 => {
                if state == 2 {
                    reovim_tui_set_term_mode(tui, mode, true);
                    let offset = match mode {
                        2027 => h.grapheme,
                        2031 => h.theme,
                        _ => h.resize,
                    };
                    write(tui, offset, true);
                }
                if mode == 2048 {
                    write(tui, h.resize_enabled, true);
                }
            }
            _ => {}
        }
    }
}
unsafe extern "C" fn reovim_tui_query_extended_underline(tui: Tui) {
    unsafe {
        out(tui, b"\x1b[0m\x1b[4:3m\x1bP$qm\x1b\\");
        write(tui, retired::modes().attr, -1i32);
    }
}
pub unsafe extern "C" fn reovim_tui_enable_extended_underline(tui: Tui) {
    unsafe {
        let h = retired::modes();
        (h.set_if_empty)(tui, h.underline_style, c"\x1b[4:%p1%dm".as_ptr().cast());
        write(tui, h.underline, true);
    }
}
unsafe extern "C" fn reovim_tui_query_kitty_keyboard(tui: Tui) {
    unsafe {
        write(
            tui,
            retired::modes().primary_cb,
            Some(reovim_tui_set_key_encoding as unsafe extern "C" fn(Tui)),
        );
        out(tui, b"\x1b[?u\x1b[c");
    }
}
unsafe extern "C" fn reovim_tui_set_key_encoding(tui: Tui) {
    unsafe {
        match read::<i32>(tui, retired::modes().encoding) {
            1 => out(tui, b"\x1b[>3u"),
            2 => out(tui, b"\x1b[>4;2m"),
            _ => {}
        }
    }
}
unsafe extern "C" fn reovim_tui_reset_key_encoding(tui: Tui) {
    unsafe {
        match read::<i32>(tui, retired::modes().encoding) {
            1 => out(tui, b"\x1b[<u"),
            2 => out(tui, b"\x1b[>4;0m"),
            _ => {}
        }
    }
}
unsafe extern "C" fn reovim_tui_query_bg_color_noflush(tui: Tui) {
    unsafe {
        out(tui, b"\x1b]11;?\x07\x1b[5n");
    }
}
pub unsafe extern "C" fn reovim_tui_query_bg_color(tui: Tui) {
    unsafe {
        reovim_tui_query_bg_color_noflush(tui);
        (retired::modes().flush)(tui);
    }
}
pub unsafe extern "C" fn reovim_tui_mouse_on(tui: Tui) {
    unsafe {
        let h = retired::modes();
        if read::<bool>(tui, h.mouse) {
            return;
        }
        reovim_tui_set_term_mode(tui, 1002, true);
        reovim_tui_set_term_mode(tui, 1006, true);
        if read::<bool>(tui, h.mouse_move) {
            reovim_tui_set_term_mode(tui, 1003, true);
        }
        write(tui, h.mouse, true);
    }
}
pub unsafe extern "C" fn reovim_tui_mouse_off(tui: Tui) {
    unsafe {
        let h = retired::modes();
        if !read::<bool>(tui, h.mouse) {
            return;
        }
        if read::<bool>(tui, h.mouse_move) {
            reovim_tui_set_term_mode(tui, 1003, false);
        }
        reovim_tui_set_term_mode(tui, 1002, false);
        reovim_tui_set_term_mode(tui, 1006, false);
        write(tui, h.mouse, false);
    }
}

pub(crate) use life::handle_tui_startup_timeout;
