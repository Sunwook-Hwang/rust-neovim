//! Ex address domains and count parsing borrow live Native state.
pub use crate::value::abi_types::Exarg;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    text::{reovim_text_skipdigits, reovim_text_skipwhite},
    value::expression::text::reovim_getdigits_int32,
};
use core::{ffi::c_void, mem, ptr};

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_range_offsets.as_ptr()
}
#[inline(always)]
pub(crate) fn first_buffer() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::firstbuf).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn last_buffer() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::lastbuf).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn buffer() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn window() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn first_window() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::firstwin).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn tab() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curtab).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn first_tab() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::first_tabpage).cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_range_ids.as_ptr()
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
pub(super) unsafe fn read<T: Copy>(p: *mut c_void, i: usize) -> T {
    unsafe { *p.cast::<u8>().add(*self::offsets().add(i)).cast::<T>() }
}
pub(super) unsafe fn lines() -> i32 {
    unsafe { read(*self::buffer(), 4) }
}
unsafe fn arguments() -> i32 {
    unsafe { read(read(*self::window(), 8), 9) }
}
unsafe fn loaded(p: *mut c_void) -> bool {
    unsafe { !read::<*mut c_void>(p, 2).is_null() }
}
unsafe fn number(p: *mut c_void) -> i32 {
    unsafe { read(p, 3) }
}
/// # Safety
/// Host globals and list links obey Native lifetime and address-domain contracts.
pub unsafe extern "C" fn reovim_cmd_current_window(win: *const c_void) -> i32 {
    unsafe {
        let mut p = *self::first_window();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == win.cast_mut() {
                break;
            }
            p = read(p, 5);
        }
        nr
    }
}
/// # Safety
/// Host globals and list links obey Native lifetime contracts.
pub unsafe extern "C" fn reovim_cmd_current_tab(tab: *const c_void) -> i32 {
    unsafe {
        let mut p = *self::first_tab();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == tab.cast_mut() {
                break;
            }
            p = read(p, 10);
        }
        nr
    }
}
/// # Safety
/// Buffer chain is nonempty and Native loaded/unloaded links remain valid.
pub unsafe extern "C" fn reovim_cmd_buffer_count(domain: i32, line: i32, offset: i32) -> i32 {
    unsafe {
        let mut count = offset;
        let mut b = *self::first_buffer();
        while !read::<*mut c_void>(b, 0).is_null() && number(b) < line {
            b = read(b, 0);
        }
        let direction = usize::from(offset < 0);
        while count != 0 {
            count += if count < 0 { 1 } else { -1 };
            let next = read::<*mut c_void>(b, direction);
            if next.is_null() {
                break;
            }
            b = next;
            if domain == LOADED {
                while !loaded(b) {
                    let next = read::<*mut c_void>(b, direction);
                    if next.is_null() {
                        break;
                    }
                    b = next;
                }
            }
        }
        if domain == LOADED {
            let back = usize::from(offset >= 0);
            while !loaded(b) {
                let next = read::<*mut c_void>(b, back);
                if next.is_null() {
                    break;
                }
                b = next;
            }
        }
        number(b)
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
pub unsafe extern "C-unwind" fn reovim_cmd_set_address(e: *mut Exarg, p: *mut u8) {
    unsafe {
        if (*e).cmdidx < 0 {
            return;
        }
        (*e).addr_type = if (*e).cmdidx != super::lookup::count() {
            (*super::lookup::commands().add((*e).cmdidx as usize)).address
        } else {
            LINES
        };
        if (*e).cmdidx == *self::ids() && !p.is_null() {
            reovim_cmd_window_address(reovim_text_skipwhite(p), e);
        }
        if ((*e).cmdidx == *self::ids().add(1) || (*e).cmdidx == *self::ids().add(2))
            && crate::storage::buffer::bt_quickfix(*self::buffer())
        {
            (*e).addr_type = OTHER;
        }
    }
}
/// # Safety
/// Live Native window, buffer, tab and quickfix state are valid.
pub unsafe extern "C" fn reovim_cmd_default_range(e: *mut Exarg) -> i32 {
    unsafe {
        match (*e).addr_type {
            LINES | OTHER => read::<i32>(*self::window(), 6).min(lines()),
            WINDOWS => reovim_cmd_current_window(*self::window()),
            ARGUMENTS => (read::<i32>(*self::window(), 7) + 1).min(arguments()),
            LOADED | BUFFERS => number(*self::buffer()),
            TABS => reovim_cmd_current_tab(*self::tab()),
            RELATIVE | UNSIGNED => 1,
            QUICKFIX => super::ex_docmd_retired::qf_get_cur_idx(e) as i32,
            VALID => super::ex_docmd_retired::qf_get_cur_valid_idx(e),
            _ => 0,
        }
    }
}
/// # Safety
/// Exarg and Native address-domain storage obey the original DFLALL contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_all_range(e: *mut Exarg) {
    unsafe {
        (*e).line1 = 1;
        match (*e).addr_type {
            LINES | OTHER => (*e).line2 = lines(),
            LOADED => {
                let mut b = *self::first_buffer();
                while !read::<*mut c_void>(b, 0).is_null() && !loaded(b) {
                    b = read(b, 0);
                }
                (*e).line1 = number(b);
                b = *self::last_buffer();
                while !read::<*mut c_void>(b, 1).is_null() && !loaded(b) {
                    b = read(b, 1);
                }
                (*e).line2 = number(b);
            }
            BUFFERS => {
                (*e).line1 = number(*self::first_buffer());
                (*e).line2 = number(*self::last_buffer());
            }
            WINDOWS => (*e).line2 = reovim_cmd_current_window(ptr::null()),
            TABS => (*e).line2 = reovim_cmd_current_tab(ptr::null()),
            RELATIVE => (*e).line2 = 1,
            ARGUMENTS => {
                if arguments() == 0 {
                    (*e).line1 = 0;
                    (*e).line2 = 0;
                } else {
                    (*e).line2 = arguments();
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
pub unsafe extern "C" fn reovim_cmd_set_count(e: *mut Exarg, count: i32, validate: bool) {
    unsafe {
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
            if validate && (*e).line2 > lines() {
                (*e).line2 = lines();
            }
        }
    }
}
/// # Safety
/// Nonempty argument arrays belong to Native allocation services; strings are borrowed.
pub unsafe extern "C" fn reovim_cmd_shift_args(e: *mut Exarg) {
    unsafe {
        assert!(!(*e).args.is_null() && (*e).argc > 0);
        let oldargs = (*e).args;
        let oldlengths = (*e).arglens;
        (*e).argc -= 1;
        (*e).args = if (*e).argc > 0 {
            reovim_xcalloc((*e).argc, mem::size_of::<*mut u8>()).cast()
        } else {
            ptr::null_mut()
        };
        (*e).arglens = if (*e).argc > 0 {
            reovim_xcalloc((*e).argc, mem::size_of::<usize>()).cast()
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
        reovim_xfree(oldargs.cast());
        reovim_xfree(oldlengths.cast());
    }
}
/// # Safety
/// Writable exarg, Native argument arrays and optional error slot follow parser contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_parse_count(
    e: *mut Exarg,
    error: *mut *const u8,
    validate: bool,
) -> i32 {
    unsafe {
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
            let n = reovim_getdigits_int32(&mut (*e).arg, false, i32::MAX);
            (*e).arg = reovim_text_skipwhite((*e).arg);
            if !(*e).args.is_null() {
                assert!((*e).argc > 0 && (*e).arg >= *(*e).args);
                if (*e).arg < (*(*e).args).add(*(*e).arglens) {
                    *(*e).arglens -= (*e).arg.offset_from(*(*e).args) as usize;
                    *(*e).args = (*e).arg;
                } else {
                    reovim_cmd_shift_args(e);
                }
            }
            if n <= 0 && (*e).argt & 0x1000 == 0 {
                if !error.is_null() {
                    *error = super::ex_docmd_retired::reovim_ex_range_error(3);
                }
                return 0;
            }
            reovim_cmd_set_count(e, n, validate);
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
pub unsafe extern "C-unwind" fn reovim_cmd_invalid_range(e: *mut Exarg) -> *mut u8 {
    unsafe {
        if (*e).line1 < 0 || (*e).line2 < 0 || (*e).line1 > (*e).line2 {
            return super::ex_docmd_retired::reovim_ex_range_error(0);
        }
        if (*e).argt & 1 != 0 {
            let invalid = match (*e).addr_type {
                LINES => {
                    let extra = i32::from(
                        (*e).cmdidx == *self::ids().add(3) || (*e).cmdidx == *self::ids().add(4),
                    );
                    (*e).line2 > lines().wrapping_add(extra)
                }
                ARGUMENTS => {
                    let count = arguments();
                    (*e).line2 > count + i32::from(count == 0)
                }
                BUFFERS => {
                    (*e).line1 < 1 || (*e).line2 > super::ex_docmd_retired::get_highest_fnum()
                }
                LOADED => {
                    let mut b = *self::first_buffer();
                    while !loaded(b) {
                        let next = read::<*mut c_void>(b, 0);
                        if next.is_null() {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        }
                        b = next;
                    }
                    if (*e).line1 < number(b) {
                        return super::ex_docmd_retired::reovim_ex_range_error(0);
                    }
                    b = *self::last_buffer();
                    while !loaded(b) {
                        let next = read::<*mut c_void>(b, 1);
                        if next.is_null() {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        }
                        b = next;
                    }
                    (*e).line2 > number(b)
                }
                WINDOWS => (*e).line2 > reovim_cmd_current_window(ptr::null()),
                TABS => (*e).line2 > reovim_cmd_current_tab(ptr::null()),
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
pub unsafe extern "C-unwind" fn reovim_cmd_addr_error(domain: i32) -> *const u8 {
    unsafe { super::ex_docmd_retired::reovim_ex_range_error(if domain == NONE { 2 } else { 0 }) }
}
