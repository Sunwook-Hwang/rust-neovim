// Pure-Rust port of `upstream/neovim/src/xdiff/xutils.c`.
//
// LibXDiff by Davide Libenzi ( File Differential Library )
// Copyright (C) 2003  Davide Libenzi
//
// This library is free software; you can redistribute it and/or
// modify it under the terms of the GNU Lesser General Public
// License as published by the Free Software Foundation; either
// version 2.1 of the License, or (at your option) any later version.
//
// This library is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// Lesser General Public License for more details.
//
// You should have received a copy of the GNU Lesser General Public
// License along with this library; if not, see
// <http://www.gnu.org/licenses/>.
//
// Davide Libenzi <davidel@xmailserver.org>

use crate::{
    Params, XDF_IGNORE_CR_AT_EOL, XDF_IGNORE_WHITESPACE, XDF_IGNORE_WHITESPACE_AT_EOL,
    XDF_IGNORE_WHITESPACE_CHANGE, XDF_WHITESPACE_FLAGS, XdfEnv,
};

#[inline]
pub(crate) fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

#[inline]
pub(crate) fn hash_long(v: u64, b: u32) -> usize {
    let add = v.wrapping_add(v >> b);
    let mask = (1u64 << b).wrapping_sub(1);
    (add & mask) as usize
}

pub(crate) fn bogosqrt(mut n: isize) -> isize {
    let mut i: isize = 1;
    while n > 0 {
        n >>= 2;
        i <<= 1;
    }
    i
}

pub(crate) fn hashbits(size: usize) -> u32 {
    let size = size as u32;
    let mut val: u32 = 1;
    let mut bits: u32 = 0;
    while val < size && bits < 32 {
        val <<= 1;
        bits += 1;
    }
    if bits != 0 { bits } else { 1 }
}

pub(crate) fn blankline(line: &[u8], flags: u64) -> bool {
    if (flags & XDF_WHITESPACE_FLAGS) == 0 {
        return line.len() <= 1;
    }
    line.iter().all(|&b| is_space(b))
}

fn ends_with_optional_cr(l: &[u8], i: usize) -> bool {
    let mut s = l.len();
    let complete = s > 0 && l[s - 1] == b'\n';
    if complete {
        s -= 1;
    }
    if s == i {
        return true;
    }
    if complete && s == i + 1 && l[i] == b'\r' {
        return true;
    }
    false
}

pub(crate) fn recmatch(l1: &[u8], l2: &[u8], flags: u64) -> bool {
    if l1 == l2 {
        return true;
    }
    if (flags & XDF_WHITESPACE_FLAGS) == 0 {
        return false;
    }

    let s1 = l1.len();
    let s2 = l2.len();
    let mut i1 = 0usize;
    let mut i2 = 0usize;

    if (flags & XDF_IGNORE_WHITESPACE) != 0 {
        loop {
            while i1 < s1 && is_space(l1[i1]) {
                i1 += 1;
            }
            while i2 < s2 && is_space(l2[i2]) {
                i2 += 1;
            }
            if i1 >= s1 || i2 >= s2 {
                break;
            }
            if l1[i1] != l2[i2] {
                return false;
            }
            i1 += 1;
            i2 += 1;
        }
    } else if (flags & XDF_IGNORE_WHITESPACE_CHANGE) != 0 {
        while i1 < s1 && i2 < s2 {
            if is_space(l1[i1]) && is_space(l2[i2]) {
                while i1 < s1 && is_space(l1[i1]) {
                    i1 += 1;
                }
                while i2 < s2 && is_space(l2[i2]) {
                    i2 += 1;
                }
                continue;
            }
            if l1[i1] != l2[i2] {
                return false;
            }
            i1 += 1;
            i2 += 1;
        }
    } else if (flags & XDF_IGNORE_WHITESPACE_AT_EOL) != 0 {
        while i1 < s1 && i2 < s2 && l1[i1] == l2[i2] {
            i1 += 1;
            i2 += 1;
        }
    } else if (flags & XDF_IGNORE_CR_AT_EOL) != 0 {
        while i1 < s1 && i2 < s2 && l1[i1] == l2[i2] {
            i1 += 1;
            i2 += 1;
        }
        return ends_with_optional_cr(l1, i1) && ends_with_optional_cr(l2, i2);
    }

    if i1 < s1 {
        while i1 < s1 && is_space(l1[i1]) {
            i1 += 1;
        }
        if s1 != i1 {
            return false;
        }
    }
    if i2 < s2 {
        while i2 < s2 && is_space(l2[i2]) {
            i2 += 1;
        }
        return s2 == i2;
    }
    true
}

#[inline]
fn char_to_ulong(b: u8) -> u64 {
    // Match C's `(unsigned long)(*ptr)` on signed-char platforms (macOS/x86_64/arm64).
    (b as i8) as u64
}

fn hash_record_with_whitespace(data: &[u8], start: usize, flags: u64) -> (u64, usize) {
    let mut ha: u64 = 5381;
    let top = data.len();
    let mut ptr = start;
    let cr_at_eol_only = (flags & XDF_WHITESPACE_FLAGS) == XDF_IGNORE_CR_AT_EOL;

    while ptr < top && data[ptr] != b'\n' {
        if cr_at_eol_only {
            if data[ptr] == b'\r' && ptr + 1 < top && data[ptr + 1] == b'\n' {
                ptr += 1;
                continue;
            }
        } else if is_space(data[ptr]) {
            let mut ptr2 = ptr;
            while ptr + 1 < top && is_space(data[ptr + 1]) && data[ptr + 1] != b'\n' {
                ptr += 1;
            }
            let at_eol = top <= ptr + 1 || data[ptr + 1] == b'\n';
            if (flags & XDF_IGNORE_WHITESPACE) != 0 {
                // ignore all whitespace
            } else if (flags & XDF_IGNORE_WHITESPACE_CHANGE) != 0 && !at_eol {
                ha = ha.wrapping_add(ha << 5);
                ha ^= b' ' as u64;
            } else if (flags & XDF_IGNORE_WHITESPACE_AT_EOL) != 0 && !at_eol {
                while ptr2 != ptr + 1 {
                    ha = ha.wrapping_add(ha << 5);
                    ha ^= char_to_ulong(data[ptr2]);
                    ptr2 += 1;
                }
            }
            ptr += 1;
            continue;
        }
        ha = ha.wrapping_add(ha << 5);
        ha ^= char_to_ulong(data[ptr]);
        ptr += 1;
    }
    let next = if ptr < top { ptr + 1 } else { ptr };
    (ha, next)
}

pub(crate) fn hash_record(data: &[u8], start: usize, flags: u64) -> (u64, usize) {
    if (flags & XDF_WHITESPACE_FLAGS) != 0 {
        return hash_record_with_whitespace(data, start, flags);
    }
    let mut ha: u64 = 5381;
    let rest = &data[start..];
    for (i, &b) in rest.iter().enumerate() {
        if b == b'\n' {
            return (ha, start + i + 1);
        }
        ha = ha.wrapping_add(ha << 5);
        ha ^= char_to_ulong(b);
    }
    (ha, data.len())
}

pub(crate) fn emit_diffrec<F>(rec: &[u8], pre: &[u8], on_line: &mut F) -> Result<(), ()>
where
    F: FnMut(&[&[u8]]) -> i32,
{
    let rc = if !rec.is_empty() && rec[rec.len() - 1] != b'\n' {
        let segs: [&[u8]; 3] = [pre, rec, b"\n\\ No newline at end of file\n"];
        on_line(&segs)
    } else {
        let segs: [&[u8]; 2] = [pre, rec];
        on_line(&segs)
    };
    if rc < 0 { Err(()) } else { Ok(()) }
}

fn push_xdl_num(buf: &mut String, val: isize) {
    // Mirror upstream libxdiff `xdl_num_out` (`src/xdiff/xutils.c`), which writes
    // `'-'` at the end of its right-to-left scratch buffer before digits, so
    // negative numbers format with a trailing `'-'` (e.g. `-2` -> `"2-"`).
    use core::fmt::Write;
    if val < 0 {
        let _ = write!(buf, "{}-", val.unsigned_abs());
    } else {
        let _ = write!(buf, "{val}");
    }
}

pub(crate) fn emit_hunk_hdr<F>(
    s1: isize,
    c1: isize,
    s2: isize,
    c2: isize,
    on_line: &mut F,
) -> Result<(), ()>
where
    F: FnMut(&[&[u8]]) -> i32,
{
    let mut buf = String::with_capacity(64);
    buf.push_str("@@ -");
    push_xdl_num(&mut buf, if c1 != 0 { s1 } else { s1 - 1 });
    if c1 != 1 {
        buf.push(',');
        push_xdl_num(&mut buf, c1);
    }
    buf.push_str(" +");
    push_xdl_num(&mut buf, if c2 != 0 { s2 } else { s2 - 1 });
    if c2 != 1 {
        buf.push(',');
        push_xdl_num(&mut buf, c2);
    }
    buf.push_str(" @@\n");
    let segs: [&[u8]; 1] = [buf.as_bytes()];
    if on_line(&segs) < 0 { Err(()) } else { Ok(()) }
}

pub(crate) fn fall_back_diff(
    diff_env: &mut XdfEnv<'_>,
    xpp: &Params<'_>,
    line1: usize,
    count1: usize,
    line2: usize,
    count2: usize,
) -> Result<(), ()> {
    let start1 = diff_env.xdf1.recs[line1 - 1].start;
    let last1 = diff_env.xdf1.recs[line1 + count1 - 2];
    let sub1 = &diff_env.xdf1.data[start1..last1.start + last1.size];

    let start2 = diff_env.xdf2.recs[line2 - 1].start;
    let last2 = diff_env.xdf2.recs[line2 + count2 - 2];
    let sub2 = &diff_env.xdf2.data[start2..last2.start + last2.size];

    let env = crate::diffi::do_diff(sub1, sub2, xpp)?;
    for k in 0..count1 {
        diff_env.xdf1.rchg[line1 + k] = env.xdf1.rchg[k + 1];
    }
    for k in 0..count2 {
        diff_env.xdf2.rchg[line2 + k] = env.xdf2.rchg[k + 1];
    }
    Ok(())
}
