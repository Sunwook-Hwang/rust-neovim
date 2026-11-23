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
unsafe extern "C" {
    fn termkey_strfkey(
        tk: *mut c_void,
        buf: *mut u8,
        size: usize,
        key: *mut Key,
        format: i32,
    ) -> usize;
}

// Ascending Kitty keyboard protocol PUA codepoints (see tui/input_defs.h).
const KITTY_KEYS: &[(i32, &[u8])] = &[
    (57344, b"Esc"),
    (57345, b"CR"),
    (57346, b"Tab"),
    (57347, b"BS"),
    (57348, b"Insert"),
    (57349, b"Del"),
    (57350, b"Left"),
    (57351, b"Right"),
    (57352, b"Up"),
    (57353, b"Down"),
    (57354, b"PageUp"),
    (57355, b"PageDown"),
    (57356, b"Home"),
    (57357, b"End"),
    (57364, b"F1"),
    (57365, b"F2"),
    (57366, b"F3"),
    (57367, b"F4"),
    (57368, b"F5"),
    (57369, b"F6"),
    (57370, b"F7"),
    (57371, b"F8"),
    (57372, b"F9"),
    (57373, b"F10"),
    (57374, b"F11"),
    (57375, b"F12"),
    (57376, b"F13"),
    (57377, b"F14"),
    (57378, b"F15"),
    (57379, b"F16"),
    (57380, b"F17"),
    (57381, b"F18"),
    (57382, b"F19"),
    (57383, b"F20"),
    (57384, b"F21"),
    (57385, b"F22"),
    (57386, b"F23"),
    (57387, b"F24"),
    (57388, b"F25"),
    (57389, b"F26"),
    (57390, b"F27"),
    (57391, b"F28"),
    (57392, b"F29"),
    (57393, b"F30"),
    (57394, b"F31"),
    (57395, b"F32"),
    (57396, b"F33"),
    (57397, b"F34"),
    (57398, b"F35"),
    (57399, b"k0"),
    (57400, b"k1"),
    (57401, b"k2"),
    (57402, b"k3"),
    (57403, b"k4"),
    (57404, b"k5"),
    (57405, b"k6"),
    (57406, b"k7"),
    (57407, b"k8"),
    (57408, b"k9"),
    (57409, b"kPoint"),
    (57410, b"kDivide"),
    (57411, b"kMultiply"),
    (57412, b"kMinus"),
    (57413, b"kPlus"),
    (57414, b"kEnter"),
    (57415, b"kEqual"),
    (57417, b"kLeft"),
    (57418, b"kRight"),
    (57419, b"kUp"),
    (57420, b"kDown"),
    (57421, b"kPageUp"),
    (57422, b"kPageDown"),
    (57423, b"kHome"),
    (57424, b"kEnd"),
    (57425, b"kInsert"),
    (57426, b"kDel"),
    (57427, b"kOrigin"),
];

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

unsafe fn reovim_tui_key_bytes(
    tk: *mut c_void,
    key: *mut Key,
    modified: bool,
    buf: &mut [u8; 64],
) -> usize {
    unsafe {
        let (code, bits, kind) = ((*key).code, (*key).modifiers, (*key).kind);
        if kind == UNICODE
            && (0xe000..=0xf8ff).contains(&code)
            && let Ok(index) = KITTY_KEYS.binary_search_by_key(&code, |&(k, _)| k)
        {
            return kitty_key(buf, KITTY_KEYS[index].1, bits);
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

unsafe fn reovim_tui_mouse_bytes(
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
