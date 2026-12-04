// Ported from libtermkey (https://github.com/neovim/libtermkey).
//
// Copyright (c) 2009-2019 Paul "LeoNerd" Evans <leonerd@leonerd.org.uk>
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

//! Safe Rust terminal key decoder (port of vendored `libtermkey`).
//!
//! Replaces `upstream/neovim/src/nvim/tui/termkey/{termkey,driver-csi,driver-ti}.c`.
//! Pure decoding logic is 100% safe Rust; `unsafe` is confined to reading the
//! C `TerminfoEntry` pointer / hook callback at `TerminfoDriver::start`.

pub(crate) mod csi;
pub(crate) mod terminfo;

use core::ffi::c_void;
use csi::{CsiDriver, CsiParams};
use terminfo::{TerminfoDriver, TerminfoHook};

pub(crate) use super::Key;

// Result codes (`TermKeyResult`).
pub(crate) const RES_NONE: i32 = 0;
pub(crate) const RES_KEY: i32 = 1;
pub(crate) const RES_EOF: i32 = 2;
pub(crate) const RES_AGAIN: i32 = 3;
pub(crate) const RES_ERROR: i32 = 4;

// Modifier bitmasks (`TERMKEY_KEYMOD_*`).
pub(crate) const MOD_SHIFT: i32 = 1 << 0;
pub(crate) const MOD_ALT: i32 = 1 << 1;
pub(crate) const MOD_CTRL: i32 = 1 << 2;

// Event types (`TermKeyEvent`).
pub(crate) const EVENT_UNKNOWN: i32 = 0;
pub(crate) const EVENT_PRESS: i32 = 1;
pub(crate) const EVENT_REPEAT: i32 = 2;
pub(crate) const EVENT_RELEASE: i32 = 3;

// Instance flags (`TERMKEY_FLAG_*`).
pub(crate) const FLAG_NOINTERPRET: i32 = 1 << 0;
pub(crate) const FLAG_CONVERTKP: i32 = 1 << 1;
pub(crate) const FLAG_UTF8: i32 = 1 << 3;
pub(crate) const FLAG_SPACESYMBOL: i32 = 1 << 5;
pub(crate) const FLAG_NOSTART: i32 = 1 << 8;
pub(crate) const FLAG_KEEPC0: i32 = 1 << 9;

// Canonicalisation flags (`TERMKEY_CANON_*`).
pub(crate) const CANON_SPACESYMBOL: i32 = 1 << 0;
pub(crate) const CANON_DELBS: i32 = 1 << 1;

// Formatting flags (`TermKeyFormat`).
pub(crate) const FORMAT_LONGMOD: i32 = 1 << 0;
pub(crate) const FORMAT_CARETCTRL: i32 = 1 << 1;
pub(crate) const FORMAT_ALTISMETA: i32 = 1 << 2;
pub(crate) const FORMAT_WRAPBRACKET: i32 = 1 << 3;
pub(crate) const FORMAT_SPACEMOD: i32 = 1 << 4;
pub(crate) const FORMAT_LOWERMOD: i32 = 1 << 5;
pub(crate) const FORMAT_LOWERSPACE: i32 = 1 << 6;
pub(crate) const FORMAT_MOUSE_POS: i32 = 1 << 8;

const UNICODE_INVALID: i32 = 0xfffd;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyKind {
    Unicode = 0,
    Function = 1,
    Keysym = 2,
    Mouse = 3,
    Position = 4,
    ModeReport = 5,
    Dcs = 6,
    Osc = 7,
    Apc = 8,
    UnknownCsi = -1,
}

#[allow(dead_code)]
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeySym {
    Unknown = -1,
    None = 0,
    Backspace = 1,
    Tab = 2,
    Enter = 3,
    Escape = 4,
    Space = 5,
    Del = 6,
    Up = 7,
    Down = 8,
    Left = 9,
    Right = 10,
    Begin = 11,
    Find = 12,
    Insert = 13,
    Delete = 14,
    Select = 15,
    PageUp = 16,
    PageDown = 17,
    Home = 18,
    End = 19,
    Cancel = 20,
    Clear = 21,
    Close = 22,
    Command = 23,
    Copy = 24,
    Exit = 25,
    Help = 26,
    Mark = 27,
    Message = 28,
    Move = 29,
    Open = 30,
    Options = 31,
    Print = 32,
    Redo = 33,
    Reference = 34,
    Refresh = 35,
    Replace = 36,
    Restart = 37,
    Resume = 38,
    Save = 39,
    Suspend = 40,
    Undo = 41,
    Kp0 = 42,
    Kp1 = 43,
    Kp2 = 44,
    Kp3 = 45,
    Kp4 = 46,
    Kp5 = 47,
    Kp6 = 48,
    Kp7 = 49,
    Kp8 = 50,
    Kp9 = 51,
    KpEnter = 52,
    KpPlus = 53,
    KpMinus = 54,
    KpMult = 55,
    KpDiv = 56,
    KpComma = 57,
    KpPeriod = 58,
    KpEquals = 59,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MouseKind {
    Unknown = 0,
    Press = 1,
    Drag = 2,
    Release = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MouseEvent {
    pub(crate) event: MouseKind,
    pub(crate) button: i32,
    pub(crate) row: i32,
    pub(crate) col: i32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyInfo {
    pub(crate) kind: i32,
    pub(crate) sym: i32,
    pub(crate) modifier_mask: i32,
    pub(crate) modifier_set: i32,
}

impl KeyInfo {
    pub(crate) const fn sym(s: KeySym) -> Self {
        Self {
            kind: KeyKind::Keysym as i32,
            sym: s as i32,
            modifier_mask: 0,
            modifier_set: 0,
        }
    }

    pub(crate) const fn func(n: i32) -> Self {
        Self {
            kind: KeyKind::Function as i32,
            sym: n,
            modifier_mask: 0,
            modifier_set: 0,
        }
    }

    pub(crate) const fn unknown() -> Self {
        Self {
            kind: KeyKind::Keysym as i32,
            sym: KeySym::Unknown as i32,
            modifier_mask: 0,
            modifier_set: 0,
        }
    }
}

const KEYNAMES: &[&str] = &[
    "NONE",
    "Backspace",
    "Tab",
    "Enter",
    "Escape",
    "Space",
    "DEL",
    "Up",
    "Down",
    "Left",
    "Right",
    "Begin",
    "Find",
    "Insert",
    "Delete",
    "Select",
    "PageUp",
    "PageDown",
    "Home",
    "End",
    "Cancel",
    "Clear",
    "Close",
    "Command",
    "Copy",
    "Exit",
    "Help",
    "Mark",
    "Message",
    "Move",
    "Open",
    "Options",
    "Print",
    "Redo",
    "Reference",
    "Refresh",
    "Replace",
    "Restart",
    "Resume",
    "Save",
    "Suspend",
    "Undo",
    "KP0",
    "KP1",
    "KP2",
    "KP3",
    "KP4",
    "KP5",
    "KP6",
    "KP7",
    "KP8",
    "KP9",
    "KPEnter",
    "KPPlus",
    "KPMinus",
    "KPMult",
    "KPDiv",
    "KPComma",
    "KPPeriod",
    "KPEquals",
];

const EVNAMES: [&str; 4] = ["Unknown", "Press", "Drag", "Release"];

struct ModNames {
    shift: &'static str,
    alt: &'static str,
    ctrl: &'static str,
}

const MODNAMES: [ModNames; 8] = [
    ModNames {
        shift: "S",
        alt: "A",
        ctrl: "C",
    },
    ModNames {
        shift: "Shift",
        alt: "Alt",
        ctrl: "Ctrl",
    },
    ModNames {
        shift: "S",
        alt: "M",
        ctrl: "C",
    },
    ModNames {
        shift: "Shift",
        alt: "Meta",
        ctrl: "Ctrl",
    },
    ModNames {
        shift: "s",
        alt: "a",
        ctrl: "c",
    },
    ModNames {
        shift: "shift",
        alt: "alt",
        ctrl: "ctrl",
    },
    ModNames {
        shift: "s",
        alt: "m",
        ctrl: "c",
    },
    ModNames {
        shift: "shift",
        alt: "meta",
        ctrl: "ctrl",
    },
];

pub(crate) struct TermKey {
    pub(crate) flags: i32,
    pub(crate) canonflags: i32,
    buffer: Vec<u8>,
    buffstart: usize,
    buffcount: usize,
    buffsize: usize,
    pub(crate) hightide: usize,
    pub(crate) is_closed: bool,
    pub(crate) is_started: bool,
    ti_hook: Option<TerminfoHook>,
    ti_hook_data: *mut c_void,
    c0: [KeyInfo; 32],
    pub(crate) ti: TerminfoDriver,
    pub(crate) csi: CsiDriver,
}

impl TermKey {
    pub(crate) fn new_abstract(ti: *const c_void, flags: i32) -> Self {
        let mut c0 = [KeyInfo {
            kind: KeyKind::Unicode as i32,
            sym: KeySym::None as i32,
            modifier_mask: 0,
            modifier_set: 0,
        }; 32];
        c0[0x09].sym = KeySym::Tab as i32;
        c0[0x0d].sym = KeySym::Enter as i32;
        c0[0x1b].sym = KeySym::Escape as i32;

        let mut tk = Self {
            flags: 0,
            canonflags: 0,
            buffer: vec![0; 256],
            buffstart: 0,
            buffcount: 0,
            buffsize: 256,
            hightide: 0,
            is_closed: false,
            is_started: false,
            ti_hook: None,
            ti_hook_data: core::ptr::null_mut(),
            c0,
            ti: TerminfoDriver::new(ti),
            csi: CsiDriver::new(),
        };
        tk.set_flags(flags);
        if (flags & FLAG_NOSTART) == 0 {
            tk.start();
        }
        tk
    }

    pub(crate) fn hook_terminfo_getstr(&mut self, hook: Option<TerminfoHook>, data: *mut c_void) {
        self.ti_hook = hook;
        self.ti_hook_data = data;
    }

    pub(crate) fn start(&mut self) -> bool {
        if self.is_started {
            return true;
        }
        self.ti.start(self.ti_hook, self.ti_hook_data);
        self.is_started = true;
        true
    }

    #[cfg(test)]
    pub(crate) fn stop(&mut self) -> bool {
        self.is_started = false;
        true
    }

    pub(crate) fn set_flags(&mut self, newflags: i32) {
        self.flags = newflags;
        if (self.flags & FLAG_SPACESYMBOL) != 0 {
            self.canonflags |= CANON_SPACESYMBOL;
        } else {
            self.canonflags &= !CANON_SPACESYMBOL;
        }
    }

    pub(crate) fn get_canonflags(&self) -> i32 {
        self.canonflags
    }

    pub(crate) fn set_canonflags(&mut self, flags: i32) {
        self.canonflags = flags;
        if (self.canonflags & CANON_SPACESYMBOL) != 0 {
            self.flags |= FLAG_SPACESYMBOL;
        } else {
            self.flags &= !FLAG_SPACESYMBOL;
        }
    }

    pub(crate) fn get_buffer_size(&self) -> usize {
        self.buffsize
    }

    pub(crate) fn set_buffer_size(&mut self, size: usize) -> bool {
        if size < self.buffcount {
            return false;
        }
        if self.buffstart > 0 && self.buffcount > 0 && self.buffstart + self.buffcount > size {
            self.buffer
                .copy_within(self.buffstart..self.buffstart + self.buffcount, 0);
            self.buffstart = 0;
        }
        self.buffer.resize(size, 0);
        self.buffsize = size;
        true
    }

    pub(crate) fn get_buffer_remaining(&self) -> usize {
        self.buffsize - self.buffcount
    }

    pub(crate) fn push_bytes(&mut self, bytes: &[u8]) -> usize {
        if self.buffstart != 0 {
            self.buffer
                .copy_within(self.buffstart..self.buffstart + self.buffcount, 0);
            self.buffstart = 0;
        }
        if self.buffcount >= self.buffsize {
            return usize::MAX;
        }
        let len = bytes.len().min(self.buffsize - self.buffcount);
        self.buffer[self.buffcount..self.buffcount + len].copy_from_slice(&bytes[..len]);
        self.buffcount += len;
        len
    }

    pub(crate) fn active_slice(&self) -> &[u8] {
        &self.buffer[self.buffstart..self.buffstart + self.buffcount]
    }

    fn eat_bytes(&mut self, count: usize) {
        if count >= self.buffcount {
            self.buffstart = 0;
            self.buffcount = 0;
            return;
        }
        self.buffstart += count;
        self.buffcount -= count;
    }

    pub(crate) fn canonicalise(&self, key: &mut Key) {
        if (self.canonflags & CANON_SPACESYMBOL) != 0 {
            if key.kind == KeyKind::Unicode as i32 && key.code == 0x20 {
                key.kind = KeyKind::Keysym as i32;
                key.code = KeySym::Space as i32;
            }
        } else if key.kind == KeyKind::Keysym as i32 && key.code == KeySym::Space as i32 {
            key.kind = KeyKind::Unicode as i32;
            key.code = 0x20;
            fill_utf8(key.code, &mut key.utf8);
        }

        if (self.canonflags & CANON_DELBS) != 0
            && key.kind == KeyKind::Keysym as i32
            && key.code == KeySym::Del as i32
        {
            key.code = KeySym::Backspace as i32;
        }
    }

    pub(crate) fn emit_codepoint(&self, codepoint: i32, key: &mut Key) {
        if codepoint == 0 {
            key.kind = KeyKind::Keysym as i32;
            key.code = KeySym::Space as i32;
            key.modifiers = MOD_CTRL;
        } else if (0..0x20).contains(&codepoint) && (self.flags & FLAG_KEEPC0) == 0 {
            key.code = 0;
            key.modifiers = 0;
            let info = self.c0[codepoint as usize];
            if (self.flags & FLAG_NOINTERPRET) == 0 && info.sym != KeySym::Unknown as i32 {
                key.code = info.sym;
                key.modifiers |= info.modifier_set;
            }
            if key.code == 0 {
                key.kind = KeyKind::Unicode as i32;
                let upper = codepoint + 0x40;
                key.code = if (i32::from(b'A')..=i32::from(b'Z')).contains(&upper) {
                    codepoint + 0x60
                } else {
                    upper
                };
                key.modifiers = MOD_CTRL;
            } else {
                key.kind = KeyKind::Keysym as i32;
            }
        } else if codepoint == 0x7f && (self.flags & FLAG_NOINTERPRET) == 0 {
            key.kind = KeyKind::Keysym as i32;
            key.code = KeySym::Del as i32;
            key.modifiers = 0;
        } else if (1..0x80).contains(&codepoint) {
            key.kind = KeyKind::Unicode as i32;
            key.code = codepoint;
            key.modifiers = 0;
        } else if (0x80..0xa0).contains(&codepoint) {
            key.kind = KeyKind::Unicode as i32;
            key.code = codepoint - 0x40;
            key.modifiers = MOD_CTRL | MOD_ALT;
        } else {
            key.kind = KeyKind::Unicode as i32;
            key.code = codepoint;
            key.modifiers = 0;
        }

        self.canonicalise(key);

        if key.kind == KeyKind::Unicode as i32 {
            fill_utf8(key.code, &mut key.utf8);
        }
    }

    pub(crate) fn peekkey_mouse(buf: &[u8], key: &mut Key) -> (i32, usize) {
        if buf.len() < 3 {
            return (RES_AGAIN, 0);
        }
        key.kind = KeyKind::Mouse as i32;
        let b0 = buf[0].wrapping_sub(0x20);
        let b1 = buf[1].wrapping_sub(0x20);
        let b2 = buf[2].wrapping_sub(0x20);
        key.modifiers = i32::from((b0 & 0x1c) >> 2);
        let bytes = [b0 & !0x1c, b1, b2, 0];
        key.code = i32::from_ne_bytes(bytes);
        (RES_KEY, 3)
    }

    fn slide_if_needed(&mut self) {
        let half = self.buffsize / 2;
        if half > 0 && self.buffstart > half {
            self.buffer.copy_within(half..half + half, 0);
            self.buffstart -= half;
        }
    }

    fn peekkey(&mut self, key: &mut Key, force: bool) -> (i32, usize) {
        if !self.is_started {
            return (RES_ERROR, 0);
        }
        key.event = EVENT_PRESS;

        if self.hightide != 0 {
            self.buffstart += self.hightide;
            self.buffcount -= self.hightide;
            self.hightide = 0;
        }

        let mut again = false;

        // 1. Terminfo driver
        let (ti_res, ti_n) = self.ti.peekkey(
            &self.buffer[self.buffstart..self.buffstart + self.buffcount],
            self.is_closed,
            force,
            key,
        );
        match ti_res {
            RES_KEY => {
                self.slide_if_needed();
                return (RES_KEY, ti_n);
            }
            RES_EOF | RES_ERROR => return (ti_res, 0),
            RES_AGAIN if !force => again = true,
            _ => {}
        }

        // 2. CSI driver
        let (csi_res, csi_n) = csi::peekkey_csi(self, key, force);
        match csi_res {
            RES_KEY => {
                self.slide_if_needed();
                return (RES_KEY, csi_n);
            }
            RES_EOF | RES_ERROR => return (csi_res, 0),
            RES_AGAIN if !force => again = true,
            _ => {}
        }

        if again {
            return (RES_AGAIN, 0);
        }

        self.peekkey_simple(key, force)
    }

    fn peekkey_simple(&mut self, key: &mut Key, force: bool) -> (i32, usize) {
        if self.buffcount == 0 {
            return (if self.is_closed { RES_EOF } else { RES_NONE }, 0);
        }
        let b0 = self.buffer[self.buffstart];
        if b0 == 0x1b {
            if self.buffcount == 1 {
                if !force {
                    return (RES_AGAIN, 0);
                }
                self.emit_codepoint(i32::from(b0), key);
                return (RES_KEY, 1);
            }
            self.buffstart += 1;
            self.buffcount -= 1;
            let (meta_res, mut nbytes) = self.peekkey(key, force);
            self.buffstart -= 1;
            self.buffcount += 1;
            if meta_res == RES_KEY {
                if key.event == EVENT_REPEAT || key.event == EVENT_RELEASE {
                    // A repeat/release event carries its modifiers in its own sequence, so the
                    // ESC before it is an <Esc> press, not its Alt (Neovim ff75740e3d).
                    key.event = EVENT_PRESS;
                    self.emit_codepoint(i32::from(b0), key);
                    return (RES_KEY, 1);
                }
                key.modifiers |= MOD_ALT;
                nbytes += 1;
            }
            return (meta_res, nbytes);
        }

        if b0 < 0xa0 {
            self.emit_codepoint(i32::from(b0), key);
            return (RES_KEY, 1);
        }

        if (self.flags & FLAG_UTF8) != 0 {
            let (mut res, mut cp, mut nbytes) = parse_utf8(self.active_slice());
            if res == RES_AGAIN && force {
                cp = UNICODE_INVALID;
                nbytes = self.buffcount;
                res = RES_KEY;
            }
            key.kind = KeyKind::Unicode as i32;
            key.modifiers = 0;
            self.emit_codepoint(cp, key);
            return (res, nbytes);
        }

        key.kind = KeyKind::Unicode as i32;
        key.code = i32::from(b0);
        key.modifiers = 0;
        key.utf8 = [b0, 0, 0, 0, 0, 0, 0];
        (RES_KEY, 1)
    }

    pub(crate) fn getkey(&mut self, key: &mut Key) -> i32 {
        let (ret, nbytes) = self.peekkey(key, false);
        if ret == RES_KEY {
            self.eat_bytes(nbytes);
        } else if ret == RES_AGAIN {
            let _ = self.peekkey(key, true);
        }
        ret
    }

    pub(crate) fn getkey_force(&mut self, key: &mut Key) -> i32 {
        let (ret, nbytes) = self.peekkey(key, true);
        if ret == RES_KEY {
            self.eat_bytes(nbytes);
        }
        ret
    }

    pub(crate) fn interpret_mouse(&self, key: &Key) -> Option<MouseEvent> {
        csi::interpret_mouse(key)
    }

    #[cfg(test)]
    pub(crate) fn interpret_position(&self, key: &Key) -> Option<(i32, i32)> {
        csi::interpret_position(key)
    }

    pub(crate) fn interpret_modereport(&self, key: &Key) -> Option<(i32, i32, i32)> {
        csi::interpret_modereport(key)
    }

    pub(crate) fn interpret_string(&self, key: &Key) -> Option<&[u8]> {
        self.csi.interpret_string(key)
    }

    pub(crate) fn interpret_csi(&self, key: &Key) -> Option<(CsiParams<'_>, u32)> {
        if self.hightide == 0 || key.kind != KeyKind::UnknownCsi as i32 {
            return None;
        }
        csi::parse_csi(self.active_slice(), 0)
            .ok()
            .map(|(_, params, cmd)| (params, cmd))
    }

    pub(crate) fn get_keyname(&self, sym: i32) -> &'static str {
        if sym < 0 {
            return "UNKNOWN";
        }
        KEYNAMES.get(sym as usize).copied().unwrap_or("UNKNOWN")
    }

    #[cfg(test)]
    pub(crate) fn lookup_keyname<'a>(&self, s: &'a str) -> Option<(i32, &'a str)> {
        for (idx, &name) in KEYNAMES.iter().enumerate() {
            if let Some(rest) = s.strip_prefix(name) {
                return Some((idx as i32, rest));
            }
        }
        None
    }

    /// Format `key` into `buffer` (NUL-terminated if `buffer` is non-empty),
    /// returning the full untruncated length just like `termkey_strfkey` / `snprintf`.
    pub(crate) fn strfkey(&self, buffer: &mut [u8], key: &mut Key, format: i32) -> usize {
        let mut out = Vec::with_capacity(32);
        let mod_idx = usize::from((format & FORMAT_LONGMOD) != 0)
            + usize::from((format & FORMAT_ALTISMETA) != 0) * 2
            + usize::from((format & FORMAT_LOWERMOD) != 0) * 4;
        let mods = &MODNAMES[mod_idx];
        let wrap = (format & FORMAT_WRAPBRACKET) != 0
            && (key.kind != KeyKind::Unicode as i32 || key.modifiers != 0);
        let sep = if (format & FORMAT_SPACEMOD) != 0 {
            b' '
        } else {
            b'-'
        };

        if (format & FORMAT_CARETCTRL) != 0
            && key.kind == KeyKind::Unicode as i32
            && key.modifiers == MOD_CTRL
        {
            let cp = key.code;
            if (i32::from(b'a')..=i32::from(b'z')).contains(&cp) {
                if wrap {
                    out.push(b'<');
                }
                out.push(b'^');
                out.push((cp - 0x20) as u8);
                if wrap {
                    out.push(b'>');
                }
                return write_c_truncated(buffer, &out);
            }
            if (i32::from(b'@')..i32::from(b'A')).contains(&cp)
                || (i32::from(b'Z') + 1..=i32::from(b'_')).contains(&cp)
            {
                if wrap {
                    out.push(b'<');
                }
                out.push(b'^');
                out.push(cp as u8);
                if wrap {
                    out.push(b'>');
                }
                return write_c_truncated(buffer, &out);
            }
        }

        if wrap {
            out.push(b'<');
        }
        if (key.modifiers & MOD_ALT) != 0 {
            out.extend_from_slice(mods.alt.as_bytes());
            out.push(sep);
        }
        if (key.modifiers & MOD_CTRL) != 0 {
            out.extend_from_slice(mods.ctrl.as_bytes());
            out.push(sep);
        }
        if (key.modifiers & MOD_SHIFT) != 0 {
            out.extend_from_slice(mods.shift.as_bytes());
            out.push(sep);
        }

        match key.kind {
            k if k == KeyKind::Unicode as i32 => {
                if key.utf8[0] == 0 {
                    fill_utf8(key.code, &mut key.utf8);
                }
                let nul = key
                    .utf8
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(key.utf8.len());
                out.extend_from_slice(&key.utf8[..nul]);
            }
            k if k == KeyKind::Keysym as i32 => {
                let name = self.get_keyname(key.code);
                if (format & FORMAT_LOWERSPACE) != 0 {
                    push_camel_to_spaces(&mut out, name.as_bytes());
                } else {
                    out.extend_from_slice(name.as_bytes());
                }
            }
            k if k == KeyKind::Function as i32 => {
                out.push(if (format & FORMAT_LOWERSPACE) != 0 {
                    b'f'
                } else {
                    b'F'
                });
                push_i32(&mut out, key.code);
            }
            k if k == KeyKind::Mouse as i32 => {
                if let Some(m) = self.interpret_mouse(key) {
                    out.extend_from_slice(b"Mouse");
                    out.extend_from_slice(EVNAMES[m.event as usize].as_bytes());
                    out.push(b'(');
                    push_i32(&mut out, m.button);
                    out.push(b')');
                    if (format & FORMAT_MOUSE_POS) != 0 {
                        out.extend_from_slice(b" @ (");
                        push_i32(&mut out, m.col);
                        out.push(b',');
                        push_i32(&mut out, m.row);
                        out.push(b')');
                    }
                }
            }
            k if k == KeyKind::Position as i32 => out.extend_from_slice(b"Position"),
            k if k == KeyKind::ModeReport as i32 => {
                if let Some((initial, mode, value)) = self.interpret_modereport(key) {
                    out.extend_from_slice(b"Mode(");
                    if initial != 0 {
                        out.push(initial as u8);
                    }
                    push_i32(&mut out, mode);
                    out.push(b'=');
                    push_i32(&mut out, value);
                    out.push(b')');
                }
            }
            k if k == KeyKind::Dcs as i32 => out.extend_from_slice(b"DCS"),
            k if k == KeyKind::Osc as i32 => out.extend_from_slice(b"OSC"),
            k if k == KeyKind::Apc as i32 => out.extend_from_slice(b"APC"),
            k if k == KeyKind::UnknownCsi as i32 => {
                out.extend_from_slice(b"CSI ");
                out.push((key.code & 0xff) as u8);
            }
            _ => {}
        }

        if wrap {
            out.push(b'>');
        }

        write_c_truncated(buffer, &out)
    }
}

fn write_c_truncated(buffer: &mut [u8], src: &[u8]) -> usize {
    if !buffer.is_empty() {
        let copy_len = src.len().min(buffer.len() - 1);
        buffer[..copy_len].copy_from_slice(&src[..copy_len]);
        buffer[copy_len] = 0;
    }
    src.len()
}

fn push_camel_to_spaces(out: &mut Vec<u8>, src: &[u8]) {
    let mut prev_lower = false;
    for &b in src {
        if b.is_ascii_uppercase() && prev_lower {
            out.push(b' ');
        }
        prev_lower = b.is_ascii_lowercase();
        out.push(b.to_ascii_lowercase());
    }
}

fn push_i32(out: &mut Vec<u8>, val: i32) {
    use core::fmt::Write;
    let mut s = String::new();
    let _ = write!(&mut s, "{val}");
    out.extend_from_slice(s.as_bytes());
}

fn utf_char2len(cp: i32) -> usize {
    let c = cp as u32;
    if c < 0x80 {
        1
    } else if c < 0x800 {
        2
    } else if c < 0x10000 {
        3
    } else if c < 0x200000 {
        4
    } else if c < 0x4000000 {
        5
    } else {
        6
    }
}

pub(crate) fn fill_utf8(cp: i32, out: &mut [u8; 7]) -> usize {
    let c = cp as u32;
    let n = if cp < 0x80 {
        out[0] = c as u8;
        1
    } else if c < 0x800 {
        out[0] = (0xc0 | (c >> 6)) as u8;
        out[1] = (0x80 | (c & 0x3f)) as u8;
        2
    } else if c < 0x10000 {
        out[0] = (0xe0 | (c >> 12)) as u8;
        out[1] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        out[2] = (0x80 | (c & 0x3f)) as u8;
        3
    } else if c < 0x200000 {
        out[0] = (0xf0 | (c >> 18)) as u8;
        out[1] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        out[2] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        out[3] = (0x80 | (c & 0x3f)) as u8;
        4
    } else if c < 0x4000000 {
        out[0] = (0xf8 | (c >> 24)) as u8;
        out[1] = (0x80 | ((c >> 18) & 0x3f)) as u8;
        out[2] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        out[3] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        out[4] = (0x80 | (c & 0x3f)) as u8;
        5
    } else {
        out[0] = (0xfc | (c >> 30)) as u8;
        out[1] = (0x80 | ((c >> 24) & 0x3f)) as u8;
        out[2] = (0x80 | ((c >> 18) & 0x3f)) as u8;
        out[3] = (0x80 | ((c >> 12) & 0x3f)) as u8;
        out[4] = (0x80 | ((c >> 6) & 0x3f)) as u8;
        out[5] = (0x80 | (c & 0x3f)) as u8;
        6
    };
    out[n] = 0;
    n
}

fn parse_utf8(bytes: &[u8]) -> (i32, i32, usize) {
    let b0 = bytes[0];
    let (nbytes, mut cp) = if b0 < 0x80 {
        return (RES_KEY, i32::from(b0), 1);
    } else if b0 < 0xc0 {
        return (RES_KEY, UNICODE_INVALID, 1);
    } else if b0 < 0xe0 {
        (2usize, i32::from(b0 & 0x1f))
    } else if b0 < 0xf0 {
        (3usize, i32::from(b0 & 0x0f))
    } else if b0 < 0xf8 {
        (4usize, i32::from(b0 & 0x07))
    } else if b0 < 0xfc {
        (5usize, i32::from(b0 & 0x03))
    } else if b0 < 0xfe {
        (6usize, i32::from(b0 & 0x01))
    } else {
        return (RES_KEY, UNICODE_INVALID, 1);
    };

    for b in 1..nbytes {
        if b >= bytes.len() {
            return (RES_AGAIN, 0, 0);
        }
        let cb = bytes[b];
        if !(0x80..0xc0).contains(&cb) {
            return (RES_KEY, UNICODE_INVALID, b);
        }
        cp = (cp << 6) | i32::from(cb & 0x3f);
    }

    if nbytes > utf_char2len(cp) {
        cp = UNICODE_INVALID;
    }
    if (0xd800..=0xdfff).contains(&cp) || cp == 0xfffe || cp == 0xffff {
        cp = UNICODE_INVALID;
    }

    (RES_KEY, cp, nbytes)
}

#[cfg(test)]
mod golden;
