//! Ex address domains and count parsing borrow live Native state.
use super::lookup::LookupHost;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    text::{reovim_text_skipdigits, reovim_text_skipwhite},
    value::expression::text::{TextHost, reovim_getdigits_int32},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Exarg {
    pub arg: *mut u8,
    pub args: *mut *mut u8,
    pub arglens: *mut usize,
    pub argc: usize,
    pub nextcmd: *mut u8,
    pub cmd: *mut u8,
    pub cmdlinep: *mut *mut u8,
    pub cmdline_tofree: *mut u8,
    pub cmdidx: i32,
    pub argt: u32,
    pub skip: i32,
    pub forceit: i32,
    pub addr_count: i32,
    pub line1: i32,
    pub line2: i32,
    pub addr_type: i32,
    pub flags: i32,
    pub do_ecmd_cmd: *mut u8,
    pub do_ecmd_lnum: i32,
    pub append: i32,
    pub usefilter: i32,
    pub amount: i32,
    pub regname: i32,
    pub force_bin: i32,
    pub read_edit: i32,
    pub mkdir_p: i32,
    pub force_ff: i32,
    pub force_enc: i32,
    pub bad_char: i32,
    pub useridx: i32,
    pub errmsg: *mut u8,
    pub ea_getline: *const c_void,
    pub cookie: *mut c_void,
    pub cstack: *mut c_void,
}
#[repr(C)]
pub struct RangeHost(pub u8);
impl RangeHost {
    #[inline(always)]
    pub(crate) fn lookup(&self) -> *const LookupHost {
        &raw const super::ex_docmd_retired::reovim_ex_lookup_host
    }
    #[inline(always)]
    pub(crate) fn text(&self) -> *const TextHost {
        &raw const crate::value::expression::text::retired::reovim_text_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        super::ex_docmd_retired::reovim_ex_range_offsets.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn first_buffer(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn last_buffer(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::lastbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn buffer(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn window(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn first_window(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstwin).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn tab(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curtab).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn first_tab(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_ex_range_ids.as_ptr()
    }
}
const LINES: i32 = 0;
const WINDOWS: i32 = 1;
const ARGUMENTS: i32 = 2;
const LOADED: i32 = 3;
const BUFFERS: i32 = 4;
const TABS: i32 = 5;
const RELATIVE: i32 = 6;
const VALID: i32 = 7;
const QUICKFIX: i32 = 8;
const UNSIGNED: i32 = 9;
const OTHER: i32 = 10;
const NONE: i32 = 11;
pub(super) unsafe fn read<T: Copy>(p: *mut c_void, i: usize, h: &RangeHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets().add(i)).cast::<T>() }
}
pub(super) unsafe fn lines(h: &RangeHost) -> i32 {
    unsafe { read(*h.buffer(), 4, h) }
}
unsafe fn arguments(h: &RangeHost) -> i32 {
    unsafe { read(read(*h.window(), 8, h), 9, h) }
}
unsafe fn loaded(p: *mut c_void, h: &RangeHost) -> bool {
    unsafe { !read::<*mut c_void>(p, 2, h).is_null() }
}
unsafe fn number(p: *mut c_void, h: &RangeHost) -> i32 {
    unsafe { read(p, 3, h) }
}
/// # Safety
/// Host globals and list links obey Native lifetime and address-domain contracts.
pub unsafe extern "C" fn reovim_cmd_current_window(
    win: *const c_void,
    host: *const RangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut p = *h.first_window();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == win.cast_mut() {
                break;
            }
            p = read(p, 5, h);
        }
        nr
    }
}
/// # Safety
/// Host globals and list links obey Native lifetime contracts.
pub unsafe extern "C" fn reovim_cmd_current_tab(tab: *const c_void, host: *const RangeHost) -> i32 {
    unsafe {
        let h = &*host;
        let mut p = *h.first_tab();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == tab.cast_mut() {
                break;
            }
            p = read(p, 10, h);
        }
        nr
    }
}
/// # Safety
/// Buffer chain is nonempty and Native loaded/unloaded links remain valid.
pub unsafe extern "C" fn reovim_cmd_buffer_count(
    domain: i32,
    line: i32,
    offset: i32,
    host: *const RangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut count = offset;
        let mut b = *h.first_buffer();
        while !read::<*mut c_void>(b, 0, h).is_null() && number(b, h) < line {
            b = read(b, 0, h);
        }
        let direction = usize::from(offset < 0);
        while count != 0 {
            count += if count < 0 { 1 } else { -1 };
            let next = read::<*mut c_void>(b, direction, h);
            if next.is_null() {
                break;
            }
            b = next;
            if domain == LOADED {
                while !loaded(b, h) {
                    let next = read::<*mut c_void>(b, direction, h);
                    if next.is_null() {
                        break;
                    }
                    b = next;
                }
            }
        }
        if domain == LOADED {
            let back = usize::from(offset >= 0);
            while !loaded(b, h) {
                let next = read::<*mut c_void>(b, back, h);
                if next.is_null() {
                    break;
                }
                b = next;
            }
        }
        number(b, h)
    }
}
/// # Safety
/// Argument and exarg are valid; unrecognized commands leave the domain unchanged.
pub unsafe extern "C" fn reovim_cmd_window_address(arg: *const u8, e: *mut Exarg) {
    unsafe {
        let domain = match *arg {
            b'S' | 19 | b's' | 14 | b'n' | b'j' | 10 | b'k' | 11 | b'T' | 18 | b'r' | b'R'
            | b'K' | b'J' | b'+' | b'-' | 31 | b'_' | b'|' | b']' | 29 | b'g' | 7 | 22 | b'v'
            | b'h' | 8 | b'l' | 12 | b'H' | b'L' | b'>' | b'<' | b'}' | b'f' | b'F' | 6 | b'i'
            | 9 | b'd' | 4 => OTHER,
            30 | b'^' => BUFFERS,
            17 | b'q' | 3 | b'c' | 15 | b'o' | 23 | b'w' | b'W' | b'x' | 24 => WINDOWS,
            26 | b'z' | b'P' | b't' | 20 | b'b' | 2 | b'p' | 16 | b'=' | 13 => NONE,
            _ => return,
        };
        (*e).addr_type = domain;
    }
}
/// # Safety
/// Exarg and command table are valid; callbacks retain Native reentry semantics.
pub unsafe extern "C-unwind" fn reovim_cmd_set_address(
    e: *mut Exarg,
    p: *mut u8,
    host: *const RangeHost,
) {
    unsafe {
        let h = &*host;
        if (*e).cmdidx < 0 {
            return;
        }
        let l = &*h.lookup();
        (*e).addr_type = if (*e).cmdidx != l.count() {
            (*l.commands().add((*e).cmdidx as usize)).address
        } else {
            LINES
        };
        if (*e).cmdidx == *h.ids() && !p.is_null() {
            reovim_cmd_window_address(reovim_text_skipwhite(p), e);
        }
        if ((*e).cmdidx == *h.ids().add(1) || (*e).cmdidx == *h.ids().add(2))
            && crate::storage::buffer::bt_quickfix(*h.buffer())
        {
            (*e).addr_type = OTHER;
        }
    }
}
/// # Safety
/// Live Native window, buffer, tab and quickfix state are valid.
pub unsafe extern "C" fn reovim_cmd_default_range(e: *mut Exarg, host: *const RangeHost) -> i32 {
    unsafe {
        let h = &*host;
        match (*e).addr_type {
            LINES | OTHER => read::<i32>(*h.window(), 6, h).min(lines(h)),
            WINDOWS => reovim_cmd_current_window(*h.window(), host),
            ARGUMENTS => (read::<i32>(*h.window(), 7, h) + 1).min(arguments(h)),
            LOADED | BUFFERS => number(*h.buffer(), h),
            TABS => reovim_cmd_current_tab(*h.tab(), host),
            RELATIVE | UNSIGNED => 1,
            QUICKFIX => super::ex_docmd_retired::qf_get_cur_idx(e) as i32,
            VALID => super::ex_docmd_retired::qf_get_cur_valid_idx(e),
            _ => 0,
        }
    }
}
/// # Safety
/// Exarg and Native address-domain storage obey the original DFLALL contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_all_range(e: *mut Exarg, host: *const RangeHost) {
    unsafe {
        let h = &*host;
        (*e).line1 = 1;
        match (*e).addr_type {
            LINES | OTHER => (*e).line2 = lines(h),
            LOADED => {
                let mut b = *h.first_buffer();
                while !read::<*mut c_void>(b, 0, h).is_null() && !loaded(b, h) {
                    b = read(b, 0, h);
                }
                (*e).line1 = number(b, h);
                b = *h.last_buffer();
                while !read::<*mut c_void>(b, 1, h).is_null() && !loaded(b, h) {
                    b = read(b, 1, h);
                }
                (*e).line2 = number(b, h);
            }
            BUFFERS => {
                (*e).line1 = number(*h.first_buffer(), h);
                (*e).line2 = number(*h.last_buffer(), h);
            }
            WINDOWS => (*e).line2 = reovim_cmd_current_window(ptr::null(), host),
            TABS => (*e).line2 = reovim_cmd_current_tab(ptr::null(), host),
            RELATIVE => (*e).line2 = 1,
            ARGUMENTS => {
                if arguments(h) == 0 {
                    (*e).line1 = 0;
                    (*e).line2 = 0;
                } else {
                    (*e).line2 = arguments(h);
                }
            }
            VALID => {
                (*e).line2 = super::ex_docmd_retired::qf_get_valid_size(e) as i32;
                if (*e).line2 == 0 {
                    (*e).line2 = 1;
                }
            }
            NONE | UNSIGNED | QUICKFIX => {
                super::ex_docmd_retired::reovim_ex_range_error(4);
            }
            _ => {}
        }
    }
}
/// # Safety
/// Inputs satisfy Native linenr arithmetic preconditions; current buffer is live.
pub unsafe extern "C" fn reovim_cmd_set_count(
    e: *mut Exarg,
    count: i32,
    validate: bool,
    host: *const RangeHost,
) {
    unsafe {
        let h = &*host;
        if (*e).addr_type != LINES {
            (*e).line2 = count;
            if (*e).addr_count == 0 {
                (*e).addr_count = 1;
            }
        } else {
            (*e).line1 = (*e).line2;
            let delta = count.wrapping_sub(1);
            (*e).line2 = if (*e).line2 >= i32::MAX.wrapping_sub(delta) {
                i32::MAX
            } else {
                (*e).line2.wrapping_add(delta)
            };
            (*e).addr_count += 1;
            if validate && (*e).line2 > lines(h) {
                (*e).line2 = lines(h);
            }
        }
    }
}
/// # Safety
/// Nonempty argument arrays belong to Native allocation services; strings are borrowed.
pub unsafe extern "C" fn reovim_cmd_shift_args(e: *mut Exarg, host: *const RangeHost) {
    unsafe {
        let h = &*host;
        let allocation = (*(*h.lookup()).arguments()).allocation();
        assert!(!(*e).args.is_null() && (*e).argc > 0);
        let oldargs = (*e).args;
        let oldlengths = (*e).arglens;
        (*e).argc -= 1;
        (*e).args = if (*e).argc > 0 {
            reovim_xcalloc((*e).argc, mem::size_of::<*mut u8>(), allocation).cast()
        } else {
            ptr::null_mut()
        };
        (*e).arglens = if (*e).argc > 0 {
            reovim_xcalloc((*e).argc, mem::size_of::<usize>(), allocation).cast()
        } else {
            ptr::null_mut()
        };
        // Each new array owns distinct storage; strings themselves remain borrowed.
        // Preserve both allocation callbacks before copying and freeing the old arrays.
        let count = (*e).argc;
        if count != 0 {
            ptr::copy_nonoverlapping(oldargs.add(1), (*e).args, count);
            ptr::copy_nonoverlapping(oldlengths.add(1), (*e).arglens, count);
        }
        (*e).arg = if (*e).argc > 0 {
            *(*e).args
        } else {
            (*oldargs).add(*oldlengths)
        };
        reovim_xfree(oldargs.cast(), allocation);
        reovim_xfree(oldlengths.cast(), allocation);
    }
}
/// # Safety
/// Writable exarg, Native argument arrays and optional error slot follow parser contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_count(
    e: *mut Exarg,
    error: *mut *const u8,
    validate: bool,
    host: *const RangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*e).argt & 0x400 == 0 || !(*(*e).arg).is_ascii_digit() {
            return 1;
        }
        if (*e).argt & 0x8000 != 0 {
            let tail = reovim_text_skipdigits((*e).arg.add(1));
            if *tail != 0 && !matches!(*tail, b' ' | b'\t') {
                return 1;
            }
        }
        {
            let n = reovim_getdigits_int32(h.text(), &mut (*e).arg, false, i32::MAX);
            (*e).arg = reovim_text_skipwhite((*e).arg);
            if !(*e).args.is_null() {
                assert!((*e).argc > 0 && (*e).arg >= *(*e).args);
                if (*e).arg < (*(*e).args).add(*(*e).arglens) {
                    *(*e).arglens -= (*e).arg.offset_from(*(*e).args) as usize;
                    *(*e).args = (*e).arg;
                } else {
                    reovim_cmd_shift_args(e, host);
                }
            }
            if n <= 0 && (*e).argt & 0x1000 == 0 {
                if !error.is_null() {
                    *error = super::ex_docmd_retired::reovim_ex_range_error(3);
                }
                return 0;
            }
            reovim_cmd_set_count(e, n, validate, host);
        }
        1
    }
}
/// # Safety
/// Exarg is writable and has Native range flags.
pub unsafe extern "C" fn reovim_cmd_correct_range(e: *mut Exarg) {
    unsafe {
        if (*e).argt & 0x1000 == 0 {
            if (*e).line1 == 0 {
                (*e).line1 = 1;
            }
            if (*e).line2 == 0 {
                (*e).line2 = 1;
            }
        }
    }
}
/// # Safety
/// Exarg and Native address-domain globals/callbacks retain original lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_invalid_range(
    e: *mut Exarg,
    host: *const RangeHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if (*e).line1 < 0 || (*e).line2 < 0 || (*e).line1 > (*e).line2 {
            return super::ex_docmd_retired::reovim_ex_range_error(0);
        }
        if (*e).argt & 1 != 0 {
            let invalid = match (*e).addr_type {
                LINES => {
                    let extra =
                        i32::from((*e).cmdidx == *h.ids().add(3) || (*e).cmdidx == *h.ids().add(4));
                    (*e).line2 > lines(h).wrapping_add(extra)
                }
                ARGUMENTS => {
                    let count = arguments(h);
                    (*e).line2 > count + i32::from(count == 0)
                }
                BUFFERS => {
                    (*e).line1 < 1 || (*e).line2 > super::ex_docmd_retired::get_highest_fnum()
                }
                LOADED => {
                    let mut b = *h.first_buffer();
                    while !loaded(b, h) {
                        let next = read::<*mut c_void>(b, 0, h);
                        if next.is_null() {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        }
                        b = next;
                    }
                    if (*e).line1 < number(b, h) {
                        return super::ex_docmd_retired::reovim_ex_range_error(0);
                    }
                    b = *h.last_buffer();
                    while !loaded(b, h) {
                        let next = read::<*mut c_void>(b, 1, h);
                        if next.is_null() {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        }
                        b = next;
                    }
                    (*e).line2 > number(b, h)
                }
                WINDOWS => (*e).line2 > reovim_cmd_current_window(ptr::null(), host),
                TABS => (*e).line2 > reovim_cmd_current_tab(ptr::null(), host),
                QUICKFIX => {
                    if (*e).line2 <= 0 {
                        return super::ex_docmd_retired::reovim_ex_range_error(
                            if (*e).addr_count == 0 { 1 } else { 0 },
                        );
                    }
                    false
                }
                VALID => {
                    ((*e).line2 != 1
                        && (*e).line2 as usize > super::ex_docmd_retired::qf_get_valid_size(e))
                        || (*e).line2 < 0
                }
                _ => false,
            };
            if invalid {
                return super::ex_docmd_retired::reovim_ex_range_error(0);
            }
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Native error strings remain borrowed and valid.
pub unsafe extern "C-unwind" fn reovim_cmd_addr_error(
    domain: i32,
    _host: *const RangeHost,
) -> *const u8 {
    unsafe { super::ex_docmd_retired::reovim_ex_range_error(if domain == NONE { 2 } else { 0 }) }
}
