//! Terminal capability expansion on the native TPVAR array.
// Copyright (c) 2009, 2011, 2013 The NetBSD Foundation, Inc.
//
// This code is derived from software contributed to The NetBSD Foundation
// by Roy Marples.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions
// are met:
// 1. Redistributions of source code must retain the above copyright
//    notice, this list of conditions and the following disclaimer.
// 2. Redistributions in binary form must reproduce the above copyright
//    notice, this list of conditions and the following disclaimer in the
//    documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
// IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
// OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
// IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
// INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
// NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
// THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

pub(crate) mod entries;
mod reader;
mod retired;

use core::{
    ffi::{CStr, c_long, c_ulong},
    ptr,
    slice::Iter,
};

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(crate) struct Param {
    num: c_long,
    pub(crate) string: *const u8,
}

impl Param {
    pub(crate) const fn number(num: c_long) -> Self {
        Self {
            num,
            string: ptr::null(),
        }
    }
}

#[derive(Default)]
struct Stack {
    items: [Param; 20],
    len: usize,
}

impl Stack {
    fn push(&mut self, value: Param) -> Option<()> {
        *self.items.get_mut(self.len)? = value;
        self.len += 1;
        Some(())
    }

    fn pop(&mut self) -> Param {
        if self.len == 0 {
            return Param::number(0);
        }
        self.len -= 1;
        self.items[self.len]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FormatSpec {
    code: u8,
    width: usize,
    precision: Option<usize>,
    left_align: bool,
    alt_form: bool,
    space_sign: bool,
    zero_pad: bool,
}

struct Output<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> Output<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.len)
    }

    fn push_bytes(&mut self, bytes: &[u8]) -> Option<()> {
        if self.remaining() < bytes.len() + 1 {
            return None;
        }
        self.buf[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        Some(())
    }

    fn push_repeat(&mut self, byte: u8, count: usize) -> Option<()> {
        if self.remaining() < count + 1 {
            return None;
        }
        self.buf[self.len..self.len + count].fill(byte);
        self.len += count;
        Some(())
    }

    fn ochar(&mut self, c: u8) -> Option<()> {
        if self.remaining() < 2 {
            return None;
        }
        self.buf[self.len] = if c == 0 { 0x80 } else { c };
        self.len += 1;
        Some(())
    }

    fn onum(&mut self, spec: FormatSpec, num: c_long) -> Option<()> {
        let mut digits = [0u8; 32];
        let mut digit_len = 0usize;
        let (prefix, mag): (&[u8], c_ulong) = match spec.code {
            b'd' => {
                let sign: &[u8] = if num < 0 {
                    b"-"
                } else if spec.space_sign {
                    b" "
                } else {
                    b""
                };
                (sign, num.unsigned_abs())
            }
            b'o' => (b"", num as c_ulong),
            b'x' => (
                if spec.alt_form && num != 0 {
                    b"0x"
                } else {
                    b""
                },
                num as c_ulong,
            ),
            b'X' => (
                if spec.alt_form && num != 0 {
                    b"0X"
                } else {
                    b""
                },
                num as c_ulong,
            ),
            _ => return Some(()),
        };

        let (radix, hex_digits): (c_ulong, &[u8; 16]) = match spec.code {
            b'o' => (8, b"0123456789abcdef"),
            b'x' => (16, b"0123456789abcdef"),
            b'X' => (16, b"0123456789ABCDEF"),
            _ => (10, b"0123456789abcdef"),
        };

        if mag == 0 {
            if spec.precision != Some(0) || (spec.code == b'o' && spec.alt_form) {
                digits[0] = b'0';
                digit_len = 1;
            }
        } else {
            let mut v = mag;
            while v > 0 {
                digits[digit_len] = hex_digits[(v % radix) as usize];
                digit_len += 1;
                v /= radix;
            }
            digits[..digit_len].reverse();
        }

        let oct_alt_zero = spec.code == b'o'
            && spec.alt_form
            && mag != 0
            && spec.precision.unwrap_or(0) <= digit_len;
        let zero_prec = spec
            .precision
            .unwrap_or(0)
            .saturating_sub(digit_len)
            .max(usize::from(oct_alt_zero));
        let content_len = prefix.len() + zero_prec + digit_len;
        let pad = spec.width.saturating_sub(content_len);
        let use_zero_pad = spec.zero_pad && !spec.left_align && spec.precision.is_none();

        if self.remaining() < content_len + pad + 1 {
            return None;
        }
        if !spec.left_align && !use_zero_pad {
            self.push_repeat(b' ', pad)?;
        }
        self.push_bytes(prefix)?;
        if use_zero_pad {
            self.push_repeat(b'0', pad)?;
        }
        self.push_repeat(b'0', zero_prec)?;
        self.push_bytes(&digits[..digit_len])?;
        if spec.left_align {
            self.push_repeat(b' ', pad)?;
        }
        Some(())
    }

    fn string_bytes(&mut self, spec: FormatSpec, value: &[u8]) -> Option<()> {
        let slice = match spec.precision {
            Some(max_len) => &value[..value.len().min(max_len)],
            None => value,
        };
        let pad = spec.width.saturating_sub(slice.len());
        if self.remaining() < slice.len() + pad + 1 {
            return None;
        }
        if !spec.left_align {
            self.push_repeat(b' ', pad)?;
        }
        self.push_bytes(slice)?;
        if spec.left_align {
            self.push_repeat(b' ', pad)?;
        }
        Some(())
    }
}

fn conversion(input: &mut Iter<'_, u8>, mut code: u8) -> Option<FormatSpec> {
    let mut spec = FormatSpec::default();
    let mut width = None;
    let mut digits = 0usize;
    let mut allow_minus = false;
    loop {
        match code {
            b':' => allow_minus = true,
            b'0'..=b'9' => {
                if code == b'0' && digits == 0 && width.is_none() {
                    spec.zero_pad = true;
                }
                digits = digits * 10 + usize::from(code - b'0');
                if digits > 10000 {
                    break;
                }
            }
            b'#' | b' ' | b'.' | b'-' if code != b'-' || allow_minus => match code {
                b'#' => spec.alt_form = true,
                b' ' => spec.space_sign = true,
                b'-' => spec.left_align = true,
                b'.' => {
                    if width.is_some() {
                        break;
                    }
                    width = Some(digits);
                    digits = 0;
                }
                _ => {}
            },
            b'd' | b'o' | b'x' | b'X' | b'c' | b's' => break,
            _ => break,
        }
        code = *input.next()?;
    }
    spec.code = code;
    if let Some(w) = width {
        spec.width = w;
        spec.precision = Some(digits);
    } else {
        spec.width = digits;
    }
    Some(spec)
}

fn variable(input: &Iter<'_, u8>) -> Option<usize> {
    let c = *input.as_slice().first()?;
    match c {
        b'a'..=b'z' => Some(usize::from(c - b'a')),
        b'A'..=b'Z' => Some(26 + usize::from(c - b'A')),
        _ => None,
    }
}

fn skip_branch(input: &mut Iter<'_, u8>, stop_at_else: bool) {
    let mut depth = 0;
    while let Some(&c) = input.next() {
        if c == b'%' {
            match input.next() {
                Some(b'?') => depth += 1,
                Some(b';') if depth == 0 => break,
                Some(b';') => depth -= 1,
                Some(b'e') if stop_at_else && depth == 0 => break,
                _ => {}
            }
        }
    }
}

fn expand(out: &mut Output<'_>, text: &[u8], params: &mut [Param; 9]) -> Option<usize> {
    let mut input = text.iter();
    let mut stack = Stack::default();
    let mut variables = [0; 52];
    while let Some(&byte) = input.next() {
        if byte != b'%' {
            out.ochar(byte)?;
            continue;
        }
        let Some(&code) = input.next() else { break };
        if code == b'%' {
            out.ochar(b'%')?;
            continue;
        }
        let spec = conversion(&mut input, code)?;
        match spec.code {
            b'c' => out.ochar(stack.pop().num as u8)?,
            b's' => {
                let value = stack.pop().string;
                if !value.is_null() {
                    // SAFETY: non-null terminfo string parameters are NUL-terminated C strings.
                    let bytes = unsafe { CStr::from_ptr(value.cast()).to_bytes() };
                    out.string_bytes(spec, bytes)?;
                }
            }
            b'd' | b'o' | b'x' | b'X' => out.onum(spec, stack.pop().num)?,
            b'l' => {
                let string = stack.pop().string;
                let len = if string.is_null() {
                    0
                } else {
                    unsafe { CStr::from_ptr(string.cast()).to_bytes().len() as c_long }
                };
                stack.push(Param::number(len))?;
            }
            b'p' => {
                if let Some(&n @ b'1'..=b'9') = input.as_slice().first() {
                    input.next();
                    stack.push(params[usize::from(n - b'1')])?;
                }
            }
            // The native interpreter peeks at the variable name. The outer loop
            // subsequently emits that same byte as literal terminal output.
            b'P' => {
                let val = stack.pop().num;
                if let Some(slot) = variable(&input) {
                    variables[slot] = val;
                }
            }
            b'g' => {
                if let Some(slot) = variable(&input) {
                    stack.push(Param::number(variables[slot]))?;
                }
            }
            b'i' => {
                for p in &mut params[..2] {
                    p.num = p.num.wrapping_add(1);
                }
            }
            b'\'' => {
                let value = input.next().copied().unwrap_or(0);
                stack.push(Param::number(c_long::from(value)))?;
                input.find(|&&c| c == b'\'');
            }
            b'{' => {
                let mut n: c_long = 0;
                while let Some(&c @ b'0'..=b'9') = input.as_slice().first() {
                    input.next();
                    n = n.wrapping_mul(10).wrapping_add(c_long::from(c - b'0'));
                }
                stack.push(Param::number(n))?;
                input.find(|&&c| c == b'}');
            }
            b'!' | b'~' => {
                let a = stack.pop().num;
                stack.push(Param::number(if spec.code == b'!' {
                    c_long::from(a == 0)
                } else {
                    !a
                }))?;
            }
            b'+' | b'-' | b'*' | b'/' | b'm' | b'A' | b'O' | b'&' | b'|' | b'^' | b'=' | b'<'
            | b'>' => {
                let rhs = stack.pop().num;
                let lhs = stack.pop().num;
                let n = match spec.code {
                    b'+' => lhs.wrapping_add(rhs),
                    b'-' => lhs.wrapping_sub(rhs),
                    b'*' => lhs.wrapping_mul(rhs),
                    b'/' => {
                        if rhs == 0 {
                            0
                        } else {
                            lhs.wrapping_div(rhs)
                        }
                    }
                    b'm' => {
                        if rhs == 0 {
                            0
                        } else {
                            lhs.wrapping_rem(rhs)
                        }
                    }
                    b'A' => c_long::from(lhs != 0 && rhs != 0),
                    b'O' => c_long::from(lhs != 0 || rhs != 0),
                    b'&' => lhs & rhs,
                    b'|' => lhs | rhs,
                    b'^' => lhs ^ rhs,
                    b'=' => c_long::from(lhs == rhs),
                    b'<' => c_long::from(lhs < rhs),
                    _ => c_long::from(lhs > rhs),
                };
                stack.push(Param::number(n))?;
            }
            b't' if stack.pop().num == 0 => skip_branch(&mut input, true),
            b'e' => skip_branch(&mut input, false),
            _ => {}
        }
    }
    Some(out.len)
}

pub(crate) unsafe extern "C" fn terminfo_fmt(
    start: *mut u8,
    end: *mut u8,
    text: *const u8,
    params: *mut [Param; 9],
) -> usize {
    unsafe {
        let cap = end.offset_from_unsigned(start);
        let buf = core::slice::from_raw_parts_mut(start, cap);
        let mut out = Output::new(buf);
        expand(
            &mut out,
            CStr::from_ptr(text.cast()).to_bytes(),
            &mut *params,
        )
        .unwrap_or(0)
    }
}

#[cfg(test)]
mod terminfo_safe_tests {
    use super::*;

    fn fmt_num(spec_text: &[u8], num: c_long) -> Vec<u8> {
        let mut buf = [0u8; 64];
        let mut out = Output::new(&mut buf);
        let mut iter = spec_text.iter();
        let first = *iter.next().unwrap();
        let spec = conversion(&mut iter, first).unwrap();
        out.onum(spec, num).unwrap();
        let len = out.len;
        buf[..len].to_vec()
    }

    fn fmt_str(spec_text: &[u8], s: &[u8]) -> Vec<u8> {
        let mut buf = [0u8; 64];
        let mut out = Output::new(&mut buf);
        let mut iter = spec_text.iter();
        let first = *iter.next().unwrap();
        let spec = conversion(&mut iter, first).unwrap();
        out.string_bytes(spec, s).unwrap();
        let len = out.len;
        buf[..len].to_vec()
    }

    #[test]
    fn terminfo_ochar_maps_nul_and_bounds() {
        let mut buf = [0u8; 4];
        let mut out = Output::new(&mut buf);
        assert_eq!(out.ochar(b'A'), Some(()));
        assert_eq!(out.ochar(0), Some(()));
        assert_eq!(out.ochar(b'B'), Some(()));
        assert_eq!(out.ochar(b'C'), None);
        let len = out.len;
        assert_eq!(&buf[..len], &[b'A', 0x80, b'B']);
    }

    #[test]
    fn terminfo_onum_formats_decimal_octal_hex_flags() {
        assert_eq!(fmt_num(b"d", 42), b"42");
        assert_eq!(fmt_num(b"d", -7), b"-7");
        assert_eq!(fmt_num(b" d", 7), b" 7");
        assert_eq!(fmt_num(b" d", -7), b"-7");
        assert_eq!(fmt_num(b"05d", 42), b"00042");
        assert_eq!(fmt_num(b"05d", -42), b"-0042");
        assert_eq!(fmt_num(b":-5d", 42), b"42   ");
        assert_eq!(fmt_num(b".4d", 42), b"0042");
        assert_eq!(fmt_num(b".0d", 0), b"");
        assert_eq!(fmt_num(b"#o", 0), b"0");
        assert_eq!(fmt_num(b"#o", 8), b"010");
        assert_eq!(fmt_num(b"#.0o", 0), b"0");
        assert_eq!(fmt_num(b"#x", 0), b"0");
        assert_eq!(fmt_num(b"#x", 0x2a), b"0x2a");
        assert_eq!(fmt_num(b"#06X", 0x2a), b"0X002A");
        assert_eq!(
            fmt_num(b"d", c_long::MIN),
            c_long::MIN.to_string().as_bytes()
        );
    }

    #[test]
    fn terminfo_string_bytes_width_precision_align() {
        assert_eq!(fmt_str(b"s", b"hello"), b"hello");
        assert_eq!(fmt_str(b"7s", b"hi"), b"     hi");
        assert_eq!(fmt_str(b":-7s", b"hi"), b"hi     ");
        assert_eq!(fmt_str(b".3s", b"hello"), b"hel");
        assert_eq!(fmt_str(b"5.3s", b"hello"), b"  hel");
        assert_eq!(fmt_str(b":-5.3s", b"hello"), b"hel  ");
    }

    #[test]
    fn terminfo_expand_cup_and_branch() {
        let mut buf = [0u8; 64];
        let mut out = Output::new(&mut buf);
        let mut params = [Param::number(0); 9];
        params[0] = Param::number(4);
        params[1] = Param::number(9);
        let len = expand(&mut out, b"\x1b[%i%p1%d;%p2%dH", &mut params).unwrap();
        assert_eq!(&buf[..len], b"\x1b[5;10H");
    }
}
