//! Query terminal dimensions and adapt the libtermkey driver to the terminal device.
use super::{Tui, read, render::events::reovim_tui_set_size};
use core::{ffi::CStr, ptr};
use std::sync::OnceLock;

#[repr(C)]
pub(super) struct Device {
    pub(super) tty: usize,
    pub(super) out_isatty: usize,
    pub(super) rows: usize,
    pub(super) columns: usize,
    pub(super) stopped: usize,
    pub(super) resize_enabled: usize,
    pub(super) default_rows: i32,
    pub(super) default_columns: i32,
    pub(super) debug: bool,
}
unsafe extern "C" {
    fn uv_tty_get_winsize(handle: Tui, width: *mut i32, height: *mut i32) -> i32;
    fn sscanf(input: *const u8, fmt: *const u8, ...) -> i32;
}
unsafe fn dimension(name: &CStr) -> Option<i32> {
    unsafe {
        let text = crate::environment::reovim_os_getenv_noalloc(name.as_ptr().cast());
        if text.is_null() {
            return None;
        }
        let (mut value, mut consumed) = (0i32, 0i32);
        let found = sscanf(
            text,
            c"%d%n".as_ptr().cast(),
            &mut value as *mut i32,
            &mut consumed as *mut i32,
        );
        (found == 1 && consumed != 0).then_some(value)
    }
}
pub(super) unsafe extern "C" fn reovim_tui_guess_size(tui: Tui) {
    unsafe {
        let h = super::retired::device_host();
        let (mut w, mut r) = (0, 0);
        if !read::<bool>(tui, h.out_isatty)
            || uv_tty_get_winsize(tui.byte_add(h.tty), &mut w, &mut r) != 0
        {
            (r, w) = if let Some(pair) =
                dimension(c"LINES").and_then(|r| dimension(c"COLUMNS").map(|w| (r, w)))
            {
                pair
            } else {
                (read(tui, h.rows), read(tui, h.columns))
            };
        }
        if w <= 0 || r <= 0 {
            w = h.default_columns;
            r = h.default_rows;
        }
        reovim_tui_set_size(tui, w, r);
    }
}
pub(super) unsafe extern "C" fn reovim_tui_sigwinch_cb(tui: Tui) {
    unsafe {
        let h = super::retired::device_host();
        if !read::<bool>(tui, h.stopped) && !read::<bool>(tui, h.resize_enabled) {
            reovim_tui_guess_size(tui);
        }
    }
}
unsafe fn tui_get_stty_erase(input: Tui) -> [u8; 2] {
    unsafe {
        let c = super::retired::read_erase(input);
        let bytes = [c.max(0) as u8, 0];
        if c >= 0 && super::retired::device_host().debug && cfg!(unix) {
            crate::logging::log_fmt(
                1,
                ptr::null(),
                c"tui_get_stty_erase",
                line!(),
                true,
                format_args!(
                    "stty/termios:erase={}",
                    crate::logging::cstr_lossy(bytes.as_ptr()),
                ),
            );
        }
        bytes
    }
}
pub(super) unsafe extern "C" fn reovim_tui_tk_ti_getstr(
    name: *const u8,
    value: *const u8,
    input: Tui,
) -> *const u8 {
    static ERASE: OnceLock<[u8; 2]> = OnceLock::new();
    unsafe {
        let erase = ERASE.get_or_init(|| tui_get_stty_erase(input));
        let name = CStr::from_ptr(name.cast()).to_bytes();
        let prefix = match name {
            b"key_backspace" => "libtermkey:kbs=",
            b"key_dc" => "libtermkey:kdch1=",
            b"key_mouse" => "libtermkey:kmous=",
            _ => return value,
        };
        if super::retired::device_host().debug {
            crate::logging::log_fmt(
                1,
                ptr::null(),
                c"tui_tk_ti_getstr",
                line!(),
                true,
                format_args!("{prefix}{}", crate::logging::cstr_lossy(value)),
            );
        }
        match name {
            b"key_backspace" if erase[0] != 0 => erase.as_ptr(),
            b"key_dc"
                if !value.is_null()
                    && value.addr() != usize::MAX
                    && CStr::from_ptr(erase.as_ptr().cast()) == CStr::from_ptr(value.cast()) =>
            {
                if erase[0] == 127 {
                    c"\x08".as_ptr().cast()
                } else {
                    c"\x7f".as_ptr().cast()
                }
            }
            b"key_mouse" => ptr::null(),
            _ => value,
        }
    }
}
