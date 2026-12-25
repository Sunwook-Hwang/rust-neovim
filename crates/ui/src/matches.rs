//! The matches of each window (`matchadd()`, `matchaddpos()`, `:match`) and the search highlight
//! while a window is drawn.
#![allow(clippy::too_many_arguments)]
use crate::{
    highlight_group::{self, boundary},
    regex::{self, MultiMatch},
    storage::memline,
    value,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::WindowId;
use reovim_features::safe_facade::{ListRef, TypvalKind, TypvalRef};
use reovim_state::typed_refs::{LiveWindow, LiveWindowMut, WindowRef, win};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::CString,
    rc::Rc,
};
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
/// `RF_HASNL` (regexp_defs.h): the pattern can match a line break.
const RF_HASNL: u32 = 4;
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

/// A compiled pattern. It is empty while a search runs with it: the search may give back another
/// program (the engine can change), and a search started from inside finds nothing to match with.
struct Program(Cell<*mut regex::Prog>);

impl Program {
    fn compile(pattern: &CStr) -> Option<Self> {
        // SAFETY: `pattern` is NUL-terminated; the program returned has no other owner.
        let program = unsafe { regex::reovim_vim_regcomp(pattern.as_ptr().cast(), 1) };
        (!program.is_null()).then(|| Self(Cell::new(program)))
    }

    fn is_ready(&self) -> bool {
        !self.0.get().is_null()
    }

    /// Whether the pattern can match across lines.
    fn is_multiline(&self) -> bool {
        // SAFETY: a program that is not null is live until `self` is dropped.
        unsafe { self.0.get().as_ref() }.is_some_and(|program| program.flags & RF_HASNL != 0)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if self.is_ready() {
            // SAFETY: the program was made by `vim_regcomp` and `self` is its only owner.
            unsafe { crate::regex::entry_vim_regfree(self.0.get()) }
        }
    }
}

/// What a match highlights.
enum Matched {
    Pattern {
        text: CString,
        program: Program,
    },
    /// Drawing a line moves its positions into column order, which `getmatches()` shows.
    Positions {
        list: Vec<Cell<Position>>,
        top: i32,
        bottom: i32,
    },
}

/// One match of a window, as it was defined.
pub(crate) struct Match {
    id: i32,
    priority: i32,
    group: i32,
    conceal: i32,
    matched: Matched,
    /// Where it was highlighted in the line drawn last. The next redraw starts from it: the text
    /// of a closed fold is not searched, but the end of its line asks for these columns.
    last: Cell<Highlighted>,
}

/// The columns of a line that a match highlights.
#[derive(Clone, Copy, Default)]
struct Highlighted {
    start: i32,
    end: i32,
    positional: bool,
}

/// The matches of a window by rising priority, equal priorities in the order they were added.
type MatchList = Vec<Rc<Match>>;

thread_local! {
    /// Only windows that have a match. `win_free` takes its window out (`clear_matches`), and the
    /// ID of a window is never used again.
    static MATCHES: RefCell<BTreeMap<WindowId, MatchList>> = const { RefCell::new(BTreeMap::new()) };
}

/// The matches of `win`, `None` when it has none. A copy, so that nothing is borrowed while the caller
/// uses them. Every redraw of a window asks, so the window is looked up only when there are matches.
fn matches_of(win: LiveWindow<'_>) -> Option<MatchList> {
    MATCHES.with_borrow(|lists| {
        if lists.is_empty() {
            return None;
        }
        lists.get(&WindowId::from_ptr(win.as_ptr())?).cloned()
    })
}

/// A match while its window is drawn.
struct DrawnMatch {
    of: Rc<Match>,
    search: Search,
    /// How many of the positions the search is past.
    position: usize,
    /// The pattern gave an error or took too long: it is not used again for this redraw.
    stopped: bool,
}

impl DrawnMatch {
    fn has_program(&self) -> bool {
        !self.stopped
            && matches!(&self.of.matched, Matched::Pattern { program, .. } if program.is_ready())
    }

    fn is_multiline(&self) -> bool {
        !self.stopped
            && matches!(&self.of.matched, Matched::Pattern { program, .. } if program.is_multiline())
    }
}

impl Drop for DrawnMatch {
    fn drop(&mut self) {
        self.of.last.set(Highlighted {
            start: self.search.start,
            end: self.search.end,
            positional: self.search.positional,
        });
    }
}

/// The matches of the window that is drawn, as they were when its redraw started: a 'foldexpr' that
/// adds or deletes one changes the list of the window, not this one.
#[derive(Default)]
pub(crate) struct DrawnMatches {
    list: Vec<DrawnMatch>,
    /// How many of them the search highlight covers (priority 0 and below).
    below: usize,
}

impl DrawnMatches {
    /// Whether any of the patterns can match across lines.
    pub(crate) fn any_multiline(&self) -> bool {
        self.list.iter().any(DrawnMatch::is_multiline)
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The matches below the search highlight, and those above it.
    fn split(&self) -> (&[DrawnMatch], &[DrawnMatch]) {
        self.list.split_at(self.below)
    }
}

/// Copy of the name of highlight group `id` (empty for an unknown id).
fn group_name(id: i32) -> Vec<u8> {
    // SAFETY: the group table is live on the main thread and its names are NUL-terminated;
    // the name is copied before anything can change the table.
    unsafe { CStr::from_ptr(boundary::reovim_group_syn_id2name(id).cast()) }
        .to_bytes()
        .to_vec()
}

fn redraw_later(win: LiveWindow<'_>, kind: i32) {
    // SAFETY: `win` is a live window on the main editor thread.
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win.as_ptr(), kind) }
}

fn redraw_range_later(win: LiveWindow<'_>, top: i32, bottom: i32) {
    crate::screen::reovim_redraw_win_range_later(win.raw(), top, bottom);
}
#[inline(always)]
pub(crate) fn current_window() -> *mut *mut c_void {
    retired::curwin.get().cast()
}
#[inline(always)]
pub(crate) fn clock() -> extern "C" fn() -> u64 {
    crate::os_time::reovim_os_hrtime
}
#[inline(always)]
pub(crate) fn folding() -> unsafe extern "C" fn(*mut c_void, i32) -> bool {
    retired::reovim_match_folding
}
#[inline(always)]
pub(crate) fn trailing_error() -> *const u8 {
    reovim_base::errors::E_TRAILING_ARG.as_ptr().cast()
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
    Match(&'a mut DrawnMatch),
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

    fn item(&self) -> Option<&DrawnMatch> {
        match self {
            Self::Global(_) => None,
            Self::Match(item) => Some(item),
        }
    }

    fn item_mut(&mut self) -> Option<&mut DrawnMatch> {
        match self {
            Self::Global(_) => None,
            Self::Match(item) => Some(item),
        }
    }

    /// Whether there is a pattern to search with.
    fn has_program(&self) -> bool {
        match self {
            Self::Global(s) => !s.regexp.prog.is_null(),
            Self::Match(item) => item.has_program(),
        }
    }

    fn reborrow(&mut self) -> SearchTarget<'_> {
        match self {
            Self::Global(s) => SearchTarget::Global(s),
            Self::Match(item) => SearchTarget::Match(item),
        }
    }
}

/// Line `n` of the buffer of `win`. Its length is known, so a call for each column of a row costs
/// the same in a line of any length.
unsafe fn line<'a>(win: LiveWindow<'_>, n: i32) -> &'a [u8] {
    // SAFETY: `win` has a valid `w_buffer`, `n` is a valid line number, and the line has `len` bytes.
    unsafe {
        let (text, len) = memline::ml_get_with_length(win.read(win::BUFFER), n);
        core::slice::from_raw_parts(text, len.max(0) as usize)
    }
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
        let ptr = if !local.is_null() && reovim_base::editor_globals::ns_hl_fast() < 0 {
            local
        } else {
            *crate::highlight::core::active_attributes()
        };
        core::slice::from_raw_parts(ptr, (HLF_LC + 1) as usize)
    };
    table.get(n as usize).copied().unwrap_or(0)
}

pub(crate) fn get_match(win: LiveWindow<'_>, id: i32) -> Option<Rc<Match>> {
    let find = |lists: &BTreeMap<_, MatchList>| {
        let list = lists.get(&WindowId::from_ptr(win.as_ptr())?)?;
        list.iter().find(|item| item.id == id).cloned()
    };
    MATCHES.with_borrow(find)
}

/// Takes match `id` out of the list of `win`.
fn take_match(win: LiveWindow<'_>, id: i32) -> Option<Rc<Match>> {
    let window = WindowId::from_ptr(win.as_ptr())?;
    MATCHES.with_borrow_mut(|lists| {
        let list = lists.get_mut(&window)?;
        let taken = list.remove(list.iter().position(|item| item.id == id)?);
        if list.is_empty() {
            lists.remove(&window);
        }
        Some(taken)
    })
}

/// Draws the lines of the positions of `item` again. The result is what the window needs for it.
fn redraw_positions(win: LiveWindow<'_>, item: &Match) -> i32 {
    match item.matched {
        Matched::Positions { top, bottom, .. } if top != 0 => {
            redraw_range_later(win, top, bottom);
            UPD_VALID
        }
        _ => UPD_SOME_VALID,
    }
}

pub(crate) fn match_delete(win: &mut LiveWindowMut<'_>, id: i32, report: bool) -> i32 {
    if id < 1 {
        if report {
            report_match_error(
                MatchError::InvalidIdDelete,
                MatchErrorArg::Number(id as i64),
            );
        }
        return -1;
    }
    let Some(item) = take_match(win.as_ref(), id) else {
        if report {
            report_match_error(MatchError::IdNotFound, MatchErrorArg::Number(id as i64));
        }
        return -1;
    };
    let redraw = redraw_positions(win.as_ref(), &item);
    redraw_later(win.as_ref(), redraw);
    0
}

pub(crate) fn clear_matches(win: &mut LiveWindowMut<'_>) {
    if let Some(window) = WindowId::from_ptr(win.as_ptr()) {
        drop(MATCHES.with_borrow_mut(|lists| lists.remove(&window)));
    }
    redraw_later(win.as_ref(), UPD_SOME_VALID)
}

/// Starts the redraw of `win`: the search highlight in `search`, the matches in `matches`, which is
/// empty before and stays so for a window without matches.
pub(crate) fn init_search_hl(win: LiveWindow<'_>, search: &mut Search, matches: &mut DrawnMatches) {
    let buffer = win.read(win::BUFFER);
    search.buffer = buffer;
    search.line = 0;
    search.first = 0;
    search.attr = window_attr(win, HLF_L);
    if let Some(of) = matches_of(win) {
        *matches = DrawnMatches {
            below: of.partition_point(|item| item.priority <= 0),
            list: of.into_iter().map(|of| draw_match(of, buffer)).collect(),
        };
    }
}

fn draw_match(of: Rc<Match>, buffer: *mut c_void) -> DrawnMatch {
    let last = of.last.get();
    let mut search = empty_search();
    search.buffer = buffer;
    search.start = last.start;
    search.end = last.end;
    search.positional = last.positional;
    // SAFETY: the highlight groups are read and the clock is started on the main editor thread.
    unsafe {
        if of.group != 0 {
            search.attr = boundary::reovim_group_syn_id2attr(of.group);
        }
        search.deadline = crate::upcalls_l4_eval::reovim_upcall_l4e_profile_setlimit(
            reovim_base::option_values::REDRAWTIME.get(),
            clock(),
        );
    }
    DrawnMatch {
        of,
        search,
        position: 0,
        stopped: false,
    }
}

pub(crate) fn next_search_hl_pos(
    search: &mut Search,
    n: i32,
    positions: &[Cell<Position>],
    position: &mut usize,
    min: i32,
) -> i32 {
    search.line = 0;
    let mut found: Option<usize> = None;
    for i in *position..positions.len() {
        let p = positions[i].get();
        if p.line == 0 {
            break;
        }
        if p.len == 0 && p.col < min {
            continue;
        }
        if p.line == n {
            if let Some(first) = found {
                if p.col < positions[first].get().col {
                    positions[i].swap(&positions[first]);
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
    let p = positions[found_idx].get();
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
    *position = found_idx + 1;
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

/// Searches line `n` from `col` on with the program in `s`. `None` when it gave an error, was
/// interrupted or took too long.
fn search_line(
    win: LiveWindow<'_>,
    s: &mut Search,
    n: i32,
    col: i32,
    errors_before: i32,
) -> Option<i32> {
    let mut timeout = 0;
    // SAFETY: `win` and the buffer in `s` are live, and `s` holds a program nothing else uses.
    let matched = unsafe {
        regex::reovim_vim_regexec_multi(
            &raw mut s.regexp,
            win.as_ptr(),
            s.buffer,
            n,
            col,
            &raw mut s.deadline,
            &mut timeout,
        )
    };
    if reovim_base::editor_globals::called_emsg() > errors_before
        || reovim_base::editor_globals::got_int()
        || timeout != 0
    {
        reovim_base::editor_globals::set_got_int(false);
        return None;
    }
    Some(matched)
}

impl DrawnMatch {
    /// Finds this match in line `n` from `col` on; 0 when it is not there.
    fn search_line(&mut self, win: LiveWindow<'_>, n: i32, col: i32, errors_before: i32) -> i32 {
        match &self.of.matched {
            Matched::Positions { list, .. } => {
                next_search_hl_pos(&mut self.search, n, list, &mut self.position, col)
            }
            Matched::Pattern { program, .. } if !self.stopped && program.is_ready() => {
                self.search.regexp.prog = program.0.replace(ptr::null_mut());
                let matched = search_line(win, &mut self.search, n, col, errors_before);
                program.0.set(self.search.regexp.prog);
                self.search.regexp.prog = ptr::null_mut();
                self.stopped = matched.is_none();
                matched.unwrap_or(0)
            }
            Matched::Pattern { .. } => 0,
        }
    }
}

fn next_search_hl(win: LiveWindow<'_>, mut target: SearchTarget<'_>, n: i32, min: i32) {
    let is_global = target.is_global();
    // Without 'hlsearch' each line of a redraw comes here with nothing to look for.
    if is_global && target.search().line == 0 && !target.has_program() {
        return;
    }
    let before = reovim_base::editor_globals::called_emsg();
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
        if is_global && s.regexp.prog.is_null() {
            s.line = 0;
            return;
        }
    }
    // SAFETY: `win` is live, `target` holds a `Search` or a drawn match on the main thread,
    // and memline/regex/compatibility FFI calls receive valid live pointers.
    unsafe {
        loop {
            let s = target.search_mut();
            if reovim_features::profile::reovim_profile_passed_limit(s.deadline, clock()) {
                s.line = 0;
                break;
            }
            let col = if s.line == 0 {
                0
            } else if !reovim_base::option_values::CPOPTIONS.has_flag(b'c')
                || (s.regexp.end[0].line == 0 && s.regexp.end[0].col <= s.regexp.start[0].col)
            {
                let start = s.regexp.start[0].col;
                let (line, len) = memline::ml_get_with_length(s.buffer, n);
                let line_bytes = core::slice::from_raw_parts(line, len.max(0) as usize);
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
            let matched = if is_global
                && !s.regexp.prog.is_null()
                && let Some(hit) =
                    crate::search::patterns::lookup_hl_match(s.buffer, n, col, s.regexp.ic)
            {
                match hit {
                    Some((sc, ec)) => {
                        s.regexp.start[0] = regex::Pos { line: 0, col: sc };
                        s.regexp.end[0] = regex::Pos { line: 0, col: ec };
                        1
                    }
                    None => {
                        s.line = 0;
                        break;
                    }
                }
            } else {
                match &mut target {
                    SearchTarget::Global(s) if s.regexp.prog.is_null() => 0,
                    SearchTarget::Global(s) => {
                        let Some(matched) = search_line(win, s, n, col, before) else {
                            // This search owns its program.
                            if !s.regexp.prog.is_null() {
                                crate::regex::entry_vim_regfree(s.regexp.prog);
                                s.regexp.prog = ptr::null_mut();
                            }
                            crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(true);
                            s.line = 0;
                            break;
                        };
                        matched
                    }
                    SearchTarget::Match(item) => item.search_line(win, n, col, before),
                }
            };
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

pub(crate) fn prepare_search_hl(
    win: LiveWindow<'_>,
    global: &mut Search,
    matches: &mut DrawnMatches,
    n: i32,
) {
    if matches.is_empty() && global.regexp.prog.is_null() {
        return;
    }
    // SAFETY: `win` is live, and a non-null program is a
    // live `regprog_T` on the main editor thread.
    unsafe {
        let topline = win.topline();
        let prepare_target = |mut target: SearchTarget<'_>| {
            let is_global = target.is_global();
            let multiline = match &target {
                SearchTarget::Global(s) => s
                    .regexp
                    .prog
                    .as_ref()
                    .is_some_and(|program| program.flags & RF_HASNL != 0),
                SearchTarget::Match(item) => item.is_multiline(),
            };
            let s = target.search_mut();
            if s.line == 0 && multiline {
                if s.first == 0 {
                    s.first = n;
                    while s.first > topline {
                        if (folding())(win.as_ptr(), s.first - 1) {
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
                    && (target.has_program() || (!is_global && progressing))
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
        for item in &mut matches.list {
            prepare_target(SearchTarget::Match(item));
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
    win: LiveWindow<'_>,
    n: i32,
    min: i32,
    text: &mut *mut u8,
    global: &mut Search,
    matches: &mut DrawnMatches,
    attr: &mut i32,
    from_match: &mut bool,
) -> bool {
    // SAFETY: `win` is live, and buffer lines are
    // NUL-terminated on the main editor thread.
    unsafe {
        let mut area = false;
        let mut prepare_line_target = |mut target: SearchTarget<'_>| {
            let is_global = target.is_global();
            reset_search_for_line(target.search_mut());
            if let Some(item_ref) = target.item_mut() {
                item_ref.position = 0;
            }
            next_search_hl(win, target.reborrow(), n, min);
            let line_bytes = line(win, n);
            *text = line_bytes.as_ptr().cast_mut();
            let s = target.search_mut();
            if s.line != 0 && s.line <= n {
                apply_prepared_line_bounds(win, s, n, is_global);
                advance_empty_match(s, line_bytes);
                if s.start < min {
                    s.current = s.attr;
                    *attr = s.attr;
                    *from_match = !is_global;
                }
                area = true;
            }
        };

        prepare_line_target(SearchTarget::Global(global));
        for item in &mut matches.list {
            prepare_line_target(SearchTarget::Match(item));
        }
        area
    }
}

pub(crate) fn update_search_hl(
    win: LiveWindow<'_>,
    n: i32,
    col: i32,
    text: &mut *mut u8,
    global: &mut Search,
    matches: &mut DrawnMatches,
    concealed: &mut i32,
    conceal: &mut i32,
    eol: bool,
    last: &mut bool,
    from_match: &mut bool,
) -> i32 {
    // SAFETY: `win` is live, and `*text` is a
    // NUL-terminated buffer line on the main editor thread.
    unsafe {
        // These calculations are pure until a search step may run external services.
        // Invalidate both caches at that boundary, even for a positional search.
        let mut char_length = None;
        let mut conceal_group = None;

        {
            let mut update_target = |mut target: SearchTarget<'_>| {
                if let Some(item_ref) = target.item_mut() {
                    item_ref.position = 0;
                }
                let mut progressing = true;
                while (!target.is_global() && progressing) || target.has_program() {
                    let (start, end) = {
                        let s = target.search();
                        (s.start, s.end)
                    };
                    if start != MAXCOL && col >= start && col < end {
                        let next = col.wrapping_add(
                            *char_length
                                .get_or_insert_with(|| cluster_len(line_tail(line(win, n), col))),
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
                            }) == item_ref.of.group
                        {
                            *concealed = if col == start { 2 } else { 1 };
                            *conceal = item_ref.of.conceal;
                        } else {
                            *concealed = 0;
                        }
                    } else if col == end {
                        target.search_mut().current = 0;
                        next_search_hl(win, target.reborrow(), n, col);
                        progressing = target.item().is_some_and(|item_ref| item_ref.position != 0);
                        let line_bytes = line(win, n);
                        *text = line_bytes.as_ptr().cast_mut();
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

            let (below, above) = matches.list.split_at_mut(matches.below);
            for item in below {
                update_target(SearchTarget::Match(item));
            }
            if !global.regexp.prog.is_null() {
                update_target(SearchTarget::Global(global));
            }
            for item in above {
                update_target(SearchTarget::Match(item));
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

            let (below, above) = matches.split();
            for item in below {
                collect_attr(&item.search, false);
            }
            collect_attr(global, true);
            for item in above {
                collect_attr(&item.search, false);
            }
        }

        if win.read(win::LIST) != 0 && !eol && line_tail(line(win, n), col).is_empty() {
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

pub(crate) fn get_prevcol_hl_flag(
    win: LiveWindow<'_>,
    global: &Search,
    matches: &DrawnMatches,
    col: i32,
) -> bool {
    let previous = prevcol_adjusted(win, col);
    search_has_prevcol_hl(global, previous)
        || matches
            .list
            .iter()
            .any(|item| search_has_prevcol_hl(&item.search, previous))
}

pub(crate) fn get_search_match_hl(
    global: &Search,
    matches: &DrawnMatches,
    col: i32,
    attr: &mut i32,
) {
    let mut apply_hl = |s: &Search, is_global: bool| {
        if col.wrapping_sub(1) == s.start && (is_global || !s.positional) {
            *attr = s.attr;
        }
    };
    let (below, above) = matches.split();
    for item in below {
        apply_hl(&item.search, false);
    }
    apply_hl(global, true);
    for item in above {
        apply_hl(&item.search, false);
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

fn conceal_char(conceal: &[u8]) -> i32 {
    crate::utf8::decode_with_length_slice(conceal).1
}

/// NUL-terminated copy of a slice of NUL-free argument text.
fn owned_text(bytes: &[u8]) -> CString {
    CString::new(bytes).expect("argument text has no interior NUL")
}

/// What a new match selects.
pub(crate) enum MatchTarget<'a> {
    Pattern(&'a [u8]),
    Positions(Vec<TypvalRef<'a>>),
}

/// What one list entry of `matchaddpos()` names.
enum PositionEntry {
    /// The line is not positive.
    Skipped,
    /// The line is good, but the column or the length is negative.
    LineOnly(i32),
    Full(Position),
}

/// Reads the list entry number `index`; `Err` after an error was reported.
fn parse_position(entry: TypvalRef<'_>, index: i64) -> Result<PositionEntry, ()> {
    let mut parts = entry
        .as_raw()
        .as_list()
        .into_iter()
        .flat_map(|list| ListRef::from_ref(list).iter());
    let Some(first) = parts.next() else {
        report_match_error(MatchError::EmptyListAtPos, MatchErrorArg::Number(index));
        return Err(());
    };
    let number = |part: TypvalRef<'_>| part.get_number_checked().map(|n| n as i32).ok_or(());
    let line = number(first)?;
    if line <= 0 {
        return Ok(PositionEntry::Skipped);
    }
    let col = parts.next().map_or(Ok(0), number)?;
    if col < 0 {
        return Ok(PositionEntry::LineOnly(line));
    }
    let len = parts.next().map_or(Ok(1), number)?;
    Ok(if len < 0 {
        PositionEntry::LineOnly(line)
    } else {
        PositionEntry::Full(Position { line, col, len })
    })
}

/// `matchaddpos()` positions with the redraw range `(top, bottom)` they cover; `None`
/// after an error was reported.
fn parse_positions(entries: &[TypvalRef<'_>]) -> Option<(Vec<Position>, i32, i32)> {
    let mut positions = Vec::with_capacity(entries.len());
    let (mut top, mut bottom) = (0, 0);
    // nvim stores the line before it looks at the column: an entry that is then dropped stays
    // as a whole line unless the next good entry takes its slot.
    let mut dropped = None;
    let whole_line = |line| Position {
        line,
        col: 0,
        len: 0,
    };
    for (index, &entry) in (0i64..).zip(entries) {
        let changed_line = match entry.kind() {
            TypvalKind::List => match parse_position(entry, index).ok()? {
                PositionEntry::Skipped => continue,
                PositionEntry::LineOnly(line) => {
                    dropped = Some(line);
                    continue;
                }
                PositionEntry::Full(position) => {
                    positions.push(position);
                    position.line
                }
            },
            TypvalKind::Number => {
                let line = entry.as_number().unwrap_or(0);
                if line <= 0 {
                    continue;
                }
                positions.push(whole_line(line as i32));
                // As in nvim, a whole-line number entry does not widen the range by its line.
                0
            }
            _ => {
                report_match_error(MatchError::ListOrNumAtPos, MatchErrorArg::Number(index));
                return None;
            }
        };
        dropped = None;
        update_redraw_range(&mut top, &mut bottom, changed_line);
    }
    positions.extend(dropped.map(whole_line));
    Some((positions, top, bottom))
}

pub(crate) fn match_add(
    win: &mut LiveWindowMut<'_>,
    name: &[u8],
    target: MatchTarget<'_>,
    priority: i32,
    mut id: i32,
    conceal: i32,
) -> i32 {
    if name.is_empty() || matches!(target, MatchTarget::Pattern(b"")) {
        return -1;
    }
    if id < -1 || id == 0 {
        report_match_error(MatchError::InvalidIdAdd, MatchErrorArg::Number(id as i64));
        return -1;
    }
    let Some(window) = WindowId::from_ptr(win.as_ptr()) else {
        return -1;
    };
    if id == -1 {
        id = window.take_match_id();
    } else {
        if get_match(win.as_ref(), id).is_some() {
            report_match_error(MatchError::IdTaken, MatchErrorArg::Number(id as i64));
            return -1;
        }
        window.keep_match_ids_clear_of(id);
    }
    // SAFETY: `name` is a readable group name of the given length.
    let group = unsafe { highlight_group::reovim_syn_check_group(name.as_ptr(), name.len()) };
    if group == 0 {
        return -1;
    }
    let matched = match target {
        MatchTarget::Pattern(bytes) => {
            let text = owned_text(bytes);
            let Some(program) = Program::compile(&text) else {
                report_match_error(MatchError::InvalidArg2, MatchErrorArg::Text(&text));
                return -1;
            };
            Matched::Pattern { text, program }
        }
        MatchTarget::Positions(entries) => {
            let Some((positions, top, bottom)) = parse_positions(&entries) else {
                return -1;
            };
            Matched::Positions {
                list: positions.into_iter().map(Cell::new).collect(),
                top,
                bottom,
            }
        }
    };
    let item = Match {
        id,
        priority,
        group,
        conceal,
        matched,
        last: Cell::default(),
    };
    let redraw = redraw_positions(win.as_ref(), &item);
    MATCHES.with_borrow_mut(|lists| {
        let list = lists.entry(window).or_default();
        let at = list.partition_point(|other| other.priority <= priority);
        list.insert(at, Rc::new(item));
    });
    redraw_later(win.as_ref(), redraw);
    id
}

pub(crate) enum MatchErrorArg<'a> {
    Plain,
    Number(i64),
    Text(&'a CStr),
}

pub(crate) fn report_match_error(err: MatchError, arg: MatchErrorArg<'_>) {
    use crate::message::FormatArg;
    let format = retired::reovim_match_error_texts[err.index()];
    let arg = match arg {
        MatchErrorArg::Plain if err == MatchError::MatchAddPosListArg => {
            FormatArg::Str(c"matchaddpos()")
        }
        MatchErrorArg::Plain => {
            debug_assert!(err.is_plain_emsg());
            crate::message::emsg_cstr(format);
            return;
        }
        MatchErrorArg::Text(text) => FormatArg::Str(text),
        MatchErrorArg::Number(value) if err.truncates_to_i32() => {
            FormatArg::Signed(i64::from(value as i32))
        }
        MatchErrorArg::Number(value) => FormatArg::Signed(value),
    };
    crate::message::semsg_fmt(format, &[arg]);
}

#[cfg(test)]
mod matches_safe_tests {
    use super::{
        MAXCOL, MatchError, Position, Search, active_match_covers, advance_empty_match,
        cluster_len, conceal_char, empty_search, is_cursor_in_match, line_tail, match_reaches_min,
        next_search_hl_pos, search_has_prevcol_hl, update_redraw_range,
    };
    use crate::regex::Pos;
    use std::cell::Cell;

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

        assert_eq!(conceal_char(b""), 0);
        assert_eq!(conceal_char(b"*"), b'*' as i32);
        assert_eq!(conceal_char("»".as_bytes()), '»' as i32);
    }

    #[test]
    fn positions_of_a_line_are_found_from_left_to_right() {
        let at = |line, col, len| Cell::new(Position { line, col, len });
        let list = [at(1, 9, 3), at(2, 1, 1), at(1, 1, 2), at(1, 0, 0)];
        let (mut search, mut position) = (empty_search(), 0);
        let mut found = Vec::new();
        while next_search_hl_pos(&mut search, 1, &list, &mut position, 0) != 0 {
            found.push((search.regexp.start[0].col, search.regexp.end[0].col));
        }
        assert_eq!(found, [(0, MAXCOL), (0, 2), (8, 11)]);
        assert_eq!((position, search.line), (0, 0));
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
