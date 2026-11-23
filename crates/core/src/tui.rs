//! Terminal capability negotiation and DEC private modes.
mod attrs;
mod device;
mod life;
mod output;
mod profile;
mod render;
mod startup;
mod style;

use crate::event::loop_state::{read, write};
use core::{ffi::c_void, ptr};
use std::io::Write;

type Tui = *mut c_void;
#[repr(C)]
struct Modes {
    sync_mode: usize,
    margins: usize,
    resize_enabled: usize,
    grapheme: usize,
    theme: usize,
    resize: usize,
    attr: usize,
    underline: usize,
    encoding: usize,
    primary_cb: usize,
    mouse: usize,
    mouse_move: usize,
    underline_style: i32,
    out: unsafe extern "C" fn(Tui, *const u8, usize),
    flush: unsafe extern "C" fn(Tui),
    set_if_empty: unsafe extern "C" fn(Tui, i32, *const u8),
}
unsafe extern "C" {
    static reovim_tui_modes: Modes;
    static nvim_testing: bool;
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        format: *const u8,
        ...
    ) -> bool;
}
unsafe fn out(tui: Tui, bytes: &[u8]) {
    unsafe {
        (reovim_tui_modes.out)(tui, bytes.as_ptr(), bytes.len());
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_request_term_mode(tui: Tui, mode: i32) {
    unsafe {
        mode_sequence(tui, mode, b"$p");
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_set_term_mode(tui: Tui, mode: i32, set: bool) {
    unsafe {
        mode_sequence(tui, mode, if set { b"h" } else { b"l" });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_handle_term_mode(tui: Tui, mode: i32, state: i32) {
    unsafe {
        let h = &reovim_tui_modes;
        let detected = matches!(state, 1..=3);
        if !matches!(state, 0..=4) {
            return;
        }
        if !nvim_testing {
            let fmt = if detected {
                c"TUI: terminal mode %d detected, state %d"
            } else {
                c"TUI: terminal mode %d unavailable, state %d"
            };
            logmsg(
                3,
                ptr::null(),
                c"tui_handle_term_mode".as_ptr().cast(),
                line!() as i32,
                true,
                fmt.as_ptr().cast(),
                mode,
                state,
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_query_extended_underline(tui: Tui) {
    unsafe {
        out(tui, b"\x1b[0m\x1b[4:3m\x1bP$qm\x1b\\");
        write(tui, reovim_tui_modes.attr, -1i32);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_enable_extended_underline(tui: Tui) {
    unsafe {
        let h = &reovim_tui_modes;
        (h.set_if_empty)(tui, h.underline_style, c"\x1b[4:%p1%dm".as_ptr().cast());
        write(tui, h.underline, true);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_query_kitty_keyboard(tui: Tui) {
    unsafe {
        write(
            tui,
            reovim_tui_modes.primary_cb,
            Some(reovim_tui_set_key_encoding as unsafe extern "C" fn(Tui)),
        );
        out(tui, b"\x1b[?u\x1b[c");
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_set_key_encoding(tui: Tui) {
    unsafe {
        match read::<i32>(tui, reovim_tui_modes.encoding) {
            1 => out(tui, b"\x1b[>3u"),
            2 => out(tui, b"\x1b[>4;2m"),
            _ => {}
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_reset_key_encoding(tui: Tui) {
    unsafe {
        match read::<i32>(tui, reovim_tui_modes.encoding) {
            1 => out(tui, b"\x1b[<u"),
            2 => out(tui, b"\x1b[>4;0m"),
            _ => {}
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_query_bg_color_noflush(tui: Tui) {
    unsafe {
        out(tui, b"\x1b]11;?\x07\x1b[5n");
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_query_bg_color(tui: Tui) {
    unsafe {
        reovim_tui_query_bg_color_noflush(tui);
        (reovim_tui_modes.flush)(tui);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_mouse_on(tui: Tui) {
    unsafe {
        let h = &reovim_tui_modes;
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_mouse_off(tui: Tui) {
    unsafe {
        let h = &reovim_tui_modes;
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
