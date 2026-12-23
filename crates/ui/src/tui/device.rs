//! Query terminal dimensions and adapt the libtermkey driver to the terminal device.
use super::{Tui, env, retired::TermInput};
use crate::ui_client::reovim_ui_client_set_size;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::sync::OnceLock;

const DEFAULT_SIZE: (i32, i32) = (80, 24);

fn dimension(name: &str) -> Option<i32> {
    crate::api::command::parse_c_decimal_opt(&env(name)?)
}

impl Tui {
    pub(super) fn guess_size(&mut self) {
        let tty_size = if self.tty.is_tty() {
            self.tty.size()
        } else {
            None
        };
        let (width, height) = tty_size
            .or_else(|| {
                let rows = dimension("LINES")?;
                Some((dimension("COLUMNS")?, rows))
            })
            .unwrap_or_else(|| {
                let (lines, columns) = self.ti.size();
                (columns, lines)
            });
        let (width, height) = if width <= 0 || height <= 0 {
            DEFAULT_SIZE
        } else {
            (width, height)
        };
        self.set_size(width, height);
    }

    pub(crate) fn set_size(&mut self, width: i32, height: i32) {
        self.pending_resize_events = self.pending_resize_events.wrapping_add(1);
        self.width = width;
        self.height = height;
        reovim_ui_client_set_size(width, height);
    }

    pub(super) fn sigwinch(&mut self) {
        if !self.stopped && !self.resize_events_enabled {
            self.guess_size();
        }
    }
}

/// libtermkey's terminfo string hook: correct the keys terminals commonly misreport.
pub(super) unsafe extern "C" fn tk_ti_getstr(
    name: *const u8,
    value: *const u8,
    input: *mut c_void,
) -> *const u8 {
    static ERASE: OnceLock<[u8; 2]> = OnceLock::new();
    // SAFETY: libtermkey passes a NUL-terminated `name`, a `value` that is null, -1 or
    // NUL-terminated, and the `TermInput` the hook was installed with.
    let (name, text, erase) = unsafe {
        let has_text = !value.is_null() && value.addr() != usize::MAX;
        (
            CStr::from_ptr(name.cast()).to_bytes(),
            has_text.then(|| CStr::from_ptr(value.cast()).to_bytes()),
            ERASE.get_or_init(|| [(*input.cast::<TermInput>()).erase_char(), 0]),
        )
    };
    match name {
        b"key_backspace" if erase[0] != 0 => erase.as_ptr(),
        b"key_dc" if text.is_some_and(|text| text == &erase[..usize::from(erase[0] != 0)]) => {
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
