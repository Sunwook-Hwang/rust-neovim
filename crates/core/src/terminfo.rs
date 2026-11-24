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
mod retired;

use core::{
    ffi::{CStr, c_int, c_long, c_ulong},
    ptr,
    slice::Iter,
};

unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, fmt: *const u8, ...) -> c_int;
}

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

struct Output {
    start: *mut u8,
    len: usize,
    cap: usize,
}

impl Output {
    fn ochar(&mut self, c: u8) -> Option<()> {
        if self.cap - self.len < 2 {
            return None;
        }
        unsafe {
            self.start
                .add(self.len)
                .write(if c == 0 { 0x80 } else { c });
        }
        self.len += 1;
        Some(())
    }

    fn onum(&mut self, fmt: &[u8; 64], code: u8, num: c_long, width: usize) -> Option<()> {
        let size = width.max(21) + 2;
        if self.cap - self.len < size {
            return None;
        }
        let buf = unsafe { self.start.add(self.len) };
        // The synthesized format contains a long conversion on every platform.
        let written = if code == b'd' {
            unsafe { snprintf(buf, size, fmt.as_ptr(), num) }
        } else {
            unsafe { snprintf(buf, size, fmt.as_ptr(), num as c_ulong) }
        };
        self.len += usize::try_from(written).ok()?;
        (self.len <= self.cap).then_some(())
    }

    fn string(&mut self, fmt: &[u8; 64], value: *const u8, width: usize) -> Option<()> {
        if !value.is_null() {
            let size = unsafe { CStr::from_ptr(value.cast()).to_bytes().len() }.max(width) + 1;
            if self.cap - self.len < size {
                return None;
            }
            let written = unsafe { snprintf(self.start.add(self.len), size, fmt.as_ptr(), value) };
            if written >= 0 {
                self.len += written as usize;
            }
        }
        Some(())
    }
}

fn conversion(input: &mut Iter<'_, u8>, mut code: u8, fmt: &mut [u8; 64]) -> Option<(u8, usize)> {
    let mut used = 1;
    fmt[0] = b'%';
    let mut width = None;
    let mut digits = 0;
    let mut allow_minus = false;
    loop {
        match code {
            b':' => allow_minus = true,
            b'0'..=b'9' => {
                digits = digits * 10 + usize::from(code - b'0');
                if digits > 10000 {
                    break;
                }
                *fmt.get_mut(used)? = code;
                used += 1;
            }
            b'#' | b' ' | b'.' | b'-' if code != b'-' || allow_minus => {
                if code == b'.' {
                    if width.is_some() {
                        break;
                    }
                    width = Some(digits);
                    digits = 0;
                }
                *fmt.get_mut(used)? = code;
                used += 1;
            }
            b'd' | b'o' | b'x' | b'X' | b'c' | b's' => {
                if !matches!(code, b'c' | b's') {
                    *fmt.get_mut(used)? = b'l';
                    used += 1;
                }
                *fmt.get_mut(used)? = code;
                used += 1;
                break;
            }
            _ => break,
        }
        code = *input.next()?;
    }
    *fmt.get_mut(used)? = 0;
    Some((code, digits.max(width.unwrap_or(0))))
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

fn expand(out: &mut Output, text: &[u8], params: &mut [Param; 9]) -> Option<usize> {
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
        let mut fmt = [0; 64];
        let (code, width) = conversion(&mut input, code, &mut fmt)?;
        match code {
            b'c' => out.ochar(stack.pop().num as u8)?,
            b's' => out.string(&fmt, stack.pop().string, width)?,
            b'd' | b'o' | b'x' | b'X' => out.onum(&fmt, code, stack.pop().num, width)?,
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
                stack.push(Param::number(if code == b'!' {
                    c_long::from(a == 0)
                } else {
                    !a
                }))?;
            }
            b'+' | b'-' | b'*' | b'/' | b'm' | b'A' | b'O' | b'&' | b'|' | b'^' | b'=' | b'<'
            | b'>' => {
                let rhs = stack.pop().num;
                let lhs = stack.pop().num;
                let n = match code {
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

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn terminfo_fmt(
    start: *mut u8,
    end: *mut u8,
    text: *const u8,
    params: *mut [Param; 9],
) -> usize {
    unsafe {
        let cap = end.offset_from_unsigned(start);
        let mut out = Output { start, len: 0, cap };
        expand(
            &mut out,
            CStr::from_ptr(text.cast()).to_bytes(),
            &mut *params,
        )
        .unwrap_or(0)
    }
}
