//! Resolve filenames in line text, Visual selections and the include expression.
use super::{Context, StateHost, state::reovim_file_search_cleanup};
use crate::allocation::{reovim_xfree, reovim_xstrnsave};
use crate::grapheme::reovim_cluster_len;
use crate::paths::{reovim_path_drive, reovim_path_separator, reovim_path_url};
use crate::text::{length, reovim_text_chartab, reovim_text_skipwhite};
use crate::text_unicode::starts;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::mbyte::reovim_utf_head_off;
use core::{
    ffi::{c_long, c_void},
    ptr, slice,
};
const MESS: i32 = 1;
const EXP: i32 = 2;
const HYP: i32 = 4;
const INCL: i32 = 8;
const REL: i32 = 16;
const UNESC: i32 = 32;

#[repr(C)]
pub(super) struct CursorCfg {
    pub(super) state: *const StateHost,
    pub(super) script: *mut ScriptContext,
    pub(super) visual: *const bool,
    pub(super) file: unsafe extern "C" fn() -> *mut u8,
    pub(super) line: unsafe extern "C" fn() -> *mut u8,
    pub(super) column: unsafe extern "C" fn() -> i32,
    pub(super) selection:
        unsafe extern "C-unwind" fn(*mut c_void, *mut *mut u8, *mut usize) -> bool,
    pub(super) expr: unsafe extern "C" fn() -> *mut u8,
    pub(super) expr_script: unsafe extern "C" fn() -> ScriptContext,
    pub(super) insecure: unsafe extern "C" fn() -> bool,
    pub(super) fname: unsafe extern "C-unwind" fn(*const u8, isize),
    pub(super) eval: unsafe extern "C-unwind" fn(*mut u8, bool, bool) -> *mut u8,
    pub(super) find: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        i32,
        i32,
        *mut u8,
        *mut *mut u8,
        *mut *mut Context,
    ) -> *mut u8,
    pub(super) error: unsafe extern "C-unwind" fn(*const u8),
    pub(super) line_msg: unsafe extern "C" fn() -> *const u8,
}

unsafe fn reovim_file_search_include(p: *const u8, size: usize, h: &CursorCfg) -> *mut u8 {
    unsafe {
        let saved = *h.script;
        (h.fname)(p, size as isize);
        *h.script = (h.expr_script)();
        let expr = (h.expr)();
        let result = (h.eval)(expr, (h.insecure)(), true);
        (h.fname)(ptr::null(), 0);
        *h.script = saved;
        result
    }
}

pub(super) unsafe fn reovim_file_search_name(
    mut p: *mut u8,
    mut size: usize,
    flags: i32,
    mut count: c_long,
    related: *mut u8,
    platform: u32,
    h: &CursorCfg,
) -> *mut u8 {
    unsafe {
        if size == 0 {
            return ptr::null_mut();
        }
        if flags & HYP != 0
            && size > 6
            && starts(p, b"file:/")
            && !reovim_path_separator((*p.add(6)).into(), platform, false)
        {
            let n = if reovim_path_drive(p.add(6), size - 6) {
                6
            } else {
                5
            };
            p = p.add(n);
            size -= n;
        }
        let state = &*h.state;
        let mut owned = ptr::null_mut();
        if flags & INCL != 0 && *(h.expr)() != 0 {
            owned = reovim_file_search_include(p, size, h);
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
                owned = reovim_file_search_include(p, size, h);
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
                reovim_xfree(name.cast(), state.alloc);
                name = (h.find)(p, size, flags, 0, related, &mut searched, &mut ctx);
            }
            reovim_xfree(searched.cast(), state.alloc);
            reovim_file_search_cleanup(ctx, state);
            name
        } else {
            reovim_xstrnsave(p, size, state.alloc)
        };
        reovim_xfree(owned.cast(), state.alloc);
        result
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_file_search_in_line(
    line: *mut u8,
    col: i32,
    flags: i32,
    count: i32,
    related: *mut u8,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg,
) -> *mut u8 {
    unsafe {
        let state = &*h.state;
        let mb = &*state.mbyte;
        let cluster = |p| {
            reovim_cluster_len(
                p,
                0,
                false,
                state.breaks,
                crate::value::mbyte::MbyteHost::arabic_shaping(),
            ) as usize
        };
        let filechar = |c: u8| {
            reovim_text_chartab(
                c.into(),
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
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
            let head = reovim_utf_head_off(line, prev, mb) as usize;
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
                    *lnum = crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_long(
                        &raw mut suffix,
                        false,
                        0,
                    ) as i32;
                }
            }
        }
        reovim_file_search_name(p, n, flags, count.into(), related, platform, h)
    }
}

pub(super) unsafe fn reovim_file_search_at_cursor(
    flags: i32,
    count: i32,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg,
) -> *mut u8 {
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

pub(super) unsafe fn reovim_file_search_grab(
    count: i32,
    lnum: *mut i32,
    platform: u32,
    h: &CursorCfg,
) -> *mut u8 {
    unsafe {
        let flags = MESS | EXP | REL | UNESC;
        if !*h.visual {
            return reovim_file_search_at_cursor(flags | HYP, count, lnum, platform, h);
        }
        let mut p = ptr::null_mut();
        let mut size = 0;
        if !(h.selection)(ptr::null_mut(), &mut p, &mut size) {
            return ptr::null_mut();
        }
        if !lnum.is_null() && *p.add(size) == b':' && (*p.add(size + 1)).is_ascii_digit() {
            let mut digits = p.add(size + 1);
            *lnum = crate::upcalls_l4_eval::reovim_upcall_l4e_t_getdigits_int32(
                &raw mut digits,
                false,
                0,
            );
        }
        reovim_file_search_name(p, size, flags, count.into(), (h.file)(), platform, h)
    }
}
