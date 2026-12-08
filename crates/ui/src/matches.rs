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
    ptr,
};
use reovim_state::typed_refs::{LiveWindow, WindowRef, win};
use std::ffi::CString;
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

const fn empty_multimatch() -> MultiMatch {
    MultiMatch {
        prog: ptr::null_mut(),
        start: [regex::Pos { line: 0, col: 0 }; 10],
        end: [regex::Pos { line: 0, col: 0 }; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

const fn copy_multimatch(src: &MultiMatch) -> MultiMatch {
    MultiMatch {
        prog: src.prog,
        start: src.start,
        end: src.end,
        col: src.col,
        ic: src.ic,
        maxcol: src.maxcol,
    }
}

const fn empty_search() -> Search {
    Search {
        regexp: empty_multimatch(),
        buffer: ptr::null_mut(),
        line: 0,
        attr: 0,
        current: 0,
        first: 0,
        start: 0,
        end: 0,
        positional: false,
        cursor: false,
        deadline: 0,
    }
}

enum SearchTarget<'a> {
    Global(&'a mut Search),
    Match(&'a mut Item),
}

impl<'a> SearchTarget<'a> {
    fn is_global(&self) -> bool {
        matches!(self, Self::Global(_))
    }

    fn search(&self) -> &Search {
        match self {
            Self::Global(s) => s,
            Self::Match(item) => &item.search,
        }
    }

    fn search_mut(&mut self) -> &mut Search {
        match self {
            Self::Global(s) => s,
            Self::Match(item) => &mut item.search,
        }
    }

    fn item(&self) -> Option<&Item> {
        match self {
            Self::Global(_) => None,
            Self::Match(item) => Some(item),
        }
    }

    fn item_mut(&mut self) -> Option<&mut Item> {
        match self {
            Self::Global(_) => None,
            Self::Match(item) => Some(item),
        }
    }

    fn reborrow(&mut self) -> SearchTarget<'_> {
        match self {
            Self::Global(s) => SearchTarget::Global(s),
            Self::Match(item) => SearchTarget::Match(item),
        }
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

fn cluster_len(bytes: &[u8]) -> i32 {
    crate::grapheme::cluster_len_slice::<false>(
        bytes,
        crate::value::mbyte::arabic_shaping(),
        |c1, c2, state| crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state)),
    ) as i32
}

fn line_tail(line: &[u8], col: i32) -> &[u8] {
    usize::try_from(col)
        .ok()
        .and_then(|i| line.get(i..))
        .unwrap_or(&[])
}

fn advance_empty_match(s: &mut Search, line: &[u8]) {
    if s.start == s.end {
        let tail = line_tail(line, s.end);
        let step = if tail.is_empty() {
            1
        } else {
            cluster_len(tail)
        };
        s.end = s.end.wrapping_add(step);
    }
}

fn window_attr(win: LiveWindow<'_>, n: i32) -> i32 {
    let local = win.read(win::NS_HL_ATTR);
    // SAFETY: `win` is live and the selected attribute table has at least `HLF_LC + 1` entries.
    let table = unsafe {
        let ptr = if !local.is_null() && *crate::highlight::core::ns_fast() < 0 {
            local
        } else {
            *crate::highlight::core::active_attributes()
        };
        core::slice::from_raw_parts(ptr, (HLF_LC + 1) as usize)
    };
    table.get(n as usize).copied().unwrap_or(0)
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
        let mut redraw = UPD_SOME_VALID;
        if (*item).top != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(
                w.as_ptr(),
                (*item).top,
                (*item).bottom,
            );
            redraw = UPD_VALID
        }
        free_program((*item).regexp.prog);
        if !(*item).pattern.is_null() {
            drop(CString::from_raw((*item).pattern.cast()));
        }
        if !(*item).positions.is_null() {
            drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                (*item).positions,
                (*item).count.max(0) as usize,
            )));
        }
        drop(Box::from_raw(item));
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
            if !(*item).pattern.is_null() {
                drop(CString::from_raw((*item).pattern.cast()));
            }
            if !(*item).positions.is_null() {
                drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                    (*item).positions,
                    (*item).count.max(0) as usize,
                )));
            }
            drop(Box::from_raw(item));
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
        let mut cur = head_live(win);
        while let Some(item) = cur.as_mut() {
            item.search.regexp = copy_multimatch(&item.regexp);
            item.search.attr = if item.group == 0 {
                0
            } else {
                boundary::reovim_group_syn_id2attr(item.group)
            };
            item.search.buffer = buffer;
            item.search.line = 0;
            item.search.first = 0;
            item.search.deadline =
                crate::upcalls_l4_eval::reovim_upcall_l4e_profile_setlimit(*redraw_time(), clock());
            cur = item.next;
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

fn active_match_covers(s: &mut Search, n: i32, min: i32) -> bool {
    if s.line == 0 {
        return false;
    }
    let last = s
        .line
        .wrapping_add(s.regexp.end[0].line)
        .wrapping_sub(s.regexp.start[0].line);
    if n > last {
        s.line = 0;
        false
    } else {
        n < last || s.regexp.end[0].col > min
    }
}

fn match_reaches_min(s: &mut Search, min: i32, matched: i32) -> bool {
    if s.regexp.start[0].line > 0
        || s.regexp.start[0].col >= min
        || matched > 1
        || s.regexp.end[0].col > min
    {
        s.line = s.line.wrapping_add(s.regexp.start[0].line);
        true
    } else {
        false
    }
}

fn next_search_hl(win: LiveWindow<'_>, mut target: SearchTarget<'_>, n: i32, min: i32) {
    let before = reovim_base::editor_globals::called_emsg();
    let is_global = target.is_global();
    {
        let s = target.search_mut();
        if (n < reovim_base::editor_globals::search_first_line()
            || n > reovim_base::editor_globals::search_last_line())
            && is_global
        {
            s.line = 0;
            return;
        }
        if active_match_covers(s, n, min) {
            return;
        }
        // No program and no position list ('hlsearch' with an empty pattern) never
        // matches: skip the per-row deadline clock read that starts the loop.
        if s.regexp.prog.is_null() && is_global {
            s.line = 0;
            return;
        }
    }
    // SAFETY: `win` is live, `target` holds valid `Search`/`Item` references on the main thread,
    // and memline/regex/compatibility FFI calls receive valid live pointers.
    unsafe {
        let mut matched = 0;
        loop {
            let s = target.search_mut();
            if reovim_features::profile::reovim_profile_passed_limit(s.deadline, clock()) {
                s.line = 0;
                break;
            }
            let col = if s.line == 0 {
                0
            } else if !CStr::from_ptr((*compatibility()).cast())
                .to_bytes()
                .contains(&b'c')
                || (s.regexp.end[0].line == 0 && s.regexp.end[0].col <= s.regexp.start[0].col)
            {
                let start = s.regexp.start[0].col;
                let line_bytes =
                    CStr::from_ptr(memline::reovim_ml_get_buf(s.buffer, n).cast()).to_bytes();
                let tail = line_tail(line_bytes, start);
                if tail.is_empty() {
                    s.line = 0;
                    break;
                }
                start.wrapping_add(cluster_len(tail))
            } else {
                s.regexp.end[0].col
            };
            s.line = n;
            if is_global
                && !s.regexp.prog.is_null()
                && let Some(hit) =
                    crate::search::patterns::lookup_hl_match(s.buffer, n, col, s.regexp.ic)
            {
                match hit {
                    Some((sc, ec)) => {
                        s.regexp.start[0] = regex::Pos { line: 0, col: sc };
                        s.regexp.end[0] = regex::Pos { line: 0, col: ec };
                        matched = 1;
                    }
                    None => {
                        s.line = 0;
                        break;
                    }
                }
            } else if !s.regexp.prog.is_null() {
                let copy = matches!(
                    &target,
                    SearchTarget::Match(item) if item.regexp.prog == item.search.regexp.prog
                );
                let s = target.search_mut();
                let mut timeout = 0;
                matched = regex::reovim_vim_regexec_multi(
                    ptr::addr_of_mut!(s.regexp),
                    win.as_ptr(),
                    s.buffer,
                    n,
                    col,
                    ptr::addr_of_mut!(s.deadline),
                    &mut timeout,
                );
                if copy && let SearchTarget::Match(item) = &mut target {
                    item.regexp.prog = item.search.regexp.prog;
                }
                let s = target.search_mut();
                if reovim_base::editor_globals::called_emsg() > before
                    || *interrupted()
                    || timeout != 0
                {
                    if is_global {
                        free_program(s.regexp.prog);
                        crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(true);
                    }
                    s.regexp.prog = ptr::null_mut();
                    s.line = 0;
                    *interrupted() = false;
                    break;
                }
            } else if let SearchTarget::Match(item) = &mut target {
                let count = item.count.max(0) as usize;
                let positions = if item.positions.is_null() || count == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(item.positions, count)
                };
                matched =
                    next_search_hl_pos(&mut item.search, n, positions, &mut item.position, col);
            }
            let s = target.search_mut();
            if matched == 0 {
                s.line = 0;
                break;
            }
            if match_reaches_min(s, min, matched) {
                break;
            }
        }
    }
}

pub(crate) fn prepare_search_hl(w: WindowRef, global: &mut Search, n: i32) {
    // SAFETY: `w` is a live `WindowRef` and `global` is a valid `Search` on the main thread.
    unsafe {
        let win = w.as_live();
        let topline = win.topline();
        let prepare_target = |mut target: SearchTarget<'_>| {
            let is_global = target.is_global();
            let s = target.search_mut();
            if !s.regexp.prog.is_null() && s.line == 0 && (*s.regexp.prog).flags & 4 != 0 {
                if s.first == 0 {
                    s.first = n;
                    while s.first > topline {
                        if (folding())(w.as_ptr(), s.first - 1) {
                            break;
                        }
                        s.first -= 1;
                    }
                }
                if let Some(item_ref) = target.item_mut() {
                    item_ref.position = 0;
                }
                let mut progressing = true;
                let mut col = 0;
                while target.search().first < n
                    && (!target.search().regexp.prog.is_null() || (!is_global && progressing))
                {
                    let first = target.search().first;
                    next_search_hl(win, target.reborrow(), first, col);
                    progressing = target.item().is_some_and(|item_ref| item_ref.position != 0);
                    let s = target.search_mut();
                    if s.line != 0 {
                        s.first = s
                            .line
                            .wrapping_add(s.regexp.end[0].line)
                            .wrapping_sub(s.regexp.start[0].line);
                        col = s.regexp.end[0].col;
                    } else {
                        s.first += 1;
                        col = 0;
                    }
                }
            }
        };

        prepare_target(SearchTarget::Global(global));
        let mut cur = head_live(win);
        while let Some(item_ref) = cur.as_mut() {
            let next = item_ref.next;
            prepare_target(SearchTarget::Match(item_ref));
            cur = next;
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

fn reset_search_for_line(s: &mut Search) {
    s.start = MAXCOL;
    s.end = MAXCOL;
    s.current = 0;
    s.positional = false;
    s.cursor = false;
}

fn apply_prepared_line_bounds(win: LiveWindow<'_>, s: &mut Search, n: i32, is_global: bool) {
    s.start = if s.line == n {
        s.regexp.start[0].col
    } else {
        0
    };
    let end_line = s
        .line
        .wrapping_add(s.regexp.end[0].line)
        .wrapping_sub(s.regexp.start[0].line);
    s.end = if n == end_line {
        s.regexp.end[0].col
    } else {
        MAXCOL
    };
    if is_global {
        check_cur_search_hl(win, s);
    }
}

pub(crate) fn prepare_search_hl_line(
    w: WindowRef,
    n: i32,
    min: i32,
    text: &mut *mut u8,
    global: &mut Search,
    attr: &mut i32,
    from_match: &mut bool,
) -> bool {
    // SAFETY: `w` is a live `WindowRef` and `global` is a valid `Search` on the main thread.
    unsafe {
        let win = w.as_live();
        let mut area = false;
        let mut prepare_line_target = |mut target: SearchTarget<'_>| {
            let is_global = target.is_global();
            reset_search_for_line(target.search_mut());
            if let Some(item_ref) = target.item_mut() {
                item_ref.position = 0;
            }
            next_search_hl(win, target.reborrow(), n, min);
            *text = line(win, n);
            let s = target.search_mut();
            if s.line != 0 && s.line <= n {
                apply_prepared_line_bounds(win, s, n, is_global);
                if s.start == s.end {
                    let line_bytes = CStr::from_ptr((*text).cast()).to_bytes();
                    advance_empty_match(s, line_bytes);
                }
                if s.start < min {
                    s.current = s.attr;
                    *attr = s.attr;
                    *from_match = !is_global;
                }
                area = true;
            }
        };

        prepare_line_target(SearchTarget::Global(global));
        let mut cur = head_live(win);
        while let Some(item_ref) = cur.as_mut() {
            let next = item_ref.next;
            prepare_line_target(SearchTarget::Match(item_ref));
            cur = next;
        }
        area
    }
}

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
    // SAFETY: `w` is a live `WindowRef`, `global` is a valid `Search`, and `*text` is a
    // NUL-terminated buffer line on the main editor thread.
    unsafe {
        let win = w.as_live();
        // These calculations are pure until a search step may run external services.
        // Invalidate both caches at that boundary, even for a positional search.
        let mut char_length = None;
        let mut conceal_group = None;
        let mut line_bytes = CStr::from_ptr((*text).cast()).to_bytes();

        {
            let mut update_target = |mut target: SearchTarget<'_>| {
                if let Some(item_ref) = target.item_mut() {
                    item_ref.position = 0;
                }
                let mut progressing = true;
                while !target.search().regexp.prog.is_null() || (!target.is_global() && progressing)
                {
                    let (start, end) = {
                        let s = target.search();
                        (s.start, s.end)
                    };
                    if start != MAXCOL && col >= start && col < end {
                        let next = col.wrapping_add(
                            *char_length
                                .get_or_insert_with(|| cluster_len(line_tail(line_bytes, col))),
                        );
                        let is_global = target.is_global();
                        {
                            let s = target.search_mut();
                            if s.end < next {
                                s.end = next;
                            }
                            if is_global && s.cursor {
                                s.current = window_attr(win, HLF_LC);
                                if s.current != s.attr {
                                    reovim_base::editor_globals::set_search_hl_has_cursor_lnum(n);
                                }
                            } else {
                                s.current = s.attr;
                            }
                        }
                        if let Some(item_ref) = target.item()
                            && *conceal_group.get_or_insert_with(|| {
                                boundary::reovim_group_syn_name2id(c"Conceal".as_ptr().cast())
                            }) == item_ref.group
                        {
                            *concealed = if col == start { 2 } else { 1 };
                            *conceal = item_ref.conceal;
                        } else {
                            *concealed = 0;
                        }
                    } else if col == end {
                        target.search_mut().current = 0;
                        next_search_hl(win, target.reborrow(), n, col);
                        progressing = target.item().is_some_and(|item_ref| item_ref.position != 0);
                        *text = line(win, n);
                        line_bytes = CStr::from_ptr((*text).cast()).to_bytes();
                        char_length = None;
                        conceal_group = None;
                        let is_global = target.is_global();
                        let s = target.search_mut();
                        if s.line == n {
                            s.start = s.regexp.start[0].col;
                            s.end = if s.regexp.end[0].line == 0 {
                                s.regexp.end[0].col
                            } else {
                                MAXCOL
                            };
                            if is_global {
                                check_cur_search_hl(win, s);
                            }
                            advance_empty_match(s, line_bytes);
                            continue;
                        }
                    }
                    break;
                }
            };

            let mut cur = head_live(win);
            while let Some(item_ref) = cur.as_mut() {
                if item_ref.priority > 0 {
                    break;
                }
                let next = item_ref.next;
                update_target(SearchTarget::Match(item_ref));
                cur = next;
            }
            update_target(SearchTarget::Global(global));
            while let Some(item_ref) = cur.as_mut() {
                let next = item_ref.next;
                update_target(SearchTarget::Match(item_ref));
                cur = next;
            }
        }

        *from_match = false;
        let mut attr = global.current;
        {
            let mut collect_attr = |s: &Search, is_global: bool| {
                if s.current != 0 {
                    attr = s.current;
                    *last = col.wrapping_add(1) >= s.end;
                    *from_match = !is_global;
                }
            };

            let mut cur = head_live(win);
            while let Some(item_ref) = cur.as_ref() {
                if item_ref.priority > 0 {
                    break;
                }
                collect_attr(&item_ref.search, false);
                cur = item_ref.next;
            }
            collect_attr(global, true);
            while let Some(item_ref) = cur.as_ref() {
                collect_attr(&item_ref.search, false);
                cur = item_ref.next;
            }
        }

        if line_tail(line_bytes, col).is_empty() && win.read(win::LIST) != 0 && !eol {
            attr = 0;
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
        let mut cur = head_live(win);
        while let Some(item) = cur.as_ref() {
            if search_has_prevcol_hl(&item.search, previous) {
                return true;
            }
            cur = item.next;
        }
        false
    }
}

pub(crate) fn get_search_match_hl(w: WindowRef, global: &Search, col: i32, attr: &mut i32) {
    // SAFETY: `w` is a live `WindowRef` with a valid match list on the main thread.
    unsafe {
        let mut apply_hl = |s: &Search, is_global: bool| {
            if col.wrapping_sub(1) == s.start && (is_global || !s.positional) {
                *attr = s.attr;
            }
        };
        let mut cur = head_live(w.as_live());
        while let Some(item) = cur.as_ref() {
            if item.priority > 0 {
                break;
            }
            apply_hl(&item.search, false);
            cur = item.next;
        }
        apply_hl(global, true);
        while let Some(item) = cur.as_ref() {
            apply_hl(&item.search, false);
            cur = item.next;
        }
    }
}

fn update_redraw_range(top: &mut i32, bottom: &mut i32, line: i32) {
    if *top == 0 || line < *top {
        *top = line;
    }
    if *bottom == 0 || line >= *bottom {
        *bottom = line.wrapping_add(1);
    }
}

fn conceal_char(conceal: Option<&CStr>) -> i32 {
    conceal.map_or(0, |c| crate::utf8::decode_with_length_slice(c.to_bytes()).1)
}

fn positions_to_raw(positions: Vec<Position>) -> (*mut Position, i32) {
    if positions.is_empty() {
        return (ptr::null_mut(), 0);
    }
    let boxed = positions.into_boxed_slice();
    let count = boxed.len() as i32;
    (Box::into_raw(boxed) as *mut Position, count)
}

pub(crate) fn match_add(
    w: WindowRef,
    name: &CStr,
    pattern: Option<&CStr>,
    priority: i32,
    mut id: i32,
    positions: Option<&mut List>,
    conceal: Option<&CStr>,
) -> i32 {
    if name.to_bytes().is_empty() || pattern.is_some_and(|p| p.to_bytes().is_empty()) {
        return -1;
    }
    if id < -1 || id == 0 {
        report_match_error(MatchError::InvalidIdAdd, MatchErrorArg::Number(id as i64));
        return -1;
    }
    let conceal_code = conceal_char(conceal);
    // SAFETY: `w` is a live `WindowRef` and `positions` (if `Some`) is a valid Vimscript `List`.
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
        let mut parsed_positions = Vec::new();
        let (mut top, mut bottom) = (0, 0);
        if let Some(list) = positions {
            parsed_positions.reserve(list.len.max(0) as usize);
            let mut li = list.first;
            let mut index = 0i64;
            while !li.is_null() {
                let next = (*li).next;
                let tv = &(*li).value;
                let mut n = 0;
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
                        free_program(program);
                        return -1;
                    }
                    let mut error = false;
                    n = value::reovim_tv_get_number_chk(ptr::addr_of!((*entry).value), &mut error)
                        as i32;
                    if error {
                        free_program(program);
                        return -1;
                    }
                    if n <= 0 {
                        li = next;
                        index += 1;
                        continue;
                    }
                    let mut col = 0;
                    let mut len = 1;
                    entry = (*entry).next;
                    if !entry.is_null() {
                        col = value::reovim_tv_get_number_chk(
                            ptr::addr_of!((*entry).value),
                            &mut error,
                        ) as i32;
                        if error {
                            free_program(program);
                            return -1;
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
                                free_program(program);
                                return -1;
                            }
                        }
                    }
                    parsed_positions.push(Position { line: n, col, len });
                } else if tv.kind == 1 {
                    if tv.data.number <= 0 {
                        li = next;
                        index += 1;
                        continue;
                    }
                    parsed_positions.push(Position {
                        line: tv.data.number as i32,
                        col: 0,
                        len: 0,
                    });
                } else {
                    report_match_error(MatchError::ListOrNumAtPos, MatchErrorArg::Number(index));
                    free_program(program);
                    return -1;
                }
                // Native whole-line number entries deliberately leave local n zero.
                update_redraw_range(&mut top, &mut bottom, n);
                index += 1;
                li = next;
            }
        }
        let (positions_ptr, count) = positions_to_raw(parsed_positions);
        let pattern_ptr =
            pattern.map_or(ptr::null_mut(), |pat| CString::from(pat).into_raw().cast());
        let mut regexp = empty_multimatch();
        regexp.prog = program;
        let item = Box::into_raw(Box::new(Item {
            next: ptr::null_mut(),
            id,
            priority,
            pattern: pattern_ptr,
            regexp,
            positions: positions_ptr,
            count,
            position: 0,
            top,
            bottom,
            search: empty_search(),
            group,
            conceal: conceal_code,
        }));
        let redraw = if top != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later(
                w.as_ptr(),
                top,
                bottom,
            );
            UPD_VALID
        } else {
            UPD_SOME_VALID
        };
        let mut current = head_live(win.as_ref());
        let mut previous = current;
        while !current.is_null() && priority >= (*current).priority {
            previous = current;
            current = (*current).next;
        }
        if current == previous {
            win.write(win::MATCH_HEAD, item.cast());
        } else {
            (*previous).next = item;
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
        let format = core::slice::from_raw_parts(error_texts(), 16)[err.index()];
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
    use super::{
        MAXCOL, MatchError, Position, Search, active_match_covers, advance_empty_match,
        cluster_len, conceal_char, copy_multimatch, empty_search, is_cursor_in_match, line_tail,
        match_reaches_min, positions_to_raw, search_has_prevcol_hl, update_redraw_range,
    };
    use crate::regex::Pos;

    fn dummy_search(start: i32, end: i32, positional: bool) -> Search {
        let mut s = empty_search();
        s.regexp.start = [Pos {
            line: 0,
            col: start,
        }; 10];
        s.regexp.end = [Pos { line: 0, col: end }; 10];
        s.line = 1;
        s.start = start;
        s.end = end;
        s.positional = positional;
        s
    }

    #[test]
    fn line_tail_and_cluster_len_are_bounds_safe() {
        assert_eq!(line_tail(b"hello", 2), b"llo");
        assert_eq!(line_tail(b"hello", 5), b"");
        assert_eq!(line_tail(b"hello", 99), b"");
        assert_eq!(line_tail(b"hello", -1), b"");

        assert_eq!(cluster_len(b""), 0);
        assert_eq!(cluster_len(b"abc"), 1);
        assert_eq!(cluster_len("─x".as_bytes()), 3);
        assert_eq!(cluster_len("e\u{0301}x".as_bytes()), 3);
    }

    #[test]
    fn advance_empty_match_advances_zero_width_span() {
        let mut s = dummy_search(0, 0, false);
        s.start = 1;
        s.end = 1;
        advance_empty_match(&mut s, "a─b".as_bytes());
        assert_eq!(s.end, 4);

        // At end of line, empty match advances by 1.
        s.start = 5;
        s.end = 5;
        advance_empty_match(&mut s, "a─b".as_bytes());
        assert_eq!(s.end, 6);

        // Non-empty match is untouched.
        s.start = 1;
        s.end = 3;
        advance_empty_match(&mut s, "a─b".as_bytes());
        assert_eq!(s.end, 3);
    }

    #[test]
    fn active_match_covers_and_match_reaches_min_track_boundaries() {
        let mut s = dummy_search(2, 5, false);
        s.line = 10;
        assert!(active_match_covers(&mut s, 10, 4));
        assert!(!active_match_covers(&mut s, 10, 5));
        assert!(!active_match_covers(&mut s, 11, 0));
        assert_eq!(s.line, 0);

        s.line = 10;
        s.regexp.start[0] = Pos { line: 1, col: 2 };
        assert!(match_reaches_min(&mut s, 2, 1));
        assert_eq!(s.line, 11);

        s.line = 10;
        s.regexp.start[0] = Pos { line: 0, col: 2 };
        s.regexp.end[0] = Pos { line: 0, col: 4 };
        assert!(!match_reaches_min(&mut s, 4, 1));
        assert!(match_reaches_min(&mut s, 3, 1));
    }

    #[test]
    fn update_redraw_range_conceal_char_and_helpers() {
        let (mut top, mut bottom) = (0, 0);
        update_redraw_range(&mut top, &mut bottom, 5);
        assert_eq!((top, bottom), (5, 6));
        update_redraw_range(&mut top, &mut bottom, 3);
        assert_eq!((top, bottom), (3, 6));
        update_redraw_range(&mut top, &mut bottom, 8);
        assert_eq!((top, bottom), (3, 9));

        assert_eq!(conceal_char(None), 0);
        assert_eq!(conceal_char(Some(c"")), 0);
        assert_eq!(conceal_char(Some(c"*")), b'*' as i32);
        assert_eq!(conceal_char(Some(c"»")), '»' as i32);

        let (ptr, count) = positions_to_raw(Vec::<Position>::new());
        assert!(ptr.is_null());
        assert_eq!(count, 0);

        let mut src = dummy_search(3, 7, false).regexp;
        src.ic = 1;
        src.col = 4;
        src.maxcol = 80;
        let dst = copy_multimatch(&src);
        assert_eq!(dst.start[0].col, 3);
        assert_eq!(dst.end[0].col, 7);
        assert_eq!((dst.ic, dst.col, dst.maxcol), (1, 4, 80));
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
