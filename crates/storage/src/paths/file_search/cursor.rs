//! Resolve filenames in line text, Visual selections and the include expression.
use super::{Context, StateCfg, state::reovim_file_search_cleanup};
use crate::paths::{drive_bytes, reovim_path_separator, url_bytes};
use core::{
    ffi::{CStr, c_long, c_void},
    ptr, slice,
};
use reovim_base::allocation::{reovim_xfree, reovim_xstrnsave};
use reovim_base::grapheme::reovim_cluster_len;
use reovim_base::text::{length, reovim_text_chartab};
const MESS: i32 = 1;
const EXP: i32 = 2;
const HYP: i32 = 4;
const INCL: i32 = 8;
const REL: i32 = 16;
const UNESC: i32 = 32;

#[repr(C)]
pub struct CursorCfg<S: Copy> {
    pub state: *const StateCfg,
    pub script: *mut S,
    pub file: unsafe extern "C" fn() -> *mut u8,
    pub line: unsafe extern "C" fn() -> *mut u8,
    pub column: unsafe extern "C" fn() -> i32,
    pub selection: unsafe extern "C-unwind" fn(*mut c_void, *mut *mut u8, *mut usize) -> bool,
    pub expr: unsafe extern "C" fn() -> *mut u8,
    pub expr_script: unsafe extern "C" fn() -> S,
    pub insecure: unsafe extern "C" fn() -> bool,
    pub fname: unsafe extern "C-unwind" fn(*const u8, isize),
    pub eval: unsafe extern "C-unwind" fn(*mut u8, bool, bool) -> *mut u8,
    pub find: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        i32,
        i32,
        *mut u8,
        *mut *mut u8,
        *mut *mut Context,
    ) -> *mut u8,
    pub error: unsafe extern "C-unwind" fn(*const u8),
    pub line_msg: unsafe extern "C" fn() -> *const u8,
}

fn reovim_file_search_include<S: Copy>(p: &[u8], h: &CursorCfg<S>) -> *mut u8 {
    // SAFETY: `p` is a valid byte slice and `h` holds live `CursorCfg` pointers and callbacks.
    unsafe {
        let saved = *h.script;
        (h.fname)(p.as_ptr(), p.len() as isize);
        *h.script = (h.expr_script)();
        let expr = (h.expr)();
        let result = (h.eval)(expr, (h.insecure)(), true);
        (h.fname)(ptr::null(), 0);
        *h.script = saved;
        result
    }
}

pub unsafe fn reovim_file_search_name<S: Copy>(
    mut p: *mut u8,
    mut size: usize,
    flags: i32,
    mut count: c_long,
    related: *mut u8,
    platform: u32,
    h: &CursorCfg<S>,
) -> *mut u8 {
    // SAFETY: Caller passes valid `p[..size]`, nullable NUL-terminated `related`, and live `CursorCfg`.
    unsafe {
        if size == 0 {
            return ptr::null_mut();
        }
        let p_slice = slice::from_raw_parts(p, size);
        if flags & HYP != 0
            && size > 6
            && p_slice.starts_with(b"file:/")
            && !reovim_path_separator(p_slice[6].into(), platform, false)
        {
            let n = if drive_bytes(&p_slice[6..]) { 6 } else { 5 };
            p = p.add(n);
            size -= n;
        }
        let state = &*h.state;
        let mut owned = ptr::null_mut();
        if flags & INCL != 0 && *(h.expr)() != 0 {
            owned = reovim_file_search_include(slice::from_raw_parts(p, size), h);
            if !owned.is_null() {
                p = owned;
                size = length(p);
            }
        }
        let result = if flags & EXP != 0 {
            let mut searched = ptr::null_mut();
            let mut ctx = ptr::null_mut();
            let mut name = (h.find)(p, size, flags & !MESS, 1, related, &mut searched, &mut ctx);
            if name.is_null() && flags & INCL == 0 && *(h.expr)() != 0 {
                owned = reovim_file_search_include(slice::from_raw_parts(p, size), h);
                if !owned.is_null() {
                    p = owned;
                    size = length(p);
                    name = (h.find)(p, size, flags & !MESS, 1, related, &mut searched, &mut ctx);
                }
            }
            if name.is_null() && flags & MESS != 0 {
                let end = p.add(size);
                let saved = *end;
                *end = 0;
                (h.error)(p);
                *end = saved;
            }
            while !name.is_null() && count > 1 {
                count -= 1;
                reovim_xfree(name.cast());
                name = (h.find)(p, size, flags, 0, related, &mut searched, &mut ctx);
            }
            reovim_xfree(searched.cast());
            reovim_file_search_cleanup(ctx, state);
            name
        } else {
            reovim_xstrnsave(p, size)
        };
        reovim_xfree(owned.cast());
        result
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_file_search_in_line<S: Copy>(
    line: *mut u8,
    col: i32,
    flags: i32,
    count: i32,
    related: *mut u8,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg<S>,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated `line`, nullable `related`/`lnum`, and live `CursorCfg`.
    unsafe {
        let state = &*h.state;
        let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
        let arabic = crate::upcalls::arabic_shaping();
        let chartab = crate::upcalls::reovim_upcall_l4e_t_chartab();
        let Some((start, n)) = scan_filename_span(
            line_bytes,
            col as usize,
            flags & HYP != 0,
            |c| reovim_text_chartab(c.into(), chartab, 64, true),
            |off| reovim_cluster_len(line.add(off), 0, false, state.breaks, arabic) as usize,
            |off| crate::upcalls::reovim_upcall_l3_utf_head_off(line, line.add(off)) as usize,
        ) else {
            if flags & MESS != 0 {
                (h.error)(ptr::null());
            }
            return ptr::null_mut();
        };
        if !lnum.is_null() {
            let localized = CStr::from_ptr((h.line_msg)().cast()).to_bytes();
            if let Some(val) = parse_line_number_suffix(&line_bytes[start + n..], localized) {
                *lnum = val;
            }
        }
        reovim_file_search_name(
            line.add(start),
            n,
            flags,
            count.into(),
            related,
            platform,
            h,
        )
    }
}

fn scan_filename_span(
    line: &[u8],
    col: usize,
    hyperlink: bool,
    filechar: impl Fn(u8) -> bool,
    cluster_at: impl Fn(usize) -> usize,
    head_off_at: impl Fn(usize) -> usize,
) -> Option<(usize, usize)> {
    let mut start = col.min(line.len());
    while start < line.len() && !filechar(line[start]) {
        start += cluster_at(start);
    }
    if start >= line.len() {
        return None;
    }
    while start > 0 {
        let prev = start - 1;
        let head = head_off_at(prev);
        if head != 0 {
            start = prev - head;
        } else if filechar(line[prev]) || (hyperlink && url_bytes(&line[prev..]) != 0) {
            start = prev;
        } else {
            break;
        }
    }
    let tail = &line[start..];
    let mut n = if drive_bytes(tail) { 2 } else { 0 };
    let (mut in_scheme, mut is_url) = (true, false);
    while n < tail.len() {
        let c = tail[n];
        let escaped = c == b'\\' && tail.get(n + 1) == Some(&b' ');
        if !(filechar(c)
            || escaped
            || (hyperlink && url_bytes(&tail[n..]) != 0)
            || (is_url && b":?&=".contains(&c)))
        {
            break;
        }
        if c.is_ascii_alphabetic() {
            is_url |= in_scheme && url_bytes(&tail[n + 1..]) != 0;
        } else {
            in_scheme = false;
        }
        n += usize::from(escaped);
        n += cluster_at(start + n);
    }
    if n > 2 && b".,:;!".contains(&tail[n - 1]) && tail[n - 2] != b'.' {
        n -= 1;
    }
    Some((start, n))
}

fn parse_line_number_suffix(suffix: &[u8], localized: &[u8]) -> Option<i32> {
    fn skip(b: &[u8]) -> &[u8] {
        &b[b.iter()
            .position(|&c| !matches!(c, b' ' | b'\t'))
            .unwrap_or(b.len())..]
    }
    let mut rest = suffix
        .strip_prefix(b" line ")
        .or_else(|| suffix.strip_prefix(localized))
        .unwrap_or_else(|| skip(suffix));
    let &first = rest.first()?;
    if !first.is_ascii_digit() {
        rest = &rest[1..];
    }
    rest = skip(rest);
    rest.first()
        .is_some_and(u8::is_ascii_digit)
        .then(|| reovim_base::text::getdigits_i64_bytes(rest, false, 0).0 as i32)
}

pub unsafe fn reovim_file_search_at_cursor<S: Copy>(
    flags: i32,
    count: i32,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg<S>,
) -> *mut u8 {
    // SAFETY: Caller passes nullable `lnum` and live `CursorCfg`.
    unsafe {
        reovim_file_search_in_line(
            (h.line)(),
            (h.column)(),
            flags,
            count,
            (h.file)(),
            lnum,
            platform,
            h,
        )
    }
}

pub unsafe fn reovim_file_search_grab<S: Copy>(
    count: i32,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg<S>,
) -> *mut u8 {
    // SAFETY: Caller passes nullable `lnum` and live `CursorCfg`.
    unsafe {
        let flags = MESS | EXP | REL | UNESC;
        if !reovim_base::editor_globals::visual_active() {
            return reovim_file_search_at_cursor(flags | HYP, count, lnum, platform, h);
        }
        let mut p = ptr::null_mut();
        let mut size = 0;
        if !(h.selection)(ptr::null_mut(), &mut p, &mut size) {
            return ptr::null_mut();
        }
        if !lnum.is_null() && *p.add(size) == b':' && (*p.add(size + 1)).is_ascii_digit() {
            let digits = p.add(size + 1);
            let (val, _) = reovim_base::text::getdigits_i32_bytes(
                core::ffi::CStr::from_ptr(digits.cast()).to_bytes(),
                false,
                0,
            );
            *lnum = val;
        }
        reovim_file_search_name(p, size, flags, count.into(), (h.file)(), platform, h)
    }
}

// SAFETY: `CursorCfg` holds immutable static callbacks and global pointers.
unsafe impl<S: Copy> Sync for CursorCfg<S> {}

#[cfg(test)]
mod tests {
    use super::{parse_line_number_suffix, scan_filename_span};

    #[test]
    fn scan_filename_and_line_suffix_slices() {
        let fc = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'.' | b'_' | b'-');
        assert_eq!(
            scan_filename_span(b"see src/foo.rs:42,", 4, false, fc, |_| 1, |_| 0),
            Some((4, 10))
        );
        assert_eq!(
            scan_filename_span(b"open https://a.b/x?k=1.", 6, true, fc, |_| 1, |_| 0),
            Some((5, 17))
        );
        assert_eq!(parse_line_number_suffix(b":42 rest", b" ligne "), Some(42));
        assert_eq!(parse_line_number_suffix(b" line 99", b" ligne "), Some(99));
        assert_eq!(parse_line_number_suffix(b" ligne 7", b" ligne "), Some(7));
    }
}
