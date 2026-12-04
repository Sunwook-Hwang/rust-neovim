// Ported from libtermkey driver-csi.c (https://github.com/neovim/libtermkey).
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

//! Safe Rust CSI / SS3 / control-string driver (port of `driver-csi.c`).

use super::{
    EVENT_PRESS, EVENT_RELEASE, EVENT_REPEAT, EVENT_UNKNOWN, FLAG_CONVERTKP, Key, KeyInfo, KeyKind,
    KeySym, MOD_ALT, MOD_SHIFT, MouseEvent, MouseKind, RES_AGAIN, RES_EOF, RES_ERROR, RES_KEY,
    RES_NONE, TermKey,
};

/// Fixed-capacity stack buffer for CSI subparameters (up to 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SubParams {
    items: [i32; 8],
    len: usize,
}

impl SubParams {
    #[inline]
    fn push(&mut self, value: i32) {
        if self.len < self.items.len() {
            self.items[self.len] = value;
            self.len += 1;
        }
    }

    #[inline]
    pub(crate) fn as_slice(&self) -> &[i32] {
        &self.items[..self.len]
    }
}

impl core::ops::Deref for SubParams {
    type Target = [i32];

    #[inline]
    fn deref(&self) -> &[i32] {
        self.as_slice()
    }
}

/// Fixed-capacity stack buffer for parsed CSI parameters (capped at 16, matching `libtermkey`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CsiParams<'a> {
    items: [CsiParam<'a>; 16],
    len: usize,
}

impl<'a> CsiParams<'a> {
    #[inline]
    fn push(&mut self, param: CsiParam<'a>) {
        if self.len < self.items.len() {
            self.items[self.len] = param;
            self.len += 1;
        }
    }

    #[inline]
    pub(crate) fn as_slice(&self) -> &[CsiParam<'a>] {
        &self.items[..self.len]
    }
}

impl<'a> core::ops::Deref for CsiParams<'a> {
    type Target = [CsiParam<'a>];

    #[inline]
    fn deref(&self) -> &[CsiParam<'a>] {
        self.as_slice()
    }
}

/// A single CSI parameter slice borrowed directly from the input buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CsiParam<'a> {
    pub(crate) bytes: Option<&'a [u8]>,
}

impl CsiParam<'_> {
    pub(crate) fn interpret(&self, max_subparams: usize) -> Option<(i32, SubParams)> {
        let Some(bytes) = self.bytes else {
            return Some((-1, SubParams::default()));
        };
        let cap = max_subparams.min(8);
        let mut main_val: i32 = 0;
        let mut subparams = SubParams::default();
        let mut arg: i32 = 0;
        let mut count: usize = 0;
        for &c in bytes {
            if count > cap {
                break;
            }
            if c == b':' {
                if count == 0 {
                    main_val = arg;
                } else {
                    subparams.push(arg);
                }
                arg = 0;
                count += 1;
                continue;
            }
            if !c.is_ascii_digit() {
                return None;
            }
            arg = arg.wrapping_mul(10).wrapping_add(i32::from(c - b'0'));
        }
        if count == 0 {
            main_val = arg;
        } else if count <= cap {
            subparams.push(arg);
        }
        Some((main_val, subparams))
    }
}

pub(crate) struct CsiDriver {
    saved_string_id: i32,
    saved_string: Vec<u8>,
}

impl CsiDriver {
    pub(crate) fn new() -> Self {
        Self {
            saved_string_id: 0,
            saved_string: Vec::new(),
        }
    }

    pub(crate) fn interpret_string(&self, key: &Key) -> Option<&[u8]> {
        if !matches!(
            key.kind,
            k if k == KeyKind::Dcs as i32
                || k == KeyKind::Osc as i32
                || k == KeyKind::Apc as i32
        ) {
            return None;
        }
        if self.saved_string_id != key.code {
            return None;
        }
        Some(&self.saved_string)
    }
}

#[inline]
pub(crate) fn key_get_linecol(key: &Key) -> (i32, i32) {
    let bytes = key.code.to_ne_bytes();
    let col = i32::from(bytes[1]) | (i32::from(bytes[3] & 0x0f) << 8);
    let line = i32::from(bytes[2]) | (i32::from(bytes[3] & 0x70) << 4);
    (line, col)
}

#[inline]
pub(crate) fn key_set_linecol(key: &mut Key, a: i32, b: i32) {
    let a = a.min(0xfff);
    let b = b.min(0x7ff);
    let mut bytes = key.code.to_ne_bytes();
    bytes[1] = (a & 0x0ff) as u8;
    bytes[2] = (b & 0x0ff) as u8;
    bytes[3] = (((a & 0xf00) >> 8) | ((b & 0x300) >> 4)) as u8;
    key.code = i32::from_ne_bytes(bytes);
}

pub(crate) fn interpret_mouse(key: &Key) -> Option<MouseEvent> {
    if key.kind != KeyKind::Mouse as i32 {
        return None;
    }
    let (row, col) = key_get_linecol(key);
    let bytes = key.code.to_ne_bytes();
    let raw_code = bytes[0];
    let drag = (raw_code & 0x20) != 0;
    let code = raw_code & !0x3c;
    let (mut event, button) = match code {
        0..=2 => (
            if drag {
                MouseKind::Drag
            } else {
                MouseKind::Press
            },
            i32::from(code) + 1,
        ),
        3 => (MouseKind::Release, 0),
        64..=67 => (
            if drag {
                MouseKind::Drag
            } else {
                MouseKind::Press
            },
            i32::from(code) + 4 - 64,
        ),
        128..=129 => (
            if drag {
                MouseKind::Drag
            } else {
                MouseKind::Press
            },
            i32::from(code) + 8 - 128,
        ),
        _ => (MouseKind::Unknown, 0),
    };
    if (bytes[3] & 0x80) != 0 {
        event = MouseKind::Release;
    }
    Some(MouseEvent {
        event,
        button,
        row,
        col,
    })
}

#[cfg(test)]
pub(crate) fn interpret_position(key: &Key) -> Option<(i32, i32)> {
    if key.kind != KeyKind::Position as i32 {
        return None;
    }
    Some(key_get_linecol(key))
}

pub(crate) fn interpret_modereport(key: &Key) -> Option<(i32, i32, i32)> {
    if key.kind != KeyKind::ModeReport as i32 {
        return None;
    }
    let bytes = key.code.to_ne_bytes();
    let initial = i32::from(bytes[0]);
    let mode = (i32::from(bytes[1]) << 8) | i32::from(bytes[2]);
    let value = i32::from(bytes[3]);
    Some((initial, mode, value))
}

fn parse_key_event(n: i32) -> i32 {
    match n {
        1 => EVENT_PRESS,
        2 => EVENT_REPEAT,
        3 => EVENT_RELEASE,
        _ => EVENT_UNKNOWN,
    }
}

fn csi_ss3_info(cmd: u8) -> KeyInfo {
    match cmd {
        b'A' => KeyInfo::sym(KeySym::Up),
        b'B' => KeyInfo::sym(KeySym::Down),
        b'C' => KeyInfo::sym(KeySym::Right),
        b'D' => KeyInfo::sym(KeySym::Left),
        b'E' => KeyInfo::sym(KeySym::Begin),
        b'F' => KeyInfo::sym(KeySym::End),
        b'H' => KeyInfo::sym(KeySym::Home),
        b'P' => KeyInfo::func(1),
        b'Q' => KeyInfo::func(2),
        b'R' => KeyInfo::func(3),
        b'S' => KeyInfo::func(4),
        b'Z' => KeyInfo {
            kind: KeyKind::Keysym as i32,
            sym: KeySym::Tab as i32,
            modifier_mask: MOD_SHIFT,
            modifier_set: MOD_SHIFT,
        },
        _ => KeyInfo::unknown(),
    }
}

fn ss3_kp_info(cmd: u8) -> (KeyInfo, u8) {
    match cmd {
        b'M' => (KeyInfo::sym(KeySym::KpEnter), 0),
        b'X' => (KeyInfo::sym(KeySym::KpEquals), b'='),
        b'j' => (KeyInfo::sym(KeySym::KpMult), b'*'),
        b'k' => (KeyInfo::sym(KeySym::KpPlus), b'+'),
        b'l' => (KeyInfo::sym(KeySym::KpComma), b','),
        b'm' => (KeyInfo::sym(KeySym::KpMinus), b'-'),
        b'n' => (KeyInfo::sym(KeySym::KpPeriod), b'.'),
        b'o' => (KeyInfo::sym(KeySym::KpDiv), b'/'),
        b'p' => (KeyInfo::sym(KeySym::Kp0), b'0'),
        b'q' => (KeyInfo::sym(KeySym::Kp1), b'1'),
        b'r' => (KeyInfo::sym(KeySym::Kp2), b'2'),
        b's' => (KeyInfo::sym(KeySym::Kp3), b'3'),
        b't' => (KeyInfo::sym(KeySym::Kp4), b'4'),
        b'u' => (KeyInfo::sym(KeySym::Kp5), b'5'),
        b'v' => (KeyInfo::sym(KeySym::Kp6), b'6'),
        b'w' => (KeyInfo::sym(KeySym::Kp7), b'7'),
        b'x' => (KeyInfo::sym(KeySym::Kp8), b'8'),
        b'y' => (KeyInfo::sym(KeySym::Kp9), b'9'),
        _ => (KeyInfo::unknown(), 0),
    }
}

fn csifunc_info(number: i32) -> KeyInfo {
    match number {
        1 => KeyInfo::sym(KeySym::Find),
        2 => KeyInfo::sym(KeySym::Insert),
        3 => KeyInfo::sym(KeySym::Delete),
        4 => KeyInfo::sym(KeySym::Select),
        5 => KeyInfo::sym(KeySym::PageUp),
        6 => KeyInfo::sym(KeySym::PageDown),
        7 => KeyInfo::sym(KeySym::Home),
        8 => KeyInfo::sym(KeySym::End),
        11 => KeyInfo::func(1),
        12 => KeyInfo::func(2),
        13 => KeyInfo::func(3),
        14 => KeyInfo::func(4),
        15 => KeyInfo::func(5),
        17 => KeyInfo::func(6),
        18 => KeyInfo::func(7),
        19 => KeyInfo::func(8),
        20 => KeyInfo::func(9),
        21 => KeyInfo::func(10),
        23 => KeyInfo::func(11),
        24 => KeyInfo::func(12),
        25 => KeyInfo::func(13),
        26 => KeyInfo::func(14),
        28 => KeyInfo::func(15),
        29 => KeyInfo::func(16),
        31 => KeyInfo::func(17),
        32 => KeyInfo::func(18),
        33 => KeyInfo::func(19),
        34 => KeyInfo::func(20),
        _ => KeyInfo::unknown(),
    }
}

pub(crate) fn parse_csi(buf: &[u8], introlen: usize) -> Result<(usize, CsiParams<'_>, u32), i32> {
    let mut csi_end = introlen;
    while csi_end < buf.len() {
        if (0x40..0x80).contains(&buf[csi_end]) {
            break;
        }
        csi_end += 1;
    }
    if csi_end >= buf.len() {
        return Err(RES_AGAIN);
    }

    let mut command = u32::from(buf[csi_end]);
    let mut p = introlen;
    if p < buf.len() && (b'<'..=b'?').contains(&buf[p]) {
        command |= u32::from(buf[p]) << 8;
        p += 1;
    }

    let mut params = CsiParams::default();
    let mut start: Option<usize> = None;

    while p < csi_end {
        let c = buf[p];
        if (b'0'..b';').contains(&c) {
            if start.is_none() {
                start = Some(p);
            }
        } else if c == b';' {
            if let Some(s) = start.take() {
                params.push(CsiParam {
                    bytes: Some(&buf[s..p]),
                });
            } else {
                params.push(CsiParam { bytes: None });
            }
            if params.len() >= 16 {
                break;
            }
        } else if (0x20..=0x2f).contains(&c) {
            command |= u32::from(c) << 16;
            break;
        }
        p += 1;
    }

    if let Some(s) = start {
        params.push(CsiParam {
            bytes: Some(&buf[s..p]),
        });
    }

    Ok((csi_end + 1, params, command))
}

fn handle_csi_ss3_full(key: &mut Key, cmd: u32, params: &[CsiParam]) -> i32 {
    if params.len() > 1 && params[1].bytes.is_some() {
        let Some((arg, subs)) = params[1].interpret(1) else {
            return RES_ERROR;
        };
        if let Some(&sub) = subs.first() {
            key.event = parse_key_event(sub);
            if key.event == EVENT_UNKNOWN {
                return RES_NONE;
            }
        }
        key.modifiers = arg.wrapping_sub(1);
    } else {
        key.modifiers = 0;
    }
    let idx = cmd as i32 - 0x40;
    if !(0..64).contains(&idx) {
        return RES_NONE;
    }
    let info = csi_ss3_info(cmd as u8);
    key.kind = info.kind;
    key.code = info.sym;
    key.modifiers &= !info.modifier_mask;
    key.modifiers |= info.modifier_set;
    if key.code == KeySym::Unknown as i32 {
        RES_NONE
    } else {
        RES_KEY
    }
}

fn handle_csifunc(tk: &TermKey, key: &mut Key, params: &[CsiParam]) -> i32 {
    if params.is_empty() {
        return RES_NONE;
    }
    if params.len() > 1 && params[1].bytes.is_some() {
        let Some((arg1, subs)) = params[1].interpret(1) else {
            return RES_ERROR;
        };
        if let Some(&sub) = subs.first() {
            key.event = parse_key_event(sub);
            if key.event == EVENT_UNKNOWN {
                return RES_NONE;
            }
        }
        key.modifiers = arg1.wrapping_sub(1);
    } else {
        key.modifiers = 0;
    }

    key.kind = KeyKind::Keysym as i32;
    let Some((arg0, _)) = params[0].interpret(0) else {
        return RES_ERROR;
    };

    if arg0 == 27 && params.len() > 2 && params[2].bytes.is_some() {
        let Some((arg2, _)) = params[2].interpret(0) else {
            return RES_ERROR;
        };
        let mod_bits = key.modifiers;
        tk.emit_codepoint(arg2, key);
        key.modifiers |= mod_bits;
    } else {
        let info = csifunc_info(arg0);
        key.kind = info.kind;
        key.code = info.sym;
        key.modifiers &= !info.modifier_mask;
        key.modifiers |= info.modifier_set;
    }

    if key.code == KeySym::Unknown as i32 {
        RES_NONE
    } else {
        RES_KEY
    }
}

fn handle_csi_u(tk: &TermKey, key: &mut Key, cmd: u32, params: &[CsiParam]) -> i32 {
    if cmd != u32::from(b'u') {
        return RES_NONE;
    }
    if params.is_empty() {
        return RES_NONE;
    }
    if params.len() > 1 && params[1].bytes.is_some() {
        let Some((arg1, subs)) = params[1].interpret(1) else {
            return RES_ERROR;
        };
        if let Some(&sub) = subs.first() {
            key.event = parse_key_event(sub);
            if key.event == EVENT_UNKNOWN {
                return RES_NONE;
            }
        }
        key.modifiers = arg1.wrapping_sub(1);
    } else {
        key.modifiers = 0;
    }

    let Some((arg0, _)) = params[0].interpret(0) else {
        return RES_ERROR;
    };
    let mod_bits = key.modifiers;
    key.kind = KeyKind::Keysym as i32;
    tk.emit_codepoint(arg0, key);
    key.modifiers |= mod_bits;
    RES_KEY
}

fn handle_csi_m(key: &mut Key, cmd: u32, params: &[CsiParam]) -> i32 {
    let initial = cmd >> 8;
    let low = (cmd & 0xff) as u8;
    if !matches!(low, b'M' | b'm') {
        return RES_NONE;
    }
    if params.len() < 3 {
        return RES_NONE;
    }
    let mut args = [0i32; 3];
    for (i, slot) in args.iter_mut().enumerate() {
        let Some((v, _)) = params[i].interpret(0) else {
            return RES_ERROR;
        };
        *slot = v;
    }
    if initial == 0 || initial == u32::from(b'<') {
        key.kind = KeyKind::Mouse as i32;
        let b0 = args[0] as u8;
        key.modifiers = i32::from((b0 & 0x1c) >> 2);
        let mut bytes = [0u8; 4];
        bytes[0] = b0 & !0x1c;
        key.code = i32::from_ne_bytes(bytes);
        key_set_linecol(key, args[1], args[2]);
        if initial == u32::from(b'<') && low == b'm' {
            let mut bytes = key.code.to_ne_bytes();
            bytes[3] |= 0x80;
            key.code = i32::from_ne_bytes(bytes);
        }
        return RES_KEY;
    }
    RES_NONE
}

fn handle_csi_r(key: &mut Key, cmd: u32, params: &[CsiParam]) -> i32 {
    if cmd == (u32::from(b'R') | (u32::from(b'?') << 8)) {
        if params.len() < 2 {
            return RES_NONE;
        }
        let Some((arg0, _)) = params[0].interpret(0) else {
            return RES_ERROR;
        };
        let Some((arg1, _)) = params[1].interpret(0) else {
            return RES_ERROR;
        };
        key.kind = KeyKind::Position as i32;
        key.code = 0;
        key_set_linecol(key, arg1, arg0);
        return RES_KEY;
    }
    handle_csi_ss3_full(key, cmd, params)
}

fn handle_csi_y(key: &mut Key, cmd: u32, params: &[CsiParam]) -> i32 {
    let ansi_y = u32::from(b'y') | (u32::from(b'$') << 16);
    let dec_y = ansi_y | (u32::from(b'?') << 8);
    if cmd != ansi_y && cmd != dec_y {
        return RES_NONE;
    }
    if params.len() < 2 {
        return RES_NONE;
    }
    let Some((arg0, _)) = params[0].interpret(0) else {
        return RES_ERROR;
    };
    let Some((arg1, _)) = params[1].interpret(0) else {
        return RES_ERROR;
    };
    key.kind = KeyKind::ModeReport as i32;
    let bytes = [
        ((cmd >> 8) & 0xff) as u8,
        ((arg0 >> 8) & 0xff) as u8,
        (arg0 & 0xff) as u8,
        (arg1 & 0xff) as u8,
    ];
    key.code = i32::from_ne_bytes(bytes);
    RES_KEY
}

fn peekkey_csi_csi(tk: &mut TermKey, introlen: usize, key: &mut Key, force: bool) -> (i32, usize) {
    let parsed = parse_csi(tk.active_slice(), introlen);
    let (csi_len, params, cmd) = match parsed {
        Ok(v) => v,
        Err(RES_AGAIN) => {
            if !force {
                return (RES_AGAIN, 0);
            }
            tk.emit_codepoint(i32::from(b'['), key);
            key.modifiers |= MOD_ALT;
            return (RES_KEY, introlen);
        }
        Err(e) => return (e, 0),
    };

    if cmd == u32::from(b'M') && params.len() < 3 {
        let slice = &tk.active_slice()[csi_len..];
        let (mouse_res, mouse_n) = TermKey::peekkey_mouse(slice, key);
        if mouse_res == RES_KEY {
            return (RES_KEY, mouse_n + csi_len);
        }
        return (mouse_res, 0);
    }

    let low = (cmd & 0xff) as u8;
    let result = match low {
        b'A'..=b'F' | b'H' | b'P' | b'Q' | b'S' | b'Z' => handle_csi_ss3_full(key, cmd, &params),
        b'R' => handle_csi_r(key, cmd, &params),
        b'~' => handle_csifunc(tk, key, &params),
        b'u' => handle_csi_u(tk, key, cmd, &params),
        b'M' | b'm' => handle_csi_m(key, cmd, &params),
        b'y' => handle_csi_y(key, cmd, &params),
        _ => RES_NONE,
    };

    if result == RES_NONE {
        key.kind = KeyKind::UnknownCsi as i32;
        key.code = cmd as i32;
        key.modifiers = 0;
        tk.hightide = csi_len - introlen;
        return (RES_KEY, introlen);
    }

    (result, csi_len)
}

fn peekkey_ss3(tk: &TermKey, introlen: usize, key: &mut Key, force: bool) -> (i32, usize) {
    let buf = tk.active_slice();
    if buf.len() < introlen + 1 {
        if !force {
            return (RES_AGAIN, 0);
        }
        tk.emit_codepoint(i32::from(b'O'), key);
        key.modifiers |= MOD_ALT;
        return (RES_KEY, buf.len());
    }
    let cmd = buf[introlen];
    if !(0x40..0x80).contains(&cmd) {
        return (RES_NONE, 0);
    }
    let info = csi_ss3_info(cmd);
    key.kind = info.kind;
    key.code = info.sym;
    key.modifiers = info.modifier_set;

    if key.code == KeySym::Unknown as i32 {
        let (kp_info, kpalt) = ss3_kp_info(cmd);
        if (tk.flags & FLAG_CONVERTKP) != 0 && kpalt != 0 {
            key.kind = KeyKind::Unicode as i32;
            key.code = i32::from(kpalt);
            key.modifiers = 0;
            key.utf8 = [kpalt, 0, 0, 0, 0, 0, 0];
        } else {
            key.kind = kp_info.kind;
            key.code = kp_info.sym;
            key.modifiers = kp_info.modifier_set;
        }
    }

    if key.code == KeySym::Unknown as i32 {
        return (RES_NONE, 0);
    }
    (RES_KEY, introlen + 1)
}

fn peekkey_ctrlstring(tk: &mut TermKey, introlen: usize, key: &mut Key) -> (i32, usize) {
    let buf = tk.active_slice();
    let mut str_end = introlen;
    while str_end < buf.len() {
        let b = buf[str_end];
        if b == 0x07 || b == 0x9c {
            break;
        }
        if b == 0x1b && (str_end + 1) < buf.len() && buf[str_end + 1] == 0x5c {
            break;
        }
        str_end += 1;
    }
    if str_end >= buf.len() {
        return (RES_AGAIN, 0);
    }

    let nbytes = str_end + 1 + usize::from(buf[str_end] == 0x1b);
    let intro_kind = buf[introlen - 1] & 0x1f;
    let payload = buf[introlen..str_end].to_vec();

    tk.csi.saved_string_id = tk.csi.saved_string_id.wrapping_add(1);
    tk.csi.saved_string = payload;

    key.kind = match intro_kind {
        0x10 => KeyKind::Dcs as i32,
        0x1d => KeyKind::Osc as i32,
        0x1f => KeyKind::Apc as i32,
        _ => return (RES_NONE, 0),
    };
    key.code = tk.csi.saved_string_id;
    key.modifiers = 0;
    (RES_KEY, nbytes)
}

pub(crate) fn peekkey_csi(tk: &mut TermKey, key: &mut Key, force: bool) -> (i32, usize) {
    let buf = tk.active_slice();
    if buf.is_empty() {
        return (if tk.is_closed { RES_EOF } else { RES_NONE }, 0);
    }
    match buf[0] {
        0x1b => {
            if buf.len() < 2 {
                return (RES_NONE, 0);
            }
            match buf[1] {
                0x4f => peekkey_ss3(tk, 2, key, force),
                0x50 | 0x5d | 0x5f => peekkey_ctrlstring(tk, 2, key),
                0x5b => peekkey_csi_csi(tk, 2, key, force),
                _ => (RES_NONE, 0),
            }
        }
        0x8f => peekkey_ss3(tk, 1, key, force),
        0x90 | 0x9d => peekkey_ctrlstring(tk, 1, key),
        0x9b => peekkey_csi_csi(tk, 1, key, force),
        _ => (RES_NONE, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_csi_borrows_and_caps_params_without_heap_alloc() {
        let (len, params, cmd) = parse_csi(b"\x1b[1;5:2A", 2).expect("csi");
        assert_eq!(len, 8);
        assert_eq!(cmd, u32::from(b'A'));
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].bytes, Some(&b"1"[..]));
        assert_eq!(params[1].bytes, Some(&b"5:2"[..]));
        let (main, subs) = params[1].interpret(1).expect("interpret");
        assert_eq!(main, 5);
        assert_eq!(subs.as_slice(), &[2]);

        // Empty parameters yield None bytes -> main value -1, no subparams.
        let (_, empty_params, _) = parse_csi(b"\x1b[;3~", 2).expect("empty param");
        assert_eq!(empty_params.len(), 2);
        assert_eq!(empty_params[0].interpret(1).expect("p0").0, -1);
        assert_eq!(empty_params[1].interpret(1).expect("p1").0, 3);

        // Parameter count is capped at 16 (matching libtermkey).
        let many = b"\x1b[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18m";
        let (many_len, many_params, many_cmd) = parse_csi(many, 2).expect("many");
        assert_eq!(many_len, many.len());
        assert_eq!(many_cmd, u32::from(b'm'));
        assert_eq!(many_params.len(), 16);
        assert_eq!(many_params[0].interpret(0).expect("first").0, 1);
        assert_eq!(many_params[15].interpret(0).expect("sixteenth").0, 16);

        // Subparameters capped cleanly at 8.
        let p = CsiParam {
            bytes: Some(b"10:1:2:3:4:5:6:7:8:9"),
        };
        let (v, s) = p.interpret(8).expect("subparams");
        assert_eq!(v, 10);
        assert_eq!(s.as_slice(), &[1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
