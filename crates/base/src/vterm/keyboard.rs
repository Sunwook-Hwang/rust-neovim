// Ported from libvterm keyboard.c and vterm_keycodes_defs.h.
//
// Copyright (c) 2008-2023 Paul "LeoNerd" Evans <leonerd@leonerd.org.uk>
// Copyright (c) Neovim contributors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to
// deal in the Software without restriction, including without limitation the
// rights to use, copy, modify, merge, publish, distribute, sublicense, and/or
// sell copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS
// IN THE SOFTWARE.

//! Zero-allocation keyboard input encoder and `VTermKey` / `VTermModifier` definitions.

use super::state::{
    BUFIDX_ALTSCREEN, BUFIDX_PRIMARY, C1_CSI, KeyEncodingFlags, State, StateCallbacks,
};

pub const C1_SS3: u8 = 0x8f;
const ESC: u8 = 0x1b;

// `VTermModifier` bitmask constants (`vterm_keycodes_defs.h`).
pub const MOD_NONE: u32 = 0x00;
pub const MOD_SHIFT: u32 = 0x01;
pub const MOD_ALT: u32 = 0x02;
pub const MOD_CTRL: u32 = 0x04;
#[cfg_attr(not(test), allow(dead_code))]
pub const ALL_MODS_MASK: u32 = 0x07;

// `VTermKey` constants (`vterm_keycodes_defs.h`).
pub const KEY_NONE: u32 = 0;
pub const KEY_ENTER: u32 = 1;
pub const KEY_TAB: u32 = 2;
pub const KEY_BACKSPACE: u32 = 3;
pub const KEY_ESCAPE: u32 = 4;
pub const KEY_UP: u32 = 5;
pub const KEY_DOWN: u32 = 6;
pub const KEY_LEFT: u32 = 7;
pub const KEY_RIGHT: u32 = 8;
pub const KEY_INS: u32 = 9;
pub const KEY_DEL: u32 = 10;
pub const KEY_HOME: u32 = 11;
pub const KEY_END: u32 = 12;
pub const KEY_PAGEUP: u32 = 13;
pub const KEY_PAGEDOWN: u32 = 14;

pub const KEY_FUNCTION_0: u32 = 256;
pub const KEY_FUNCTION_MAX: u32 = KEY_FUNCTION_0 + 255;

pub const KEY_KP_0: u32 = 512;
pub const KEY_KP_1: u32 = 513;
pub const KEY_KP_2: u32 = 514;
pub const KEY_KP_3: u32 = 515;
pub const KEY_KP_4: u32 = 516;
pub const KEY_KP_5: u32 = 517;
pub const KEY_KP_6: u32 = 518;
pub const KEY_KP_7: u32 = 519;
pub const KEY_KP_8: u32 = 520;
pub const KEY_KP_9: u32 = 521;
pub const KEY_KP_MULT: u32 = 522;
pub const KEY_KP_PLUS: u32 = 523;
#[cfg_attr(not(test), allow(dead_code))]
pub const KEY_KP_COMMA: u32 = 524;
pub const KEY_KP_MINUS: u32 = 525;
pub const KEY_KP_PERIOD: u32 = 526;
pub const KEY_KP_DIVIDE: u32 = 527;
pub const KEY_KP_ENTER: u32 = 528;
#[cfg_attr(not(test), allow(dead_code))]
pub const KEY_KP_EQUAL: u32 = 529;
#[cfg_attr(not(test), allow(dead_code))]
pub const KEY_MAX: u32 = 530;

#[cfg_attr(not(test), allow(dead_code))]
pub const fn key_function(n: u32) -> u32 {
    KEY_FUNCTION_0 + n
}

/// Fixed stack buffer for encoded keyboard/mouse output sequences (zero heap allocation).
pub struct OutBuf {
    buf: [u8; 48],
    len: usize,
}

impl OutBuf {
    pub const fn new() -> Self {
        Self {
            buf: [0; 48],
            len: 0,
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    pub fn push(&mut self, b: u8) {
        if self.len < self.buf.len() {
            self.buf[self.len] = b;
            self.len += 1;
        }
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) {
        let avail = self.buf.len().saturating_sub(self.len);
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
    }

    pub fn push_ctrl(&mut self, ctrl8bit: bool, c1: u8) {
        if ctrl8bit {
            self.push(c1);
        } else {
            self.push(ESC);
            self.push(c1.wrapping_sub(0x40));
        }
    }

    pub fn push_i32(&mut self, val: i32) {
        let mag: u32 = if val < 0 {
            self.push(b'-');
            val.unsigned_abs()
        } else {
            val as u32
        };
        self.push_u32(mag);
    }

    pub fn push_u32(&mut self, mut val: u32) {
        let mut digits = [0u8; 10];
        let mut n = 0usize;
        loop {
            digits[n] = b'0' + (val % 10) as u8;
            n += 1;
            val /= 10;
            if val == 0 {
                break;
            }
        }
        while n > 0 {
            n -= 1;
            self.push(digits[n]);
        }
    }

    /// Encodes `cp` identically to C `fill_utf8(int codepoint, char *str)` (1–6 bytes).
    pub fn push_utf8(&mut self, cp: i32) {
        let c = cp as u32;
        if cp < 0x80 {
            self.push(c as u8);
        } else if c < 0x800 {
            self.push((0xc0 | (c >> 6)) as u8);
            self.push((0x80 | (c & 0x3f)) as u8);
        } else if c < 0x1_0000 {
            self.push((0xe0 | (c >> 12)) as u8);
            self.push((0x80 | ((c >> 6) & 0x3f)) as u8);
            self.push((0x80 | (c & 0x3f)) as u8);
        } else if c < 0x20_0000 {
            self.push((0xf0 | (c >> 18)) as u8);
            self.push((0x80 | ((c >> 12) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 6) & 0x3f)) as u8);
            self.push((0x80 | (c & 0x3f)) as u8);
        } else if c < 0x400_0000 {
            self.push((0xf8 | (c >> 24)) as u8);
            self.push((0x80 | ((c >> 18) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 12) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 6) & 0x3f)) as u8);
            self.push((0x80 | (c & 0x3f)) as u8);
        } else {
            self.push((0xfc | (c >> 30)) as u8);
            self.push((0x80 | ((c >> 24) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 18) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 12) & 0x3f)) as u8);
            self.push((0x80 | ((c >> 6) & 0x3f)) as u8);
            self.push((0x80 | (c & 0x3f)) as u8);
        }
    }
}

#[derive(Clone, Copy)]
enum KeyCodeKind {
    None,
    Literal,
    Tab,
    Enter,
    Ss3,
    CsiCursor,
    CsiNum,
    Keypad,
}

#[derive(Clone, Copy)]
struct KeyCodeEntry {
    kind: KeyCodeKind,
    literal: u32,
    csinum: u8,
}

const KEYCODES: [KeyCodeEntry; 15] = [
    KeyCodeEntry {
        kind: KeyCodeKind::None,
        literal: 0,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Enter,
        literal: b'\r' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Tab,
        literal: b'\t' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Literal,
        literal: 0x7f,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Literal,
        literal: 0x1b,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'A' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'B' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'D' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'C' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 2,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 3,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'H' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiCursor,
        literal: b'F' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 5,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 6,
    },
];

const KEYCODES_FN: [KeyCodeEntry; 13] = [
    KeyCodeEntry {
        kind: KeyCodeKind::None,
        literal: 0,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Ss3,
        literal: b'P' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Ss3,
        literal: b'Q' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Ss3,
        literal: b'R' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Ss3,
        literal: b'S' as u32,
        csinum: 0,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 15,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 17,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 18,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 19,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 20,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 21,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 23,
    },
    KeyCodeEntry {
        kind: KeyCodeKind::CsiNum,
        literal: b'~' as u32,
        csinum: 24,
    },
];

const KEYCODES_KP: [KeyCodeEntry; 18] = [
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'0' as u32,
        csinum: b'p',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'1' as u32,
        csinum: b'q',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'2' as u32,
        csinum: b'r',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'3' as u32,
        csinum: b's',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'4' as u32,
        csinum: b't',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'5' as u32,
        csinum: b'u',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'6' as u32,
        csinum: b'v',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'7' as u32,
        csinum: b'w',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'8' as u32,
        csinum: b'x',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'9' as u32,
        csinum: b'y',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'*' as u32,
        csinum: b'j',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'+' as u32,
        csinum: b'k',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b',' as u32,
        csinum: b'l',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'-' as u32,
        csinum: b'm',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'.' as u32,
        csinum: b'n',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'/' as u32,
        csinum: b'o',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'\n' as u32,
        csinum: b'M',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: b'=' as u32,
        csinum: b'X',
    },
];

const KEYCODES_KP_CSIU: [KeyCodeEntry; 18] = [
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57399,
        csinum: b'p',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57400,
        csinum: b'q',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57401,
        csinum: b'r',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57402,
        csinum: b's',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57403,
        csinum: b't',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57404,
        csinum: b'u',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57405,
        csinum: b'v',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57406,
        csinum: b'w',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57407,
        csinum: b'x',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57408,
        csinum: b'y',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57411,
        csinum: b'j',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57413,
        csinum: b'k',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57416,
        csinum: b'l',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57412,
        csinum: b'm',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57409,
        csinum: b'n',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57410,
        csinum: b'o',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57414,
        csinum: b'M',
    },
    KeyCodeEntry {
        kind: KeyCodeKind::Keypad,
        literal: 57415,
        csinum: b'X',
    },
];

impl State {
    fn key_encoding_flags(&self) -> KeyEncodingFlags {
        let screen = if self.mode.alt_screen {
            BUFIDX_ALTSCREEN
        } else {
            BUFIDX_PRIMARY
        };
        self.key_encoding_stacks[screen].top()
    }

    fn emit_csi_key<C: StateCallbacks>(&self, literal: u8, mod_bits: u32, cb: &mut C) {
        let mut out = OutBuf::new();
        out.push_ctrl(self.ctrl8bit, C1_CSI);
        if mod_bits != 0 {
            out.push_bytes(b"1;");
            out.push_u32(mod_bits + 1);
        }
        out.push(literal);
        cb.output(out.as_slice());
    }

    fn emit_ss3_or_csi_key<C: StateCallbacks>(&self, literal: u8, mod_bits: u32, cb: &mut C) {
        if mod_bits == 0 {
            let mut out = OutBuf::new();
            out.push_ctrl(self.ctrl8bit, C1_SS3);
            out.push(literal);
            cb.output(out.as_slice());
        } else {
            self.emit_csi_key(literal, mod_bits, cb);
        }
    }

    fn emit_literal_key<C: StateCallbacks>(
        &self,
        key: u32,
        literal: u32,
        mod_bits: u32,
        mut disambiguate: bool,
        cb: &mut C,
    ) {
        if disambiguate && matches!(key, KEY_TAB | KEY_ENTER | KEY_BACKSPACE) {
            disambiguate = mod_bits != MOD_NONE;
        }

        let mut out = OutBuf::new();
        if disambiguate {
            out.push_ctrl(self.ctrl8bit, C1_CSI);
            out.push_u32(literal);
            out.push(b';');
            out.push_u32(mod_bits + 1);
            out.push(b'u');
        } else {
            if (mod_bits & MOD_ALT) != 0 {
                out.push(ESC);
            }
            out.push(literal as u8);
        }
        cb.output(out.as_slice());
    }

    /// Port of `vterm_keyboard_unichar`.
    pub fn keyboard_unichar<C: StateCallbacks>(&self, mut c: u32, mut mod_bits: u32, cb: &mut C) {
        let passthru = if c == u32::from(b' ') {
            mod_bits == MOD_NONE
        } else {
            (mod_bits & !MOD_SHIFT) == 0
        };

        let mut out = OutBuf::new();
        if passthru {
            out.push_utf8(c as i32);
            cb.output(out.as_slice());
            return;
        }

        let flags = self.key_encoding_flags();
        if flags.disambiguate {
            if (u32::from(b'A')..=u32::from(b'Z')).contains(&c) {
                c += u32::from(b'a' - b'A');
                mod_bits |= MOD_SHIFT;
            }
            out.push_ctrl(self.ctrl8bit, C1_CSI);
            out.push_u32(c);
            out.push(b';');
            out.push_u32(mod_bits + 1);
            out.push(b'u');
            cb.output(out.as_slice());
            return;
        }

        if (mod_bits & MOD_CTRL) != 0 {
            match c {
                0x32 | 0x20 => c = 0x00, // '2' or ' '
                0x33..=0x37 => c = 0x1b + (c - 0x33),
                0x38 => c = 0x7f, // '8'
                0x2f => c = 0x1f, // '/'
                0x40..=0x7f => c &= 0x1f,
                _ => {}
            }
        }

        if (mod_bits & MOD_ALT) != 0 {
            out.push(ESC);
        }
        out.push(c as u8);
        cb.output(out.as_slice());
    }

    /// Port of `vterm_keyboard_key`.
    pub fn keyboard_key<C: StateCallbacks>(&self, key: u32, mod_bits: u32, cb: &mut C) {
        if key == KEY_NONE {
            return;
        }

        let flags = self.key_encoding_flags();
        let entry = if key < KEY_FUNCTION_0 {
            let Some(&e) = KEYCODES.get(key as usize) else {
                return;
            };
            e
        } else if key <= KEY_FUNCTION_MAX {
            let Some(&e) = KEYCODES_FN.get((key - KEY_FUNCTION_0) as usize) else {
                return;
            };
            e
        } else if key >= KEY_KP_0 {
            let idx = (key - KEY_KP_0) as usize;
            let table = if flags.disambiguate {
                &KEYCODES_KP_CSIU
            } else {
                &KEYCODES_KP
            };
            let Some(&e) = table.get(idx) else {
                return;
            };
            e
        } else {
            return;
        };

        match entry.kind {
            KeyCodeKind::None => {}
            KeyCodeKind::Tab => {
                if flags.disambiguate {
                    self.emit_literal_key(key, entry.literal, mod_bits, true, cb);
                } else if mod_bits == MOD_SHIFT {
                    let mut out = OutBuf::new();
                    out.push_ctrl(self.ctrl8bit, C1_CSI);
                    out.push(b'Z');
                    cb.output(out.as_slice());
                } else if (mod_bits & MOD_SHIFT) != 0 {
                    let mut out = OutBuf::new();
                    out.push_ctrl(self.ctrl8bit, C1_CSI);
                    out.push_bytes(b"1;");
                    out.push_u32(mod_bits + 1);
                    out.push(b'Z');
                    cb.output(out.as_slice());
                } else {
                    self.emit_literal_key(key, entry.literal, mod_bits, false, cb);
                }
            }
            KeyCodeKind::Enter => {
                if self.mode.newline {
                    cb.output(b"\r\n");
                } else {
                    self.emit_literal_key(key, entry.literal, mod_bits, flags.disambiguate, cb);
                }
            }
            KeyCodeKind::Literal => {
                self.emit_literal_key(key, entry.literal, mod_bits, flags.disambiguate, cb);
            }
            KeyCodeKind::Ss3 => {
                self.emit_ss3_or_csi_key(entry.literal as u8, mod_bits, cb);
            }
            KeyCodeKind::CsiNum => {
                let mut out = OutBuf::new();
                out.push_ctrl(self.ctrl8bit, C1_CSI);
                out.push_u32(u32::from(entry.csinum));
                if mod_bits != 0 {
                    out.push(b';');
                    out.push_u32(mod_bits + 1);
                }
                out.push(entry.literal as u8);
                cb.output(out.as_slice());
            }
            KeyCodeKind::CsiCursor => {
                if self.mode.cursor {
                    self.emit_ss3_or_csi_key(entry.literal as u8, mod_bits, cb);
                } else {
                    self.emit_csi_key(entry.literal as u8, mod_bits, cb);
                }
            }
            KeyCodeKind::Keypad => {
                if self.mode.keypad {
                    self.emit_ss3_or_csi_key(entry.csinum, mod_bits, cb);
                } else {
                    self.emit_literal_key(key, entry.literal, mod_bits, flags.disambiguate, cb);
                }
            }
        }
    }

    /// Port of `vterm_keyboard_start_paste`.
    pub fn keyboard_start_paste<C: StateCallbacks>(&self, cb: &mut C) {
        if self.mode.bracketpaste {
            let mut out = OutBuf::new();
            out.push_ctrl(self.ctrl8bit, C1_CSI);
            out.push_bytes(b"200~");
            cb.output(out.as_slice());
        }
    }

    /// Port of `vterm_keyboard_end_paste`.
    pub fn keyboard_end_paste<C: StateCallbacks>(&self, cb: &mut C) {
        if self.mode.bracketpaste {
            let mut out = OutBuf::new();
            out.push_ctrl(self.ctrl8bit, C1_CSI);
            out.push_bytes(b"201~");
            cb.output(out.as_slice());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycode_constants_match_vterm_keycodes_defs() {
        assert_eq!(ALL_MODS_MASK, MOD_SHIFT | MOD_ALT | MOD_CTRL);
        assert_eq!(
            [
                KEY_NONE,
                KEY_ENTER,
                KEY_TAB,
                KEY_BACKSPACE,
                KEY_ESCAPE,
                KEY_UP,
                KEY_DOWN,
                KEY_LEFT,
                KEY_RIGHT,
                KEY_INS,
                KEY_DEL,
                KEY_HOME,
                KEY_END,
                KEY_PAGEUP,
                KEY_PAGEDOWN,
            ],
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
        );
        assert_eq!(key_function(1), 257);
        assert_eq!(key_function(12), 268);
        assert_eq!(
            [
                KEY_KP_0,
                KEY_KP_1,
                KEY_KP_2,
                KEY_KP_3,
                KEY_KP_4,
                KEY_KP_5,
                KEY_KP_6,
                KEY_KP_7,
                KEY_KP_8,
                KEY_KP_9,
                KEY_KP_MULT,
                KEY_KP_PLUS,
                KEY_KP_COMMA,
                KEY_KP_MINUS,
                KEY_KP_PERIOD,
                KEY_KP_DIVIDE,
                KEY_KP_ENTER,
                KEY_KP_EQUAL,
                KEY_MAX,
            ],
            [
                512, 513, 514, 515, 516, 517, 518, 519, 520, 521, 522, 523, 524, 525, 526, 527,
                528, 529, 530,
            ]
        );
    }
}
