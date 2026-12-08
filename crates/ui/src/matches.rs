//! Window-local match storage and search-highlight state controllers.
//! Native owns list nodes, regexp programs and window/buffer state.
#![allow(clippy::too_many_arguments)]
use crate::{
    allocation::{self},
    highlight_group::{self, boundary},
    regex::{self, MultiMatch, Prog},
    storage::memline,
    value::{self, List},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_state::typed_refs::{LiveWindow, WindowRef, win};
pub mod abi;
pub mod builtins;
pub mod retired;
const MAXCOL: i32 = i32::MAX;
/// `HLF_L` and `HLF_LC` (highlight_defs.h).
const HLF_L: i32 = 8;
const HLF_LC: i32 = 9;
/// `UPD_SOME_VALID` and `UPD_VALID` (drawscreen.h).
const UPD_SOME_VALID: i32 = 35;
const UPD_VALID: i32 = 10;
#[repr(C)]
pub struct Search {
    pub regexp: MultiMatch,
    pub buffer: *mut c_void,
    pub line: i32,
    pub attr: i32,
    pub current: i32,
    pub first: i32,
    pub start: i32,
    pub end: i32,
    pub positional: bool,
    pub cursor: bool,
    pub deadline: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub line: i32,
    pub col: i32,
    pub len: i32,
}
#[repr(C)]
pub struct Item {
    pub next: *mut Item,
    pub id: i32,
    pub priority: i32,
    pub pattern: *mut u8,
    pub regexp: MultiMatch,
    pub positions: *mut Position,
    pub count: i32,
    pub position: i32,
    pub top: i32,
    pub bottom: i32,
    pub search: Search,
    pub group: i32,
    pub conceal: i32,
}
#[inline(always)]
pub(crate) fn current_window() -> *mut *mut c_void {
    retired::curwin.get().cast()
}
#[inline(always)]
pub(crate) fn interrupted() -> *mut bool {
    retired::got_int.get().cast()
}
#[inline(always)]
pub(crate) fn redraw_time() -> *const i64 {
    retired::p_rdt.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn compatibility() -> *const *const u8 {
    retired::p_cpo.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn clock() -> unsafe extern "C" fn() -> u64 {
    crate::os_time::reovim_os_hrtime
}
#[inline(always)]
pub(crate) fn folding() -> unsafe extern "C" fn(*mut c_void, i32) -> bool {
    retired::reovim_match_folding
}
#[inline(always)]
pub(crate) fn error_texts() -> *const *const u8 {
    (&raw const retired::reovim_match_error_texts).cast()
}
#[inline(always)]
pub(crate) fn trailing_error() -> *const u8 {
    (&raw const retired::e_trailing_arg).cast()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum MatchError {
    InvalidIdAdd = 0,
    IdTaken = 1,
    InvalidArg2 = 2,
    EmptyListAtPos = 3,
    ListOrNumAtPos = 4,
    InvalidIdDelete = 5,
    IdNotFound = 6,
    DictRequired = 7,
    InvalidWindow = 8,
    ListRequired = 9,
    ListItemNotDict = 10,
    ListItemMissingKey = 11,
    MatchAddPosListArg = 12,
    ReservedIdMatchAdd = 13,
    ReservedIdMatchAddPos = 14,
    InvalidCmd = 15,
}

impl MatchError {
    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(crate) const fn is_plain_emsg(self) -> bool {
        matches!(
            self,
            Self::DictRequired | Self::InvalidWindow | Self::ListRequired | Self::InvalidCmd
        )
    }

    pub(crate) const fn truncates_to_i32(self) -> bool {
        matches!(
            self,
            Self::EmptyListAtPos
                | Self::ListOrNumAtPos
                | Self::ListItemNotDict
                | Self::ListItemMissingKey
                | Self::ReservedIdMatchAdd
                | Self::ReservedIdMatchAddPos
        )
    }
}

fn head_live(win: LiveWindow<'_>) -> *mut Item {
    win.read(win::MATCH_HEAD).cast()
}

pub(crate) fn head(w: WindowRef) -> *mut Item {
    // SAFETY: `w` is a live `WindowRef` on the main editor thread.
    unsafe { w.as_live() }.read(win::MATCH_HEAD).cast()
}

unsafe fn line(win: LiveWindow<'_>, n: i32) -> *mut u8 {
    // SAFETY: `win` has a valid `w_buffer` and `n` is a valid line number.
    unsafe { memline::reovim_ml_get_buf(win.read(win::BUFFER), n) }
}

unsafe fn length(p: *const u8) -> i32 {
    // SAFETY: Caller passes a valid pointer into a NUL-terminated buffer line on the main thread.
    unsafe {
        crate::grapheme::reovim_cluster_len(
            p,
            0,
            false,
            crate::regex::grapheme_break(),
            crate::value::mbyte::arabic_shaping(),
        )
    }
}

fn window_attr(win: LiveWindow<'_>, n: i32) -> i32 {
    let attrs = win.read(win::NS_HL_ATTR);
    // SAFETY: `win` is live and `n` is a valid highlight attribute index (`HLF_*`).
    unsafe {
        *(if !attrs.is_null() && *crate::highlight::core::ns_fast() < 0 {
            attrs
        } else {
            *crate::highlight::core::active_attributes()
        })
        .add(n as usize)
    }
}

unsafe fn free_program(p: *mut Prog) {
    if !p.is_null() {
        // SAFETY: Caller transfers ownership of a live `regprog_T` allocated by `vim_regcomp`.
        unsafe { crate::regex::entry_vim_regfree(p) }
    }
}

pub(crate) fn get_match(w: WindowRef, id: i32) -> *mut Item {
    let mut item = head(w);
    // SAFETY: Match list nodes owned by live `w` form a valid null-terminated singly-linked list.
    unsafe {
        while !item.is_null() && (*item).id != id {
            item = (*item).next
        }
    }
    item
}

pub(crate) fn match_delete(w: WindowRef, id: i32, report: bool) -> i32 {
    if id < 1 {
        if report {
            report_match_error(
                MatchError::InvalidIdDelete,
                MatchErrorArg::Number(id as i64),
            );
        }
        return -1;
    }
    // SAFETY: `w` is a live `WindowRef` whose match list nodes are exclusively owned on the main thread.
    unsafe {
        let mut win = w.as_live_mut();
        let mut item = head_live(win.as_ref());
        let mut previous = item;
        while !item.is_null() && (*item).id != id {
            previous = item;
            item = (*item).next
        }
        if item.is_null() {
            if report {
                report_match_error(MatchError::IdNotFound, MatchErrorArg::Number(id as i64));
            }
            return -1;
        }
        if item == previous {
            win.write(win::MATCH_HEAD, (*item).next.cast());
        } else {
            (*previous).next = (*item).next
        }
        free_program((*item).regexp.prog);
        allocation::reovim_xfree((*item).pattern.cast());
        let mut redraw = UPD_SOME_VALID;
        if (*item).top != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(
                w.as_ptr(),
                (*item).top,
                (*item).bottom,
            );
            redraw = UPD_VALID
        }
        allocation::reovim_xfree((*item).positions.cast());
        allocation::reovim_xfree(item.cast());
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w.as_ptr(), redraw);
        0
    }
}

pub(crate) fn clear_matches(w: WindowRef) {
    // SAFETY: `w` is a live `WindowRef` whose match list nodes are exclusively owned on the main thread.
    unsafe {
        let mut win = w.as_live_mut();
        while !head_live(win.as_ref()).is_null() {
            let item = head_live(win.as_ref());
            let next = (*item).next;
            free_program((*item).regexp.prog);
            allocation::reovim_xfree((*item).pattern.cast());
            allocation::reovim_xfree((*item).positions.cast());
            allocation::reovim_xfree(item.cast());
            win.write(win::MATCH_HEAD, next.cast());
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w.as_ptr(), UPD_SOME_VALID)
    }
}

pub(crate) fn init_search_hl(w: WindowRef, search: &mut Search) {
    // SAFETY: `w` is a live `WindowRef` with valid `w_buffer` and match list on the main thread.
    unsafe {
        let win = w.as_live();
        let buffer = win.read(win::BUFFER);
        let mut item = head_live(win);
        while !item.is_null() {
            ptr::copy_nonoverlapping(
                ptr::addr_of!((*item).regexp),
                ptr::addr_of_mut!((*item).search.regexp),
                1,
            );
            (*item).search.attr = if (*item).group == 0 {
                0
            } else {
                boundary::reovim_group_syn_id2attr((*item).group)
            };
            (*item).search.buffer = buffer;
            (*item).search.line = 0;
            (*item).search.first = 0;
            (*item).search.deadline =
                crate::upcalls_l4_eval::reovim_upcall_l4e_profile_setlimit(*redraw_time(), clock());
            item = (*item).next;
        }
        search.buffer = buffer;
        search.line = 0;
        search.first = 0;
        search.attr = window_attr(win, HLF_L);
    }
}

pub(crate) fn next_search_hl_pos(
    search: &mut Search,
    n: i32,
    positions: &mut [Position],
    position: &mut i32,
    min: i32,
) -> i32 {
    search.line = 0;
    let start_idx = (*position).max(0) as usize;
    let mut found: Option<usize> = None;
    for i in start_idx..positions.len() {
        let p = positions[i];
        if p.line == 0 {
            break;
        }
        if p.len == 0 && p.col < min {
            continue;
        }
        if p.line == n {
            if let Some(first) = found {
                if p.col < positions[first].col {
                    positions.swap(i, first);
                }
            } else {
                found = Some(i);
            }
        }
    }
    *position = 0;
    let Some(found_idx) = found else {
        return 0;
    };
    let p = positions[found_idx];
    let start = if p.col == 0 { 0 } else { p.col - 1 };
    let end = if p.col == 0 {
        MAXCOL
    } else {
        start.wrapping_add(p.len)
    };
    search.line = n;
    search.regexp.start[0] = regex::Pos {
        line: 0,
        col: start,
    };
    search.regexp.end[0] = regex::Pos { line: 0, col: end };
    search.positional = true;
    search.cursor = false;
    *position = (found_idx + 1) as i32;
    1
}

/// # Safety
/// `global` and `s` must be valid `Search` pointers (they may alias); `item` is null or a live `Item`.
pub(crate) unsafe fn next_search_hl(
    w: WindowRef,
    global: *mut Search,
    s: *mut Search,
    n: i32,
    min: i32,
    item: *mut Item,
) {
    // SAFETY: Caller passes live `w`, valid `global`/`s` (possibly equal), and optional `item`.
    unsafe {
        let before = reovim_base::editor_globals::called_emsg();
        let mut matched = 0;
        if (n < reovim_base::editor_globals::search_first_line()
            || n > reovim_base::editor_globals::search_last_line())
            && item.is_null()
        {
            (*s).line = 0;
            return;
        }
        if (*s).line != 0 {
            let last = (*s)
                .line
                .wrapping_add((*s).regexp.end[0].line)
                .wrapping_sub((*s).regexp.start[0].line);
            if n > last {
                (*s).line = 0
            } else if n < last || (*s).regexp.end[0].col > min {
                return;
            }
        }
        // No program and no position list ('hlsearch' with an empty pattern) never
        // matches: skip the per-row deadline clock read that starts the loop.
        if (*s).regexp.prog.is_null() && item.is_null() {
            (*s).line = 0;
            return;
        }
        loop {
            if reovim_features::profile::reovim_profile_passed_limit((*s).deadline, clock()) {
                (*s).line = 0;
                break;
            }
            let col = if (*s).line == 0 {
                0
            } else if !CStr::from_ptr((*compatibility()).cast())
                .to_bytes()
                .contains(&b'c')
                || ((*s).regexp.end[0].line == 0
                    && (*s).regexp.end[0].col <= (*s).regexp.start[0].col)
            {
                let start = (*s).regexp.start[0].col;
                let p = memline::reovim_ml_get_buf((*s).buffer, n).offset(start as isize);
                if *p == 0 {
                    (*s).line = 0;
                    break;
                }
                start.wrapping_add(length(p))
            } else {
                (*s).regexp.end[0].col
            };
            (*s).line = n;
            if s == global
                && item.is_null()
                && !(*s).regexp.prog.is_null()
                && let Some(hit) =
                    crate::search::patterns::lookup_hl_match((*s).buffer, n, col, (*s).regexp.ic)
            {
                match hit {
                    Some((sc, ec)) => {
                        (*s).regexp.start[0] = regex::Pos { line: 0, col: sc };
                        (*s).regexp.end[0] = regex::Pos { line: 0, col: ec };
                        matched = 1;
                    }
                    None => {
                        (*s).line = 0;
                        break;
                    }
                }
            } else if !(*s).regexp.prog.is_null() {
                let copy = s != global
                    && !item.is_null()
                    && s == ptr::addr_of_mut!((*item).search)
                    && (*item).regexp.prog == (*item).search.regexp.prog;
                let mut timeout = 0;
                matched = regex::reovim_vim_regexec_multi(
                    ptr::addr_of_mut!((*s).regexp),
                    w.as_ptr(),
                    (*s).buffer,
                    n,
                    col,
                    ptr::addr_of_mut!((*s).deadline),
                    &mut timeout,
                );
                if copy {
                    (*item).regexp.prog = (*item).search.regexp.prog
                }
                if reovim_base::editor_globals::called_emsg() > before
                    || *interrupted()
                    || timeout != 0
                {
                    if s == global {
                        free_program((*s).regexp.prog);
                        crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(true)
                    }
                    (*s).regexp.prog = ptr::null_mut();
                    (*s).line = 0;
                    *interrupted() = false;
                    break;
                }
            } else if !item.is_null() {
                let count = (*item).count.max(0) as usize;
                let positions = if (*item).positions.is_null() || count == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut((*item).positions, count)
                };
                matched = next_search_hl_pos(&mut *s, n, positions, &mut (*item).position, col);
            }
            if matched == 0 {
                (*s).line = 0;
                break;
            }
            if (*s).regexp.start[0].line > 0
                || (*s).regexp.start[0].col >= min
                || matched > 1
                || (*s).regexp.end[0].col > min
            {
                (*s).line = (*s).line.wrapping_add((*s).regexp.start[0].line);
                break;
            }
        }
    }
}

/// # Safety
/// `global` must be a valid `Search` pointer on the main editor thread.
pub(crate) fn prepare_search_hl(w: WindowRef, global: &mut Search, n: i32) {
    let global: *mut Search = global;
    // SAFETY: `w` is a live `WindowRef` and `global` is a valid `Search` on the main thread.
    unsafe {
        let win = w.as_live();
        let topline = win.topline();
        let mut item = head_live(win);
        let mut processed = false;
        while !item.is_null() || !processed {
            let s = if !processed {
                processed = true;
                global
            } else {
                ptr::addr_of_mut!((*item).search)
            };
            if !(*s).regexp.prog.is_null() && (*s).line == 0 && (*(*s).regexp.prog).flags & 4 != 0 {
                if (*s).first == 0 {
                    (*s).first = n;
                    while (*s).first > topline {
                        if (folding())(w.as_ptr(), (*s).first - 1) {
                            break;
                        }
                        (*s).first -= 1
                    }
                }
                if !item.is_null() {
                    (*item).position = 0
                }
                let mut progressing = true;
                let mut col = 0;
                while (*s).first < n
                    && (!(*s).regexp.prog.is_null() || (!item.is_null() && progressing))
                {
                    next_search_hl(
                        w,
                        global,
                        s,
                        (*s).first,
                        col,
                        if s == global { ptr::null_mut() } else { item },
                    );
                    progressing = !item.is_null() && (*item).position != 0;
                    if (*s).line != 0 {
                        (*s).first = (*s)
                            .line
                            .wrapping_add((*s).regexp.end[0].line)
                            .wrapping_sub((*s).regexp.start[0].line);
                        col = (*s).regexp.end[0].col
                    } else {
                        (*s).first += 1;
                        col = 0
                    }
                }
            }
            if s != global && !item.is_null() {
                item = (*item).next
            }
        }
    }
}

/// Pure Safe Rust check whether `cursor` falls inside a match span starting at `match_line`.
fn is_cursor_in_match(
    cursor_line: i32,
    cursor_col: i32,
    match_line: i32,
    start: regex::Pos,
    end: regex::Pos,
) -> bool {
    let lines = end.line.wrapping_sub(start.line);
    let last_line = match_line.wrapping_add(lines);
    cursor_line >= match_line
        && cursor_line <= last_line
        && (cursor_line > match_line || cursor_col >= start.col)
        && (cursor_line < last_line || cursor_col < end.col)
}

fn check_cur_search_hl(win: LiveWindow<'_>, s: &mut Search) {
    let cursor = win.read(win::CURSOR);
    s.cursor = is_cursor_in_match(
        cursor.line,
        cursor.col,
        s.line,
        s.regexp.start[0],
        s.regexp.end[0],
    );
}

/// # Safety
/// `global` must be a valid `Search` pointer on the main editor thread.
pub(crate) fn prepare_search_hl_line(
    w: WindowRef,
    n: i32,
    min: i32,
    text: &mut *mut u8,
    global: &mut Search,
    attr: &mut i32,
    from_match: &mut bool,
) -> bool {
    let global: *mut Search = global;
    // SAFETY: `w` is a live `WindowRef` and `global` is a valid `Search` on the main thread.
    unsafe {
        let win = w.as_live();
        let mut item = head_live(win);
        let mut processed = false;
        let mut area = false;
        while !item.is_null() || !processed {
            let s = if !processed {
                processed = true;
                global
            } else {
                ptr::addr_of_mut!((*item).search)
            };
            (*s).start = MAXCOL;
            (*s).end = MAXCOL;
            (*s).current = 0;
            (*s).positional = false;
            (*s).cursor = false;
            if !item.is_null() {
                (*item).position = 0
            }
            next_search_hl(
                w,
                global,
                s,
                n,
                min,
                if s == global { ptr::null_mut() } else { item },
            );
            *text = line(win, n);
            if (*s).line != 0 && (*s).line <= n {
                (*s).start = if (*s).line == n {
                    (*s).regexp.start[0].col
                } else {
                    0
                };
                (*s).end = if n
                    == (*s)
                        .line
                        .wrapping_add((*s).regexp.end[0].line)
                        .wrapping_sub((*s).regexp.start[0].line)
                {
                    (*s).regexp.end[0].col
                } else {
                    MAXCOL
                };
                if s == global {
                    check_cur_search_hl(win, &mut *s)
                }
                if (*s).start == (*s).end {
                    let p = (*text).offset((*s).end as isize);
                    (*s).end = (*s).end.wrapping_add(if *p == 0 { 1 } else { length(p) })
                }
                if (*s).start < min {
                    (*s).current = (*s).attr;
                    *attr = (*s).attr;
                    *from_match = s != global
                }
                area = true;
            }
            if s != global && !item.is_null() {
                item = (*item).next
            }
        }
        area
    }
}

/// # Safety
/// `global` must be a valid `Search` pointer on the main editor thread.
pub(crate) fn update_search_hl(
    w: WindowRef,
    n: i32,
    col: i32,
    text: &mut *mut u8,
    global: &mut Search,
    concealed: &mut i32,
    conceal: &mut i32,
    eol: bool,
    last: &mut bool,
    from_match: &mut bool,
) -> i32 {
    let global: *mut Search = global;
    // SAFETY: `w` is a live `WindowRef` and `global` is a valid `Search` on the main thread.
    unsafe {
        let win = w.as_live();
        let mut item = head_live(win);
        let mut processed = false;
        // These calculations are pure until a search step may run external services.
        // Invalidate both caches at that boundary, even for a positional search.
        let mut char_length = None;
        let mut conceal_group = None;
        while !item.is_null() || !processed {
            let s = if !processed && (item.is_null() || (*item).priority > 0) {
                processed = true;
                global
            } else {
                ptr::addr_of_mut!((*item).search)
            };
            if !item.is_null() {
                (*item).position = 0
            }
            let mut progressing = true;
            while !(*s).regexp.prog.is_null() || (!item.is_null() && progressing) {
                if (*s).start != MAXCOL && col >= (*s).start && col < (*s).end {
                    let next = col.wrapping_add(
                        *char_length.get_or_insert_with(|| length((*text).offset(col as isize))),
                    );
                    if (*s).end < next {
                        (*s).end = next
                    }
                    if s == global && (*s).cursor {
                        (*s).current = window_attr(win, HLF_LC);
                        if (*s).current != (*s).attr {
                            reovim_base::editor_globals::set_search_hl_has_cursor_lnum(n)
                        }
                    } else {
                        (*s).current = (*s).attr
                    }
                    if !item.is_null()
                        && s != global
                        && *conceal_group.get_or_insert_with(|| {
                            boundary::reovim_group_syn_name2id(c"Conceal".as_ptr().cast())
                        }) == (*item).group
                    {
                        *concealed = if col == (*s).start { 2 } else { 1 };
                        *conceal = (*item).conceal
                    } else {
                        *concealed = 0
                    }
                } else if col == (*s).end {
                    (*s).current = 0;
                    next_search_hl(
                        w,
                        global,
                        s,
                        n,
                        col,
                        if s == global { ptr::null_mut() } else { item },
                    );
                    progressing = !item.is_null() && (*item).position != 0;
                    *text = line(win, n);
                    char_length = None;
                    conceal_group = None;
                    if (*s).line == n {
                        (*s).start = (*s).regexp.start[0].col;
                        (*s).end = if (*s).regexp.end[0].line == 0 {
                            (*s).regexp.end[0].col
                        } else {
                            MAXCOL
                        };
                        if s == global {
                            check_cur_search_hl(win, &mut *s)
                        }
                        if (*s).start == (*s).end {
                            let p = (*text).offset((*s).end as isize);
                            (*s).end = (*s).end.wrapping_add(if *p == 0 { 1 } else { length(p) })
                        }
                        continue;
                    }
                }
                break;
            }
            if s != global && !item.is_null() {
                item = (*item).next
            }
        }
        *from_match = false;
        let mut attr = (*global).current;
        item = head_live(win);
        processed = false;
        while !item.is_null() || !processed {
            let s = if !processed && (item.is_null() || (*item).priority > 0) {
                processed = true;
                global
            } else {
                ptr::addr_of_mut!((*item).search)
            };
            if (*s).current != 0 {
                attr = (*s).current;
                *last = col.wrapping_add(1) >= (*s).end;
                *from_match = s != global
            }
            if s != global && !item.is_null() {
                item = (*item).next
            }
        }
        if *(*text).offset(col as isize) == 0 && (win.read(win::LIST) != 0) && !eol {
            attr = 0
        }
        attr
    }
}

/// Pure Safe Rust adjustment of `col` against wrap/skipcol/leftcol thresholds.
fn prevcol_adjusted(win: LiveWindow<'_>, col: i32) -> i32 {
    let threshold = if win.read(win::WRAP) != 0 {
        win.skipcol()
    } else {
        win.leftcol()
    };
    if threshold > col {
        col.wrapping_add(1)
    } else {
        col
    }
}

/// Pure Safe Rust check whether `s` starts at or spans past `previous` up to `MAXCOL`.
fn search_has_prevcol_hl(s: &Search, previous: i32) -> bool {
    !s.positional && (previous == s.start || (previous > s.start && s.end == MAXCOL))
}

pub(crate) fn get_prevcol_hl_flag(w: WindowRef, global: &Search, col: i32) -> bool {
    // SAFETY: `w` is a live `WindowRef` with valid `w_p_wrap`, `w_skipcol`, `w_leftcol`, and match list.
    unsafe {
        let win = w.as_live();
        let previous = prevcol_adjusted(win, col);
        if search_has_prevcol_hl(global, previous) {
            return true;
        }
        let mut item = head_live(win);
        while !item.is_null() {
            if search_has_prevcol_hl(&(*item).search, previous) {
                return true;
            }
            item = (*item).next
        }
        false
    }
}

pub(crate) fn get_search_match_hl(w: WindowRef, global: &Search, col: i32, attr: &mut i32) {
    // SAFETY: `w` is a live `WindowRef` with a valid match list on the main thread.
    unsafe {
        let mut item = head_live(w.as_live());
        let mut processed = false;
        while !item.is_null() || !processed {
            let is_global = !processed && (item.is_null() || (*item).priority > 0);
            let s = if is_global {
                processed = true;
                global
            } else {
                &(*item).search
            };
            if col.wrapping_sub(1) == s.start && (is_global || !s.positional) {
                *attr = s.attr
            }
            if !is_global && !item.is_null() {
                item = (*item).next
            }
        }
    }
}

/// # Safety
/// `positions` must be null or a valid Vimscript `List` on the main editor thread.
pub(crate) fn match_add(
    w: WindowRef,
    name: &CStr,
    pattern: Option<&CStr>,
    priority: i32,
    mut id: i32,
    positions: Option<&mut List>,
    conceal: Option<&CStr>,
) -> i32 {
    let positions: *mut List = positions.map_or(ptr::null_mut(), core::ptr::from_mut);
    if name.to_bytes().is_empty() || pattern.is_some_and(|p| p.to_bytes().is_empty()) {
        return -1;
    }
    if id < -1 || id == 0 {
        report_match_error(MatchError::InvalidIdAdd, MatchErrorArg::Number(id as i64));
        return -1;
    }
    // SAFETY: `w` is a live `WindowRef` and `positions` (if non-null) is a valid Vimscript `List`.
    unsafe {
        let mut win = w.as_live_mut();
        if id == -1 {
            id = win.read(win::NEXT_MATCH_ID);
            win.write(win::NEXT_MATCH_ID, id.wrapping_add(1));
        } else {
            if !get_match(w, id).is_null() {
                report_match_error(MatchError::IdTaken, MatchErrorArg::Number(id as i64));
                return -1;
            }
            if win.read(win::NEXT_MATCH_ID) < id.wrapping_add(100) {
                win.write(win::NEXT_MATCH_ID, id.wrapping_add(100));
            }
        }
        let group =
            highlight_group::reovim_syn_check_group(name.as_ptr().cast(), name.to_bytes().len());
        if group == 0 {
            return -1;
        }
        let program = match pattern {
            None => ptr::null_mut(),
            Some(pat) => {
                let p = regex::reovim_vim_regcomp(pat.as_ptr().cast(), 1);
                if p.is_null() {
                    report_match_error(MatchError::InvalidArg2, MatchErrorArg::Text(pat));
                    return -1;
                }
                p
            }
        };
        let item = allocation::reovim_xcalloc(1, mem::size_of::<Item>()).cast::<Item>();
        let count = if positions.is_null() {
            0
        } else {
            (*positions).len
        };
        if count > 0 {
            (*item).positions =
                allocation::reovim_xcalloc(count as usize, mem::size_of::<Position>()).cast();
            (*item).count = count
        }
        (*item).id = id;
        (*item).priority = priority;
        (*item).pattern = match pattern {
            None => ptr::null_mut(),
            Some(pat) => allocation::reovim_xstrdup(pat.as_ptr().cast()),
        };
        (*item).group = group;
        (*item).regexp.prog = program;
        (*item).regexp.ic = 0;
        (*item).regexp.maxcol = 0;
        (*item).conceal = match conceal {
            None => 0,
            Some(c) => crate::utf8::reovim_utf_ptr2char(c.as_ptr().cast()),
        };
        let mut redraw = UPD_SOME_VALID;
        let mut failed = false;
        if !positions.is_null() {
            let (mut top, mut bottom, mut i, mut index) = (0, 0, 0usize, 0i64);
            let mut li = (*positions).first;
            while !li.is_null() {
                let next = (*li).next;
                let tv = &(*li).value;
                let (mut n, mut col, mut len) = (0, 0, 1);
                let mut error = false;
                if tv.kind == 4 {
                    let sub = tv.data.list;
                    let mut entry = if sub.is_null() {
                        ptr::null_mut()
                    } else {
                        (*sub).first
                    };
                    if entry.is_null() {
                        report_match_error(
                            MatchError::EmptyListAtPos,
                            MatchErrorArg::Number(index),
                        );
                        failed = true;
                        break;
                    }
                    n = value::reovim_tv_get_number_chk(ptr::addr_of!((*entry).value), &mut error)
                        as i32;
                    if error {
                        failed = true;
                        break;
                    }
                    if n <= 0 {
                        li = next;
                        index += 1;
                        continue;
                    }
                    (*(*item).positions.add(i)).line = n;
                    entry = (*entry).next;
                    if !entry.is_null() {
                        col = value::reovim_tv_get_number_chk(
                            ptr::addr_of!((*entry).value),
                            &mut error,
                        ) as i32;
                        if error {
                            failed = true;
                            break;
                        }
                        if col < 0 {
                            li = next;
                            index += 1;
                            continue;
                        }
                        entry = (*entry).next;
                        if !entry.is_null() {
                            len = value::reovim_tv_get_number_chk(
                                ptr::addr_of!((*entry).value),
                                &mut error,
                            ) as i32;
                            if len < 0 {
                                li = next;
                                index += 1;
                                continue;
                            }
                            if error {
                                failed = true;
                                break;
                            }
                        }
                    }
                    (*(*item).positions.add(i)).col = col;
                    (*(*item).positions.add(i)).len = len;
                } else if tv.kind == 1 {
                    if tv.data.number <= 0 {
                        li = next;
                        index += 1;
                        continue;
                    }
                    *(*item).positions.add(i) = Position {
                        line: tv.data.number as i32,
                        col: 0,
                        len: 0,
                    };
                } else {
                    report_match_error(MatchError::ListOrNumAtPos, MatchErrorArg::Number(index));
                    failed = true;
                    break;
                }
                // Native whole-line number entries deliberately leave local n zero.
                if top == 0 || n < top {
                    top = n
                }
                if bottom == 0 || n >= bottom {
                    bottom = n.wrapping_add(1)
                }
                i += 1;
                index += 1;
                li = next;
            }
            if !failed && top != 0 {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(
                    w.as_ptr(),
                    top,
                    bottom,
                );
                (*item).top = top;
                (*item).bottom = bottom;
                redraw = UPD_VALID
            }
        }
        if failed {
            free_program(program);
            allocation::reovim_xfree((*item).pattern.cast());
            allocation::reovim_xfree((*item).positions.cast());
            allocation::reovim_xfree(item.cast());
            return -1;
        }
        let mut current = head_live(win.as_ref());
        let mut previous = current;
        while !current.is_null() && priority >= (*current).priority {
            previous = current;
            current = (*current).next
        }
        if current == previous {
            win.write(win::MATCH_HEAD, item.cast());
        } else {
            (*previous).next = item
        }
        (*item).next = current;
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w.as_ptr(), redraw);
        id
    }
}

pub(crate) enum MatchErrorArg<'a> {
    Plain,
    Number(i64),
    Text(&'a CStr),
}

pub(crate) fn report_match_error(err: MatchError, arg: MatchErrorArg<'_>) {
    // SAFETY: `reovim_match_error_texts` has 16 static NUL-terminated entries matching `MatchError`.
    unsafe {
        let format = *error_texts().add(err.index());
        match arg {
            MatchErrorArg::Plain if err == MatchError::MatchAddPosListArg => {
                crate::message::typed_error(format, c"matchaddpos()".as_ptr().cast(), false);
            }
            MatchErrorArg::Plain => {
                debug_assert!(err.is_plain_emsg());
                crate::message::reovim_emsg(format);
            }
            MatchErrorArg::Text(text) => {
                crate::message::typed_error(format, text.as_ptr().cast(), false);
            }
            MatchErrorArg::Number(value) => {
                let number = if err.truncates_to_i32() {
                    value as i32 as i64
                } else {
                    value
                };
                crate::message::typed_error_value(
                    format,
                    crate::value::Value {
                        kind: 1,
                        lock: 0,
                        data: crate::value::Payload { number },
                    },
                    false,
                );
            }
        }
    }
}

#[cfg(test)]
mod matches_safe_tests {
    use super::{MAXCOL, MatchError, Search, is_cursor_in_match, search_has_prevcol_hl};
    use crate::regex::{MultiMatch, Pos};
    use core::ptr;

    fn dummy_search(start: i32, end: i32, positional: bool) -> Search {
        Search {
            regexp: MultiMatch {
                prog: ptr::null_mut(),
                start: [Pos {
                    line: 0,
                    col: start,
                }; 10],
                end: [Pos { line: 0, col: end }; 10],
                ic: 0,
                col: 0,
                maxcol: 0,
            },
            buffer: ptr::null_mut(),
            line: 1,
            attr: 0,
            current: 0,
            first: 0,
            start,
            end,
            positional,
            cursor: false,
            deadline: 0,
        }
    }

    #[test]
    fn search_has_prevcol_hl_checks_positional_start_and_maxcol() {
        assert!(search_has_prevcol_hl(&dummy_search(4, 8, false), 4));
        assert!(!search_has_prevcol_hl(&dummy_search(4, 8, false), 5));
        assert!(search_has_prevcol_hl(&dummy_search(4, MAXCOL, false), 5));
        assert!(!search_has_prevcol_hl(&dummy_search(4, MAXCOL, true), 4));
        assert!(!search_has_prevcol_hl(&dummy_search(4, MAXCOL, true), 5));
    }

    #[test]
    fn match_error_indices_and_classifications() {
        let cases = [
            (MatchError::InvalidIdAdd, 0, false, false),
            (MatchError::IdTaken, 1, false, false),
            (MatchError::InvalidArg2, 2, false, false),
            (MatchError::EmptyListAtPos, 3, false, true),
            (MatchError::ListOrNumAtPos, 4, false, true),
            (MatchError::InvalidIdDelete, 5, false, false),
            (MatchError::IdNotFound, 6, false, false),
            (MatchError::DictRequired, 7, true, false),
            (MatchError::InvalidWindow, 8, true, false),
            (MatchError::ListRequired, 9, true, false),
            (MatchError::ListItemNotDict, 10, false, true),
            (MatchError::ListItemMissingKey, 11, false, true),
            (MatchError::MatchAddPosListArg, 12, false, false),
            (MatchError::ReservedIdMatchAdd, 13, false, true),
            (MatchError::ReservedIdMatchAddPos, 14, false, true),
            (MatchError::InvalidCmd, 15, true, false),
        ];
        for (err, idx, plain, trunc) in cases {
            assert_eq!(err.index(), idx);
            assert_eq!(err.is_plain_emsg(), plain);
            assert_eq!(err.truncates_to_i32(), trunc);
        }
    }

    #[test]
    fn is_cursor_in_match_handles_single_and_multiline_boundaries() {
        let start = Pos { line: 0, col: 4 };
        let end = Pos { line: 0, col: 8 };
        assert!(!is_cursor_in_match(10, 3, 10, start, end));
        assert!(is_cursor_in_match(10, 4, 10, start, end));
        assert!(is_cursor_in_match(10, 7, 10, start, end));
        assert!(!is_cursor_in_match(10, 8, 10, start, end));
        assert!(!is_cursor_in_match(9, 5, 10, start, end));
        assert!(!is_cursor_in_match(11, 5, 10, start, end));

        // Multiline match spanning lines 10..=12, col 5 on line 10 to col 3 on line 12.
        let m_start = Pos { line: 0, col: 5 };
        let m_end = Pos { line: 2, col: 3 };
        assert!(!is_cursor_in_match(10, 4, 10, m_start, m_end));
        assert!(is_cursor_in_match(10, 5, 10, m_start, m_end));
        assert!(is_cursor_in_match(11, 0, 10, m_start, m_end));
        assert!(is_cursor_in_match(12, 2, 10, m_start, m_end));
        assert!(!is_cursor_in_match(12, 3, 10, m_start, m_end));
    }
}
