//! Ex address domains and count parsing borrow live Native state.
pub use crate::value::abi_types::Exarg;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    text::reovim_text_skipwhite,
    value::expression::text::reovim_getdigits_int32,
};
use core::{ffi::c_void, mem, ptr, slice};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveTabpage, LiveWindow, TabpageRef, WindowRef, buf, tab, win,
};

#[inline(always)]
pub(crate) fn first_buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::firstbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn last_buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::lastbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn cur_buffer() -> *mut c_void {
    // SAFETY: Editor main thread has initialized `curbuf`.
    unsafe { *buffer() }
}
#[inline(always)]
pub(crate) fn window() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn cur_window() -> *mut c_void {
    // SAFETY: Editor main thread has initialized `curwin`.
    unsafe { *window() }
}
#[inline(always)]
pub(crate) fn first_window() -> *mut *mut c_void {
    crate::startup::globals_retired::firstwin
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn tab() -> *mut *mut c_void {
    crate::startup::globals_retired::curtab
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn first_tab() -> *mut *mut c_void {
    crate::startup::globals_retired::first_tabpage
        .get()
        .cast::<*mut c_void>()
}
#[inline(always)]
pub(crate) fn ids() -> &'static [i32] {
    &super::ex_docmd_retired::reovim_ex_range_ids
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
pub(super) fn lines() -> i32 {
    // SAFETY: Main-thread `curbuf` has a valid line count field.
    unsafe { BufferRef::from_raw_unchecked(*self::buffer()).read(buf::LINES) }
}
/// Returns the argument list length (`w_alist->al_ga.ga_len`) for `win`.
pub(super) fn win_arglist_len(win: *mut c_void) -> i32 {
    // SAFETY: Caller passes a valid `win_T*` whose `w_alist` points to a live `alist_T` (`ga_len` at offset 0).
    unsafe {
        let alist = WindowRef::from_raw_unchecked(win).read(win::ALIST);
        *alist.cast::<i32>()
    }
}
fn arguments() -> i32 {
    win_arglist_len(cur_window())
}
fn loaded(b: LiveBuffer<'_>) -> bool {
    !b.read(buf::MEMFILE).is_null()
}
fn number(b: LiveBuffer<'_>) -> i32 {
    b.read(buf::NUMBER)
}
pub(crate) extern "C" fn reovim_cmd_current_window(win: *const c_void) -> i32 {
    // SAFETY: Main-thread `firstwin` list is initialized; `win` is only compared by pointer identity.
    unsafe {
        let mut p = *self::first_window();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == win.cast_mut() {
                break;
            }
            p = WindowRef::from_raw_unchecked(p).read(win::NEXT);
        }
        nr
    }
}
pub(crate) extern "C" fn reovim_cmd_current_tab(tab: *const c_void) -> i32 {
    // SAFETY: Main-thread `first_tabpage` list is initialized; `tab` is only compared by pointer identity.
    unsafe {
        let mut p = *self::first_tab();
        let mut nr = 0;
        while !p.is_null() {
            nr += 1;
            if p == tab.cast_mut() {
                break;
            }
            p = TabpageRef::from_raw_unchecked(p).read(tab::NEXT);
        }
        nr
    }
}
/// # Safety
/// Buffer chain is nonempty and Native loaded/unloaded links remain valid.
pub fn reovim_cmd_buffer_count(domain: i32, line: i32, offset: i32) -> i32 {
    // SAFETY: Main-thread buffer list is initialized and nonempty.
    unsafe {
        let mut count = offset;
        let mut b = LiveBuffer::from_raw(*self::first_buffer()).expect("firstbuf is non-null");
        while let Some(next_b) = LiveBuffer::from_raw(b.read(buf::NEXT)) {
            if number(b) >= line {
                break;
            }
            b = next_b;
        }
        let step_field = if offset < 0 { buf::PREV } else { buf::NEXT };
        while count != 0 {
            count += if count < 0 { 1 } else { -1 };
            let Some(next_b) = LiveBuffer::from_raw(b.read(step_field)) else {
                break;
            };
            b = next_b;
            if domain == LOADED {
                while !loaded(b) {
                    let Some(next_b) = LiveBuffer::from_raw(b.read(step_field)) else {
                        break;
                    };
                    b = next_b;
                }
            }
        }
        if domain == LOADED {
            let back_field = if offset >= 0 { buf::PREV } else { buf::NEXT };
            while !loaded(b) {
                let Some(next_b) = LiveBuffer::from_raw(b.read(back_field)) else {
                    break;
                };
                b = next_b;
            }
        }
        number(b)
    }
}
/// Map a `:wincmd` subcommand byte to its Ex address domain, or `None` if unrecognized.
pub(crate) fn window_cmd_addr_domain(ch: u8) -> Option<i32> {
    match ch {
        b'S' | 19 | b's' | 14 | b'n' | b'j' | 10 | b'k' | 11 | b'T' | 18 | b'r' | b'R' | b'K'
        | b'J' | b'+' | b'-' | 31 | b'_' | b'|' | b']' | 29 | b'g' | 7 | 22 | b'v' | b'h' | 8
        | b'l' | 12 | b'H' | b'L' | b'>' | b'<' | b'}' | b'f' | b'F' | 6 | b'i' | 9 | b'd' | 4 => {
            Some(OTHER)
        }
        30 | b'^' => Some(BUFFERS),
        17 | b'q' | 3 | b'c' | 15 | b'o' | 23 | b'w' | b'W' | b'x' | 24 => Some(WINDOWS),
        26 | b'z' | b'P' | b't' | 20 | b'b' | 2 | b'p' | 16 | b'=' | 13 => Some(NONE),
        _ => None,
    }
}

/// Apply a command count to `(line1, line2, addr_count)` according to `addr_type`.
pub(crate) fn apply_cmd_count(
    addr_type: i32,
    line1: &mut i32,
    line2: &mut i32,
    addr_count: &mut i32,
    count: i32,
    validate: bool,
    max_lines: i32,
) {
    if addr_type != LINES {
        *line2 = count;
        if *addr_count == 0 {
            *addr_count = 1;
        }
    } else {
        *line1 = *line2;
        let delta = count.wrapping_sub(1);
        *line2 = if *line2 >= i32::MAX.wrapping_sub(delta) {
            i32::MAX
        } else {
            (*line2).wrapping_add(delta)
        };
        *addr_count += 1;
        if validate && *line2 > max_lines {
            *line2 = max_lines;
        }
    }
}

/// Normalize a zero range endpoint to line 1 when `EX_ZEROR` (`0x1000`) is not set.
pub(crate) fn correct_zero_range(argt: u32, line1: &mut i32, line2: &mut i32) {
    if argt & 0x1000 == 0 {
        if *line1 == 0 {
            *line1 = 1;
        }
        if *line2 == 0 {
            *line2 = 1;
        }
    }
}

/// Return `true` if `arg` begins with a parseable Ex count for command flags `argt`.
pub(crate) fn is_count_token_valid(argt: u32, arg: &[u8]) -> bool {
    if argt & 0x400 == 0 {
        return false;
    }
    let Some(&first) = arg.first() else {
        return false;
    };
    if !first.is_ascii_digit() {
        return false;
    }
    if argt & 0x8000 != 0 {
        let tail = arg[1..].iter().copied().find(|b| !b.is_ascii_digit());
        if let Some(b) = tail
            && !matches!(b, b' ' | b'\t')
        {
            return false;
        }
    }
    true
}

/// # Safety
/// Argument and exarg are valid; unrecognized commands leave the domain unchanged.
pub unsafe extern "C" fn reovim_cmd_window_address(arg: *const u8, e: *mut Exarg) {
    // SAFETY: Caller passes valid readable `arg` byte pointer and writable `e`.
    unsafe {
        if let Some(domain) = window_cmd_addr_domain(*arg) {
            (*e).addr_type = domain;
        }
    }
}
/// # Safety
/// Exarg and command table are valid; callbacks retain Native reentry semantics.
pub unsafe extern "C-unwind" fn reovim_cmd_set_address(e: *mut Exarg, p: *mut u8) {
    // SAFETY: `e` is a valid writable `Exarg`, `p` is null or NUL-terminated, and `cmdidx` indexes `CMDNAMES`.
    unsafe {
        if (*e).cmdidx < 0 {
            return;
        }
        (*e).addr_type = if (*e).cmdidx != super::lookup::count() {
            super::ex_docmd_retired::CMDNAMES.0[(*e).cmdidx as usize].address
        } else {
            LINES
        };
        if (*e).cmdidx == self::ids()[0] && !p.is_null() {
            reovim_cmd_window_address(reovim_text_skipwhite(p), e);
        }
        if ((*e).cmdidx == self::ids()[1] || (*e).cmdidx == self::ids()[2])
            && crate::storage::buffer::bt_quickfix(*self::buffer())
        {
            (*e).addr_type = OTHER;
        }
    }
}
/// # Safety
/// Live Native window, buffer, tab and quickfix state are valid.
pub unsafe extern "C" fn reovim_cmd_default_range(e: *mut Exarg) -> i32 {
    // SAFETY: `e` is a valid `Exarg`, and main-thread `curwin`/`curbuf`/`curtab` are initialized.
    unsafe {
        match (*e).addr_type {
            LINES | OTHER => LiveWindow::from_raw(*self::window())
                .expect("curwin is non-null")
                .read(win::CURSOR)
                .line
                .min(lines()),
            WINDOWS => reovim_cmd_current_window(*self::window()),
            ARGUMENTS => (LiveWindow::from_raw(*self::window())
                .expect("curwin is non-null")
                .read(win::ARG_INDEX)
                + 1)
            .min(arguments()),
            LOADED | BUFFERS => {
                number(LiveBuffer::from_raw(*self::buffer()).expect("curbuf is non-null"))
            }
            TABS => reovim_cmd_current_tab(*self::tab()),
            RELATIVE | UNSIGNED => 1,
            QUICKFIX => super::ex_docmd_retired::qf_get_cur_idx(e.cast()) as i32,
            VALID => super::ex_docmd_retired::qf_get_cur_valid_idx(e.cast()),
            _ => 0,
        }
    }
}
/// # Safety
/// Exarg and Native address-domain storage obey the original DFLALL contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_all_range(e: *mut Exarg) {
    // SAFETY: `e` is a valid writable `Exarg` and main-thread buffer/window/tab globals are initialized.
    unsafe {
        (*e).line1 = 1;
        match (*e).addr_type {
            LINES | OTHER => (*e).line2 = lines(),
            LOADED => {
                let mut b =
                    LiveBuffer::from_raw(*self::first_buffer()).expect("firstbuf is non-null");
                while !loaded(b)
                    && let Some(next_b) = LiveBuffer::from_raw(b.read(buf::NEXT))
                {
                    b = next_b;
                }
                (*e).line1 = number(b);
                b = LiveBuffer::from_raw(*self::last_buffer()).expect("lastbuf is non-null");
                while !loaded(b)
                    && let Some(prev_b) = LiveBuffer::from_raw(b.read(buf::PREV))
                {
                    b = prev_b;
                }
                (*e).line2 = number(b);
            }
            BUFFERS => {
                (*e).line1 =
                    number(LiveBuffer::from_raw(*self::first_buffer()).expect("firstbuf non-null"));
                (*e).line2 =
                    number(LiveBuffer::from_raw(*self::last_buffer()).expect("lastbuf non-null"));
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
                (*e).line2 = super::ex_docmd_retired::qf_get_valid_size(e.cast()) as i32;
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
    // SAFETY: `e` is a valid writable `Exarg` and current buffer is live when `validate` is set.
    unsafe {
        let max_lines = if validate && (*e).addr_type == LINES {
            lines()
        } else {
            0
        };
        apply_cmd_count(
            (*e).addr_type,
            &mut (*e).line1,
            &mut (*e).line2,
            &mut (*e).addr_count,
            count,
            validate,
            max_lines,
        );
    }
}
/// # Safety
/// Nonempty argument arrays belong to Native allocation services; strings are borrowed.
pub unsafe extern "C" fn reovim_cmd_shift_args(e: *mut Exarg) {
    // SAFETY: `e` is a valid `Exarg` with non-null `args`/`arglens` allocated via `xcalloc` and `argc > 0`.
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
    // SAFETY: `e` is a valid writable `Exarg` with NUL-terminated `(*e).arg`.
    unsafe {
        let arg_len = crate::garray::string_len((*e).arg);
        let arg_bytes = slice::from_raw_parts((*e).arg, arg_len);
        if !is_count_token_valid((*e).argt, arg_bytes) {
            return 1;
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
    // SAFETY: `e` is a valid writable `Exarg`.
    unsafe {
        correct_zero_range((*e).argt, &mut (*e).line1, &mut (*e).line2);
    }
}
/// # Safety
/// Exarg and Native address-domain globals/callbacks retain original lifetime contracts.
pub unsafe extern "C-unwind" fn reovim_cmd_invalid_range(e: *mut Exarg) -> *mut u8 {
    // SAFETY: `e` is a valid `Exarg` and main-thread buffer/window/tab/quickfix state is initialized.
    unsafe {
        if (*e).line1 < 0 || (*e).line2 < 0 || (*e).line1 > (*e).line2 {
            return super::ex_docmd_retired::reovim_ex_range_error(0);
        }
        if (*e).argt & 1 != 0 {
            let invalid = match (*e).addr_type {
                LINES => {
                    let extra =
                        i32::from((*e).cmdidx == self::ids()[3] || (*e).cmdidx == self::ids()[4]);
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
                    let mut b =
                        LiveBuffer::from_raw(*self::first_buffer()).expect("firstbuf is non-null");
                    while !loaded(b) {
                        let Some(next_b) = LiveBuffer::from_raw(b.read(buf::NEXT)) else {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        };
                        b = next_b;
                    }
                    if (*e).line1 < number(b) {
                        return super::ex_docmd_retired::reovim_ex_range_error(0);
                    }
                    b = LiveBuffer::from_raw(*self::last_buffer()).expect("lastbuf is non-null");
                    while !loaded(b) {
                        let Some(prev_b) = LiveBuffer::from_raw(b.read(buf::PREV)) else {
                            return super::ex_docmd_retired::reovim_ex_range_error(0);
                        };
                        b = prev_b;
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
                        && (*e).line2 as usize
                            > super::ex_docmd_retired::qf_get_valid_size(e.cast()))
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
/// Returns the translated address error message for the given range domain.
pub extern "C-unwind" fn reovim_cmd_addr_error(domain: i32) -> *const u8 {
    super::ex_docmd_retired::reovim_ex_range_error(if domain == NONE { 2 } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_cmd_addr_domain_classifies_commands() {
        assert_eq!(window_cmd_addr_domain(b'j'), Some(OTHER));
        assert_eq!(window_cmd_addr_domain(b'^'), Some(BUFFERS));
        assert_eq!(window_cmd_addr_domain(b'q'), Some(WINDOWS));
        assert_eq!(window_cmd_addr_domain(b'='), Some(NONE));
        assert_eq!(window_cmd_addr_domain(b'?'), None);
    }

    #[test]
    fn apply_cmd_count_handles_lines_non_lines_clamp_and_saturation() {
        let (mut l1, mut l2, mut cnt) = (1, 10, 0);
        apply_cmd_count(LINES, &mut l1, &mut l2, &mut cnt, 5, true, 12);
        assert_eq!((l1, l2, cnt), (10, 12, 1));

        let (mut l1, mut l2, mut cnt) = (1, i32::MAX - 2, 1);
        apply_cmd_count(LINES, &mut l1, &mut l2, &mut cnt, 10, false, 0);
        assert_eq!((l1, l2, cnt), (i32::MAX - 2, i32::MAX, 2));

        let (mut l1, mut l2, mut cnt) = (1, 3, 0);
        apply_cmd_count(WINDOWS, &mut l1, &mut l2, &mut cnt, 4, true, 10);
        assert_eq!((l1, l2, cnt), (1, 4, 1));
    }

    #[test]
    fn correct_zero_range_respects_zero_flag() {
        let (mut l1, mut l2) = (0, 0);
        correct_zero_range(0, &mut l1, &mut l2);
        assert_eq!((l1, l2), (1, 1));

        let (mut l1, mut l2) = (0, 0);
        correct_zero_range(0x1000, &mut l1, &mut l2);
        assert_eq!((l1, l2), (0, 0));
    }

    #[test]
    fn is_count_token_valid_checks_flags_and_word_boundary() {
        assert!(!is_count_token_valid(0, b"12"));
        assert!(!is_count_token_valid(0x400, b""));
        assert!(!is_count_token_valid(0x400, b"abc"));
        assert!(is_count_token_valid(0x400, b"12abc"));
        assert!(!is_count_token_valid(0x400 | 0x8000, b"12abc"));
        assert!(is_count_token_valid(0x400 | 0x8000, b"12 foo"));
        assert!(is_count_token_valid(0x400 | 0x8000, b"12\tbar"));
        assert!(is_count_token_valid(0x400 | 0x8000, b"12"));
    }
}
