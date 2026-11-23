//! Translate libtermkey keyboard and mouse events into Neovim input notation.
pub(crate) mod stream;

use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::io::Write;

#[repr(C)]
struct Key {
    kind: i32,
    code: i32,
    modifiers: i32,
    event: i32,
    utf8: [u8; 7],
}
#[repr(C)]
struct KittyKey {
    code: i32,
    name: *const u8,
}
unsafe extern "C" {
    static reovim_tui_kitty_keys: *const KittyKey;
    static reovim_tui_kitty_count: usize;
    fn termkey_strfkey(
        tk: *mut c_void,
        buf: *mut u8,
        size: usize,
        key: *mut Key,
        format: i32,
    ) -> usize;
}

// Checked against the bundled libtermkey definitions by the C adapter.
const UNICODE: i32 = 0;
const KEYSYM: i32 = 2;
const SUSPEND: i32 = 40;
const VIM_FORMAT: i32 = 12;
const SHIFT: i32 = 1;
const CTRL: i32 = 4;
const STANDARD: &[(i32, u8)] = &[(SHIFT, b'S'), (2, b'A'), (CTRL, b'C')];
const EXTRA: &[(i32, u8)] = &[(8, b'D'), (32, b'T')];

fn modifiers(buf: &mut [u8], bits: i32, flags: &[(i32, u8)]) -> usize {
    let mut len = 0;
    for &(bit, name) in flags {
        if bits & bit != 0 {
            buf[len..len + 2].copy_from_slice(&[name, b'-']);
            len += 2;
        }
    }
    len
}

fn kitty_key(buf: &mut [u8; 64], name: &[u8], bits: i32) -> usize {
    buf[0] = b'<';
    let mut len = 1 + modifiers(&mut buf[1..], bits, STANDARD);
    len += modifiers(&mut buf[len..], bits, EXTRA);
    buf[len..len + name.len()].copy_from_slice(name);
    len += name.len();
    buf[len] = b'>';
    len + 1
}

fn simple_utf8(buf: &mut [u8; 64], utf8: &[u8]) -> usize {
    let mut len = 0;
    for byte in utf8 {
        if *byte == b'<' {
            buf[len..len + 4].copy_from_slice(b"<lt>");
            len += 4;
        } else {
            buf[len] = *byte;
            len += 1;
        }
    }
    len
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_key_bytes(
    tk: *mut c_void,
    key: *mut Key,
    modified: bool,
    buf: &mut [u8; 64],
) -> usize {
    unsafe {
        let (code, bits, kind) = ((*key).code, (*key).modifiers, (*key).kind);
        if kind == UNICODE && (0xe000..=0xf8ff).contains(&code) {
            // The native table follows the ascending Kitty PUA codepoints.
            let keys = core::slice::from_raw_parts(reovim_tui_kitty_keys, reovim_tui_kitty_count);
            if let Ok(index) = keys.binary_search_by_key(&code, |entry| entry.code) {
                return kitty_key(
                    buf,
                    CStr::from_ptr(keys[index].name.cast()).to_bytes(),
                    bits,
                );
            }
        }
        if !modified {
            let utf8 = CStr::from_ptr((&raw const (*key).utf8).cast()).to_bytes();
            return simple_utf8(buf, utf8);
        }
        let len = if kind == KEYSYM && code == SUSPEND {
            buf[..5].copy_from_slice(b"<C-Z>");
            5
        } else {
            termkey_strfkey(tk, buf.as_mut_ptr(), buf.len(), key, VIM_FORMAT)
        };
        let mut prefix = [0; 6];
        let mut n = modifiers(&mut prefix, bits, EXTRA);
        // libtermkey omits Shift for uppercase Ctrl keys. Vim folds the case of
        // Ctrl chords and needs the explicit S- to retain the distinction.
        if kind == UNICODE
            && bits & (CTRL | SHIFT) == CTRL
            && (i32::from(b'A')..=i32::from(b'Z')).contains(&code)
        {
            prefix[n..n + 2].copy_from_slice(b"S-");
            n += 2;
        }
        if n != 0 {
            buf.copy_within(1..len, 1 + n);
            buf[1..1 + n].copy_from_slice(&prefix[..n]);
        }
        len + n
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_mouse_bytes(
    bits: i32,
    event: i32,
    button: i32,
    row: i32,
    col: i32,
    last: &mut i32,
    out: *mut u8,
) -> usize {
    let button = if matches!(event, 2 | 3) && button == 0 {
        *last
    } else {
        button
    };
    if !(1..=3).contains(&event) || button == 0 && event != 3 {
        return 0;
    }
    let name = match button {
        1 => "Left",
        2 => "Middle",
        3 => "Right",
        8 => "X1",
        9 => "X2",
        _ => "",
    };
    let action = match event {
        1 => match button {
            4 => "ScrollWheelUp",
            5 => "ScrollWheelDown",
            6 => "ScrollWheelLeft",
            7 => "ScrollWheelRight",
            _ => {
                *last = button;
                "Mouse"
            }
        },
        2 => "Drag",
        _ => {
            *last = 0;
            if button == 0 { "MouseMove" } else { "Release" }
        }
    };
    let mut buf = [0; 64];
    buf[0] = b'<';
    let n = 1 + modifiers(&mut buf[1..], bits, STANDARD);
    let mut tail = &mut buf[n..];
    write!(tail, "{name}{action}><{},{}>", col - 1, row - 1).unwrap();
    let len = 64 - tail.len();
    unsafe { ptr::copy_nonoverlapping(buf.as_ptr(), out, len) };
    len
}
