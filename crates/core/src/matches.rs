//! Window-local match storage and search-highlight state controllers.
//! Native owns list nodes, regexp programs and window/buffer state.
#![allow(clippy::too_many_arguments)]
use crate::{
    allocation::{self, AllocationHost},
    command::settings::{self, SettingHost},
    highlight::core::Host as HighlightHost,
    highlight_group::{self, GroupHost, boundary},
    profile,
    regex::{self, MultiMatch, Prog, RegexHost},
    storage::memline,
    value::{self, List, ValueHost},
};
use core::{ffi::c_void, mem, ptr};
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
pub(crate) fn allocation_host() -> *const AllocationHost {
    (&raw const retired::reovim_allocation_host).cast()
}
#[inline(always)]
pub(crate) fn regex_host() -> *const RegexHost {
    (&raw const retired::reovim_regex_host).cast()
}
#[inline(always)]
pub(crate) fn groups_host() -> *const GroupHost {
    (&raw const retired::reovim_highlight_group_host).cast()
}
#[inline(always)]
pub(crate) fn highlight_host() -> *const HighlightHost {
    (&raw const retired::reovim_highlight_core_host).cast()
}
#[inline(always)]
pub(crate) fn memline_host() -> *const memline::Host {
    (&raw const retired::reovim_memline_host).cast()
}
#[inline(always)]
pub(crate) fn settings_host() -> *const SettingHost {
    (&raw const retired::reovim_ex_setting_host).cast()
}
#[inline(always)]
pub(crate) fn values_host() -> *const ValueHost {
    (&raw const retired::reovim_value_host).cast()
}
#[inline(always)]
pub(crate) fn current_window() -> *mut *mut c_void {
    (&raw mut retired::curwin).cast()
}
#[inline(always)]
pub(crate) fn offsets() -> [usize; 10] {
    [
        retired::W_MATCH_HEAD,
        retired::W_NEXT_MATCH_ID,
        retired::W_BUFFER,
        retired::W_CURSOR,
        retired::W_TOPLINE,
        retired::W_NS_HL_ATTR,
        retired::W_P_LIST,
        retired::W_P_WRAP,
        retired::W_SKIPCOL,
        retired::W_LEFTCOL,
    ]
}
#[inline(always)]
pub(crate) fn called_error() -> *const i32 {
    (&raw const retired::called_emsg).cast()
}
#[inline(always)]
pub(crate) fn interrupted() -> *mut bool {
    (&raw mut retired::got_int).cast()
}
#[inline(always)]
pub(crate) fn redraw_time() -> *const i64 {
    (&raw const retired::p_rdt).cast()
}
#[inline(always)]
pub(crate) fn first_line() -> *const i32 {
    (&raw const retired::search_first_line).cast()
}
#[inline(always)]
pub(crate) fn last_line() -> *const i32 {
    (&raw const retired::search_last_line).cast()
}
#[inline(always)]
pub(crate) fn cursor_line() -> *mut i32 {
    (&raw mut retired::search_hl_has_cursor_lnum).cast()
}
#[inline(always)]
pub(crate) fn compatibility() -> *const *const u8 {
    (&raw const retired::p_cpo).cast()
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
pub(crate) fn windows_host() -> *const value::window::WindowHost {
    (&raw const retired::reovim_window_host).cast()
}
#[inline(always)]
pub(crate) fn evaluator_cursor() -> *const value::expression::evaluator::cursor::CursorHost {
    (&raw const retired::reovim_cursor_builtin_host).cast()
}
#[inline(always)]
pub(crate) fn services_host() -> *const crate::command::services::ServiceHost {
    (&raw const retired::reovim_ex_service_host).cast()
}
#[inline(always)]
pub(crate) fn conceal_scratch() -> *mut u8 {
    (&raw mut retired::conceal_scratch).cast()
}
#[inline(always)]
pub(crate) fn trailing_error() -> *const u8 {
    (&raw const retired::e_trailing_arg).cast()
}
unsafe fn field<T>(w: *mut c_void, n: usize) -> *mut T {
    unsafe { w.cast::<u8>().add(offsets()[n]).cast() }
}
unsafe fn head(w: *mut c_void) -> *mut Item {
    unsafe { *field(w, 0) }
}
unsafe fn line(w: *mut c_void, n: i32) -> *mut u8 {
    unsafe { memline::reovim_ml_get_buf(*field(w, 2), n, memline_host()) }
}
unsafe fn length(p: *const u8) -> i32 {
    unsafe {
        {
            let regex = &*regex_host();
            crate::grapheme::reovim_cluster_len(
                p,
                0,
                false,
                regex.grapheme_break(),
                *regex.arabic_shape() != 0 && *regex.terminal_bidi() == 0,
            )
        }
    }
}
unsafe fn has_search_flag(mut text: *const u8) -> bool {
    unsafe {
        while *text != 0 {
            if *text == b'c' {
                return true;
            }
            text = text.add(1)
        }
        false
    }
}
unsafe fn window_attr(w: *mut c_void, n: i32) -> i32 {
    unsafe {
        let attrs = *field::<*mut i32>(w, 5);
        let hl = &*highlight_host();
        *(if !attrs.is_null() && *hl.ns_fast() < 0 {
            attrs
        } else {
            *hl.active_attributes()
        })
        .add(n as usize)
    }
}
unsafe fn free_program(p: *mut Prog) {
    unsafe {
        if !p.is_null() {
            crate::regex::entry_vim_regfree(p)
        }
    }
}
/// # Safety
/// Window match links and Native-owned nodes remain exclusively mutable.
pub unsafe fn get_match(w: *mut c_void, id: i32) -> *mut Item {
    unsafe {
        let mut item = head(w);
        while !item.is_null() && (*item).id != id {
            item = (*item).next
        }
        item
    }
}
/// # Safety
/// Match allocation/regexp ownership transfers back to Native services.
pub unsafe fn match_delete(w: *mut c_void, id: i32, report: bool) -> i32 {
    unsafe {
        if id < 1 {
            if report {
                report_match_error(5, id as i64, ptr::null())
            }
            return -1;
        }
        let mut item = head(w);
        let mut previous = item;
        while !item.is_null() && (*item).id != id {
            previous = item;
            item = (*item).next
        }
        if item.is_null() {
            if report {
                report_match_error(6, id as i64, ptr::null())
            }
            return -1;
        }
        if item == previous {
            *field::<*mut Item>(w, 0) = (*item).next
        } else {
            (*previous).next = (*item).next
        }
        free_program((*item).regexp.prog);
        allocation::reovim_xfree((*item).pattern.cast(), allocation_host());
        let mut redraw = UPD_SOME_VALID;
        if (*item).top != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(
                w,
                (*item).top,
                (*item).bottom,
            );
            redraw = UPD_VALID
        }
        allocation::reovim_xfree((*item).positions.cast(), allocation_host());
        allocation::reovim_xfree(item.cast(), allocation_host());
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, redraw);
        0
    }
}
/// # Safety
/// All match nodes are exclusively owned by this live window.
pub unsafe fn clear_matches(w: *mut c_void) {
    unsafe {
        while !head(w).is_null() {
            let item = head(w);
            let next = (*item).next;
            free_program((*item).regexp.prog);
            allocation::reovim_xfree((*item).pattern.cast(), allocation_host());
            allocation::reovim_xfree((*item).positions.cast(), allocation_host());
            allocation::reovim_xfree(item.cast(), allocation_host());
            *field::<*mut Item>(w, 0) = next;
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, UPD_SOME_VALID)
    }
}
/// # Safety
/// Search and window nodes are live; profile/attribute services obey Native lifetimes.
pub unsafe fn init_search_hl(w: *mut c_void, search: *mut Search) {
    unsafe {
        let mut item = head(w);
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
            (*item).search.buffer = *field(w, 2);
            (*item).search.line = 0;
            (*item).search.first = 0;
            (*item).search.deadline = profile::reovim_profile_setlimit(*redraw_time(), clock());
            item = (*item).next;
        }
        (*search).buffer = *field(w, 2);
        (*search).line = 0;
        (*search).first = 0;
        (*search).attr = window_attr(w, HLF_L);
    }
}
/// # Safety
/// Position array has count initialized elements; first zero line terminates Native matches.
pub unsafe fn next_search_hl_pos(search: *mut Search, n: i32, item: *mut Item, min: i32) -> i32 {
    unsafe {
        let mut found = -1;
        (*search).line = 0;
        for i in (*item).position..(*item).count {
            let p = (*item).positions.add(i as usize);
            if (*p).line == 0 {
                break;
            }
            if (*p).len == 0 && (*p).col < min {
                continue;
            }
            if (*p).line == n {
                if found >= 0 {
                    let first = (*item).positions.add(found as usize);
                    if (*p).col < (*first).col {
                        ptr::swap(p, first)
                    }
                } else {
                    found = i
                }
            }
        }
        (*item).position = 0;
        if found < 0 {
            return 0;
        }
        let p = *(*item).positions.add(found as usize);
        let start = if p.col == 0 { 0 } else { p.col - 1 };
        let end = if p.col == 0 {
            MAXCOL
        } else {
            start.wrapping_add(p.len)
        };
        (*search).line = n;
        (*search).regexp.start[0] = regex::Pos {
            line: 0,
            col: start,
        };
        (*search).regexp.end[0] = regex::Pos { line: 0, col: end };
        (*search).positional = true;
        (*search).cursor = false;
        (*item).position = found + 1;
        1
    }
}
/// # Safety
/// Regexp execution invalidates line pointers; every caller must reacquire them.
pub unsafe fn next_search_hl(
    w: *mut c_void,
    global: *mut Search,
    s: *mut Search,
    n: i32,
    min: i32,
    item: *mut Item,
) {
    unsafe {
        let before = *called_error();
        let mut matched = 0;
        if (n < *first_line() || n > *last_line()) && item.is_null() {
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
            if profile::reovim_profile_passed_limit((*s).deadline, clock()) {
                (*s).line = 0;
                break;
            }
            let col = if (*s).line == 0 {
                0
            } else if !has_search_flag(*compatibility())
                || ((*s).regexp.end[0].line == 0
                    && (*s).regexp.end[0].col <= (*s).regexp.start[0].col)
            {
                let start = (*s).regexp.start[0].col;
                let p = memline::reovim_ml_get_buf((*s).buffer, n, memline_host())
                    .offset(start as isize);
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
                    w,
                    (*s).buffer,
                    n,
                    col,
                    ptr::addr_of_mut!((*s).deadline),
                    &mut timeout,
                    regex_host(),
                );
                if copy {
                    (*item).regexp.prog = (*item).search.regexp.prog
                }
                if *called_error() > before || *interrupted() || timeout != 0 {
                    if s == global {
                        free_program((*s).regexp.prog);
                        settings::reovim_set_no_hlsearch(true, settings_host())
                    }
                    (*s).regexp.prog = ptr::null_mut();
                    (*s).line = 0;
                    *interrupted() = false;
                    break;
                }
            } else if !item.is_null() {
                matched = next_search_hl_pos(s, n, item, col)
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
/// Window/fold/regexp state may change during search; no borrowed line is retained.
pub unsafe fn prepare_search_hl(w: *mut c_void, global: *mut Search, n: i32) {
    unsafe {
        let mut item = head(w);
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
                    while (*s).first > *field::<i32>(w, 4) {
                        if (folding())(w, (*s).first - 1) {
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
/// # Safety
/// Cursor position and match capture zero are initialized Native coordinates.
pub unsafe fn check_cur_search_hl(w: *mut c_void, s: *mut Search) {
    unsafe {
        let cursor = field::<crate::value::mbyte::Position>(w, 3);
        let lines = (*s).regexp.end[0]
            .line
            .wrapping_sub((*s).regexp.start[0].line);
        (*s).cursor = (*cursor).line >= (*s).line
            && (*cursor).line <= (*s).line.wrapping_add(lines)
            && ((*cursor).line > (*s).line || (*cursor).col >= (*s).regexp.start[0].col)
            && ((*cursor).line < (*s).line.wrapping_add(lines)
                || (*cursor).col < (*s).regexp.end[0].col);
    }
}
/// # Safety
/// Line/output pointers are writable and refreshed after each regexp invocation.
pub unsafe fn prepare_search_hl_line(
    w: *mut c_void,
    n: i32,
    min: i32,
    text: *mut *mut u8,
    global: *mut Search,
    attr: *mut i32,
    from_match: *mut bool,
) -> bool {
    unsafe {
        let mut item = head(w);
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
            *text = line(w, n);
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
                    check_cur_search_hl(w, s)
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
/// Match priority order is stable; all output pointers belong to the draw-line caller.
pub unsafe fn update_search_hl(
    w: *mut c_void,
    n: i32,
    col: i32,
    text: *mut *mut u8,
    global: *mut Search,
    concealed: *mut i32,
    conceal: *mut i32,
    eol: bool,
    last: *mut bool,
    from_match: *mut bool,
) -> i32 {
    unsafe {
        let mut item = head(w);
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
                        (*s).current = window_attr(w, HLF_LC);
                        if (*s).current != (*s).attr {
                            *cursor_line() = n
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
                    *text = line(w, n);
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
                            check_cur_search_hl(w, s)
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
        item = head(w);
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
        if *(*text).offset(col as isize) == 0 && (*field::<i32>(w, 6) != 0) && !eol {
            attr = 0
        }
        attr
    }
}
/// # Safety
/// Window wrap/scroll state and match intervals contain Native-valid columns.
pub unsafe fn get_prevcol_hl_flag(w: *mut c_void, global: *mut Search, col: i32) -> bool {
    unsafe {
        let mut previous = col;
        if *field::<i32>(w, if *field::<i32>(w, 7) != 0 { 8 } else { 9 }) > previous {
            previous = previous.wrapping_add(1)
        }
        let has = |s: *mut Search| {
            !(*s).positional
                && (previous == (*s).start || (previous > (*s).start && (*s).end == MAXCOL))
        };
        if has(global) {
            return true;
        }
        let mut item = head(w);
        while !item.is_null() {
            if has(ptr::addr_of_mut!((*item).search)) {
                return true;
            }
            item = (*item).next
        }
        false
    }
}
/// # Safety
/// Ordered match list and character-attribute output remain valid throughout traversal.
pub unsafe fn get_search_match_hl(w: *mut c_void, global: *mut Search, col: i32, attr: *mut i32) {
    unsafe {
        let mut item = head(w);
        let mut processed = false;
        while !item.is_null() || !processed {
            let s = if !processed && (item.is_null() || (*item).priority > 0) {
                processed = true;
                global
            } else {
                ptr::addr_of_mut!((*item).search)
            };
            if col.wrapping_sub(1) == (*s).start && (s == global || !(*s).positional) {
                *attr = (*s).attr
            }
            if s != global && !item.is_null() {
                item = (*item).next
            }
        }
    }
}
/// # Safety
/// Position values and window state may be changed only through the pinned Native services.
pub unsafe fn match_add(
    w: *mut c_void,
    name: *const u8,
    pattern: *const u8,
    priority: i32,
    mut id: i32,
    positions: *mut List,
    conceal: *const u8,
) -> i32 {
    unsafe {
        if *name == 0 || (!pattern.is_null() && *pattern == 0) {
            return -1;
        }
        if id < -1 || id == 0 {
            report_match_error(0, id as i64, ptr::null());
            return -1;
        }
        if id == -1 {
            id = *field(w, 1);
            *field::<i32>(w, 1) = id.wrapping_add(1)
        } else {
            if !get_match(w, id).is_null() {
                report_match_error(1, id as i64, ptr::null());
                return -1;
            }
            if *field::<i32>(w, 1) < id.wrapping_add(100) {
                *field(w, 1) = id.wrapping_add(100)
            }
        }
        let group = highlight_group::reovim_syn_check_group(
            name,
            crate::garray::string_len(name),
            groups_host(),
        );
        if group == 0 {
            return -1;
        }
        let program = if pattern.is_null() {
            ptr::null_mut()
        } else {
            regex::reovim_vim_regcomp(pattern, 1, regex_host())
        };
        if !pattern.is_null() && program.is_null() {
            report_match_error(2, 0, pattern);
            return -1;
        }
        let item =
            allocation::reovim_xcalloc(1, mem::size_of::<Item>(), allocation_host()).cast::<Item>();
        let count = if positions.is_null() {
            0
        } else {
            (*positions).len
        };
        if count > 0 {
            (*item).positions = allocation::reovim_xcalloc(
                count as usize,
                mem::size_of::<Position>(),
                allocation_host(),
            )
            .cast();
            (*item).count = count
        }
        (*item).id = id;
        (*item).priority = priority;
        (*item).pattern = if pattern.is_null() {
            ptr::null_mut()
        } else {
            allocation::reovim_xstrdup(pattern, allocation_host())
        };
        (*item).group = group;
        (*item).regexp.prog = program;
        (*item).regexp.ic = 0;
        (*item).regexp.maxcol = 0;
        (*item).conceal = if conceal.is_null() {
            0
        } else {
            crate::utf8::reovim_utf_ptr2char(conceal)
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
                        report_match_error(3, index, ptr::null());
                        failed = true;
                        break;
                    }
                    n = value::reovim_tv_get_number_chk(
                        values_host(),
                        ptr::addr_of!((*entry).value),
                        &mut error,
                    ) as i32;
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
                            values_host(),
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
                                values_host(),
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
                    report_match_error(4, index, ptr::null());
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
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(w, top, bottom);
                (*item).top = top;
                (*item).bottom = bottom;
                redraw = UPD_VALID
            }
        }
        if failed {
            free_program(program);
            allocation::reovim_xfree((*item).pattern.cast(), allocation_host());
            allocation::reovim_xfree((*item).positions.cast(), allocation_host());
            allocation::reovim_xfree(item.cast(), allocation_host());
            return -1;
        }
        let mut current = head(w);
        let mut previous = current;
        while !current.is_null() && priority >= (*current).priority {
            previous = current;
            current = (*current).next
        }
        if current == previous {
            *field(w, 0) = item
        } else {
            (*previous).next = item
        }
        (*item).next = current;
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, redraw);
        id
    }
}

unsafe fn report_match_error(code: i32, value: i64, text: *const u8) {
    unsafe {
        let messages = &*(&raw const crate::message::retired::reovim_message_core_host)
            .cast::<crate::message::Host>();
        let format = *error_texts().add(code as usize);
        if matches!(code, 7..=9 | 15) {
            let text = if code == 15 {
                format
            } else {
                (crate::input::prompt::prompt_hf::translate)(format)
            };
            crate::message::reovim_emsg(text, messages);
        } else if matches!(code, 2 | 12) {
            let text = if code == 12 {
                c"matchaddpos()".as_ptr().cast()
            } else {
                text
            };
            crate::message::typed_error(format, text, false, messages);
        } else {
            let number = if matches!(code, 3 | 4 | 10 | 11 | 13 | 14) {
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
                messages,
            );
        }
    }
}
