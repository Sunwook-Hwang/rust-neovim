//! Resolve filenames in line text, Visual selections and the include expression.
use super::{Context, StateCfg, state::reovim_file_search_cleanup};
use crate::paths::{drive_bytes, reovim_path_drive, reovim_path_separator, reovim_path_url};
use core::{
    ffi::{c_long, c_void},
    ptr, slice,
};
use reovim_base::allocation::{reovim_xfree, reovim_xstrnsave};
use reovim_base::grapheme::reovim_cluster_len;
use reovim_base::text::{length, reovim_text_chartab, reovim_text_skipwhite};
use reovim_base::text_unicode::starts;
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
        let _mb = &*state.mbyte;
        let cluster = |p| {
            reovim_cluster_len(p, 0, false, state.breaks, crate::upcalls::arabic_shaping()) as usize
        };
        let filechar = |c: u8| {
            reovim_text_chartab(
                c.into(),
                crate::upcalls::reovim_upcall_l4e_t_chartab(),
                64,
                true,
            )
        };
        let hyperlink = flags & HYP != 0;
        let mut p = line.add(col as usize);
        while *p != 0 && !filechar(*p) {
            p = p.add(cluster(p));
        }
        if *p == 0 {
            if flags & MESS != 0 {
                (h.error)(ptr::null());
            }
            return ptr::null_mut();
        }
        while p > line {
            let prev = p.sub(1);
            let head = crate::upcalls::reovim_upcall_l3_utf_head_off(line, prev) as usize;
            if head != 0 {
                p = prev.sub(head);
            } else if filechar(*prev) || (hyperlink && reovim_path_url(prev) != 0) {
                p = prev;
            } else {
                break;
            }
        }
        let mut n = if reovim_path_drive(p, length(p)) {
            2
        } else {
            0
        };
        let (mut in_scheme, mut is_url) = (true, false);
        loop {
            let pos = p.add(n);
            let c = *pos;
            let escaped = c == b'\\' && *pos.add(1) == b' ';
            if !(filechar(c)
                || escaped
                || (hyperlink && reovim_path_url(pos) != 0)
                || (is_url && b":?&=".contains(&c)))
            {
                break;
            }
            if c.is_ascii_alphabetic() {
                if in_scheme && reovim_path_url(pos.add(1)) != 0 {
                    is_url = true;
                }
            } else {
                in_scheme = false;
            }
            n += usize::from(escaped);
            n += cluster(p.add(n));
        }
        if n > 2 && b".,:;!".contains(&*p.add(n - 1)) && *p.add(n - 2) != b'.' {
            n -= 1;
        }
        if !lnum.is_null() {
            let mut suffix = p.add(n);
            if starts(suffix, b" line ") {
                suffix = suffix.add(6);
            } else {
                let localized = (h.line_msg)();
                let len = length(localized);
                if starts(suffix, slice::from_raw_parts(localized, len)) {
                    suffix = suffix.add(len);
                } else {
                    suffix = reovim_text_skipwhite(suffix);
                }
            }
            if *suffix != 0 {
                if !(*suffix).is_ascii_digit() {
                    suffix = suffix.add(1);
                }
                suffix = reovim_text_skipwhite(suffix);
                if (*suffix).is_ascii_digit() {
                    let (val, _) = reovim_base::text::getdigits_i64_bytes(
                        core::ffi::CStr::from_ptr(suffix.cast()).to_bytes(),
                        false,
                        0,
                    );
                    *lnum = val as i32;
                }
            }
        }
        reovim_file_search_name(p, n, flags, count.into(), related, platform, h)
    }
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
