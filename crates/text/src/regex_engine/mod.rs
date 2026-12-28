//! Regex compiler/executor kernels borrow C state; allocation and host services stay C-owned.
pub mod boundaries;
use crate::regex_cache as cache;
use crate::regex_equivalence as equivalence;
use crate::terminated;
use crate::upcalls::{
    arabic_shaping as regex_arabic_shaping, reovim_upcall_l2s_ml_get_buf_len as regex_line_len,
    reovim_upcall_l3_regex_is_file as regex_is_file,
    reovim_upcall_l3_regex_mark_position as regex_mark_position,
    reovim_upcall_l3_regex_tv_list_alloc as regex_tv_list_alloc,
    reovim_upcall_l3_regex_tv_list_append_string as regex_tv_list_append_string,
    reovim_upcall_l3_sugcmd_msg_puts as msg_puts, reovim_upcall_l3_utf_head_off as utf_head_off,
    reovim_upcall_l3_verbose_enter as verbose_enter,
    reovim_upcall_l3_verbose_leave as verbose_leave,
};
use reovim_base::globals_retired::{
    RegexCompileKey, regex_program_embeds_state, set_regex_program_embeds_state,
};
mod bt;
mod compiled;
pub use compiled::SharedRegex;
mod nfa;
pub(crate) mod program;
mod substitute;
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
    sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU16, AtomicU32, AtomicU64, Ordering},
};
use reovim_base::{
    allocation::{self, exit_out_of_memory, int_length},
    garray, grapheme,
    libc_ext::{strchr, strnlen},
    text::stored_text,
    text_scan::LiteralScan,
    text_unicode,
    typed_refs::{BufferRef, LiveBuffer, LiveWindow},
    unicode, utf8,
};
use std::{borrow::Cow, ffi::CString, rc::Rc};

pub use crate::regex_types::Position;

pub static REGCOMP_COUNT: AtomicU64 = AtomicU64::new(0);

pub fn dump_regcomp_stats_if_requested() {
    if let Ok(path) = std::env::var("RVI_REGCOMP_STATS_PATH") {
        let count = REGCOMP_COUNT.load(Ordering::Relaxed);
        let _ = std::fs::write(path, count.to_string());
    }
}
pub use substitute::{Callback, Matched, Replacement, SubOptions, TextMatch, append_replacement};

pub(crate) use crate::upcalls::reovim_upcall_l2s_ml_get_buf as get_line;
pub(crate) use crate::upcalls::reovim_upcall_l3_mb_islower as is_lower;
pub(crate) use crate::upcalls::reovim_upcall_l3_mb_isupper as is_upper;
pub(crate) use crate::upcalls::reovim_upcall_l3_mb_toupper as case_upper;
pub(crate) use reovim_base::upcalls::emsg_cstr;
pub(crate) fn format_regex_bt_error(kind: i32, magic: bool, c: i32) -> Option<(bool, String)> {
    let slash = if magic { "" } else { "\\" };
    let ch = (c as u8) as char;
    match kind {
        0 => Some((false, format!("E59: Invalid character after {slash}@"))),
        1 => Some((false, format!("E60: Too many complex {slash}{{...}}s"))),
        2 => Some((false, format!("E61: Nested {slash}*"))),
        3 => Some((false, format!("E62: Nested {slash}{ch}"))),
        4 => Some((false, format!("E51: Too many {slash}("))),
        5 => Some((false, format!("E53: Unmatched {slash}%("))),
        6 => Some((false, format!("E54: Unmatched {slash}("))),
        7 => Some((false, format!("E55: Unmatched {slash})"))),
        8 => Some((true, "E38: Null argument".to_owned())),
        9 => Some((false, format!("E869: (NFA) Unknown operator '\\@{ch}'"))),
        10 => Some((
            false,
            format!("E1281: Atom '\\%#={ch}' must be at the start of the pattern"),
        )),
        11 => Some((
            false,
            format!("E1204: No Number allowed after .: '\\%{ch}'"),
        )),
        12 => Some((false, format!("E64: {slash}{ch} follows nothing"))),
        13 => Some((
            false,
            format!(
                "E877: (NFA regexp) Invalid character class: {}",
                i64::from(c)
            ),
        )),
        14 => Some((false, format!("E866: (NFA regexp) Misplaced {ch}"))),
        15 => Some((false, format!("E867: (NFA) Unknown operator '\\z{ch}'"))),
        16 => Some((
            false,
            format!("E1273: (NFA regexp) missing value in '\\%{ch}'"),
        )),
        17 => Some((false, format!("E867: (NFA) Unknown operator '\\%{ch}'"))),
        _ => None,
    }
}
pub(crate) fn regparse_getdigits(strict: bool, def: i32) -> i32 {
    let (val, consumed) =
        regparse_with_tail(|slice| reovim_base::text::getdigits_i32_bytes(slice, strict, def));
    regparse_advance(consumed);
    val
}
pub(crate) use crate::upcalls::reovim_upcall_l3_regex_is_ident as is_ident;
pub(crate) use crate::upcalls::reovim_upcall_l3_regex_mb_tolower as case_lower;
pub(crate) use crate::upcalls::reovim_upcall_l4e_t_vim_iswordp_buf as word_text;
pub(crate) use crate::upcalls::reovim_upcall_l5i_os_breakcheck as poll_breakcheck;
pub use allocation::reovim_xfree as free;
pub use allocation::reovim_xmalloc as alloc;
pub(crate) use boundaries::reovim_regex_cpo_flags as cpo;
pub(crate) use boundaries::reovim_regex_word as is_word;
pub(crate) use reovim_base::grapheme::utf_iscomposing_legacy as iscomposing;
pub(crate) use reovim_base::upcalls::iemsg_cstr as internal_message;
pub(crate) use reovim_base::upcalls::vim_isprintc as is_print;

#[inline(always)]
pub const fn buffer_line_count() -> usize {
    8
}
#[inline]
pub fn switch_message(pat: &core::ffi::CStr) {
    verbose_enter();
    msg_puts(b"Switching to backtracking RE engine for pattern: ");
    msg_puts(pat.to_bytes());
    verbose_leave();
}
#[inline]
pub fn fold(c: i32) -> i32 {
    reovim_base::utf8proc::fold_single(c)
}
#[inline]
pub fn compare(a: &[u8], b: &[u8]) -> i32 {
    text_unicode::utf_casecmp(a, b)
}
#[inline]
pub fn strnicmp(a: &[u8], b: &[u8]) -> i32 {
    compare(a, b)
}
#[inline]
pub(crate) fn siemsg_str(msg: &str) {
    reovim_base::upcalls::siemsg(msg.as_bytes());
}
#[inline]
pub(crate) fn semsg_str(msg: &str) {
    reovim_base::upcalls::semsg(msg.as_bytes());
}
pub(crate) fn report_pattern_error(kind: i32, magic: bool, c: i32, set_rc_did_emsg: bool) {
    if let Some((is_internal, msg)) = format_regex_bt_error(kind, magic, c) {
        if is_internal {
            siemsg_str(&msg);
        } else {
            semsg_str(&msg);
        }
        if set_rc_did_emsg {
            rc_did_emsg_set(true);
        }
    }
}
#[inline]
pub(crate) fn verbose_level() -> i64 {
    reovim_base::live_state::verbose()
}
#[inline]
pub fn recursive_error() {
    emsg_cstr(c"E956: Cannot use pattern recursively");
}
#[inline]
pub fn sub_too_long() {
    emsg_cstr(c"E1240: Resulting text too long");
}
/// The place of the mark `name` in the buffer of the match. Can read lines.
#[inline]
fn mark_position(rex: &Rex<'_>, name: i32) -> Option<Pos> {
    let window = reovim_base::live_state::current_window().map(LiveWindow::raw);
    let mark = regex_mark_position(rex.buf?.raw(), window, name)?;
    Some(Pos {
        line: mark.line,
        col: mark.col,
    })
}

/// A place in the text of a match: a line counted from the first one, always 0 in a string, and
/// the column in it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub line: i32,
    pub col: i32,
}
impl Pos {
    /// The start or the end of a group that did not take part.
    pub const UNSET: Self = Self { line: -1, col: -1 };
}
/// A place the backtracking engine can return to, and how many back positions there were.
#[derive(Clone, Copy)]
pub struct Saved {
    pub pos: Pos,
    pub len: i32,
}
impl Saved {
    const fn zeroed() -> Self {
        Self {
            pos: Pos { line: 0, col: 0 },
            len: 0,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RegItem {
    pub state: i32,
    pub no: i16,
    pub scan: *mut u8,
    pub saved: Saved,
}
impl RegItem {
    pub const fn new(state: i32, scan: *mut u8) -> Self {
        Self {
            state,
            no: 0,
            scan,
            saved: Saved::zeroed(),
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Behind {
    pub after: Saved,
    pub behind: Saved,
    pub need_clear: i32,
    pub start: [Pos; 10],
    pub end: [Pos; 10],
}
/// What a `Behind` counts for 'maxmempattern', which is the size of nvim's `regbehind_T`.
const BEHIND_BYTES: usize = 200;
const _: () = assert!(
    size_of::<RegItem>() == 32,
    "'maxmempattern' counts nvim's size"
);
impl Behind {
    pub const fn zeroed() -> Self {
        Self {
            after: Saved::zeroed(),
            behind: Saved::zeroed(),
            need_clear: 0,
            start: [Pos { line: 0, col: 0 }; 10],
            end: [Pos { line: 0, col: 0 }; 10],
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Star {
    pub next: i32,
    pub folded: i32,
    pub count: i64,
    pub min: i64,
    pub max: i64,
}
#[repr(C)]
pub struct ParseState {
    pub parse_pos: usize,
    pub prev_len: i32,
    pub current: i32,
    pub prev: i32,
    pub prevprev: i32,
    pub next: i32,
    pub start: i32,
    pub prev_start: i32,
    pub groups: i32,
}
pub use crate::regex_types::Match;
use crate::regex_types::group_len;
pub use program::Program;
use program::{BtProgram, Code, Compiled, NfaProgram};
/// A pattern and the last match of it in the lines of a buffer.
pub struct MultiMatch {
    pub prog: Option<Program>,
    pub start: [Pos; 10],
    pub end: [Pos; 10],
    pub col: i32,
    pub ic: i32,
    pub maxcol: i32,
}

impl MultiMatch {
    pub const fn new(prog: Option<Program>, ic: i32) -> Self {
        Self {
            prog,
            start: [Pos { line: 0, col: 0 }; 10],
            end: [Pos { line: 0, col: 0 }; 10],
            col: 0,
            ic,
            maxcol: 0,
        }
    }

    /// Whether there is a pattern, and it can match across lines.
    #[inline]
    pub fn is_multiline(&self) -> bool {
        self.prog.as_ref().is_some_and(Program::is_multiline)
    }

    /// Vim's `vim_regexec_multi()`: looks for the pattern in the text that starts at `place`. The
    /// lines of the result are relative to it. Matching ends when the clock passes `deadline`.
    #[inline]
    pub fn find(&mut self, place: Place<'_>, deadline: Option<u64>) -> Found {
        let mut prog = self.prog.take();
        let found = vim_regexec_multi(self, &mut prog, place, deadline);
        self.prog = prog;
        found
    }

    /// [`Self::find`] for a pattern that is kept elsewhere. `prog` is another program afterwards
    /// when the match went over to the other engine.
    #[inline]
    pub fn find_with(
        &mut self,
        prog: &mut Option<Program>,
        place: Place<'_>,
        deadline: Option<u64>,
    ) -> Found {
        vim_regexec_multi(self, prog, place, deadline)
    }
}

/// Where a search in a buffer starts.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    /// The window whose cursor and Visual area the pattern can ask for.
    pub win: Option<LiveWindow<'a>>,
    pub buf: LiveBuffer<'a>,
    pub line: i32,
    pub col: i32,
}

/// What a search in a buffer gave.
#[derive(Clone, Copy, Default)]
pub struct Found {
    /// The number of lines the match touches, 0 without a match.
    pub lines: i32,
    pub timed_out: bool,
}
/// The `\z(...\)` groups a syntax start pattern captured, shared by the syntax
/// states that matched it and read back by `\z1`..`\z9` in its end pattern.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExtMatch {
    matches: [Option<CString>; 10],
}

impl ExtMatch {
    /// Group `index` (`0..10`), `None` when it did not participate.
    pub fn group(&self, index: usize) -> Option<&CStr> {
        self.matches[index].as_deref()
    }

    /// Stores `bytes` (up to a NUL, as the C string it replaces) as group `index`.
    fn set_group(&mut self, index: usize, bytes: &[u8]) {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        self.matches[index] = CString::new(&bytes[..end]).ok();
    }
}
/// One execution of a pattern: what is matched, and how far the match is.
pub(crate) struct Rex<'a> {
    /// The groups and the column of the match that is made.
    pub start: &'a mut [Pos; 10],
    pub end: &'a mut [Pos; 10],
    pub match_col: &'a mut i32,
    /// Whether the text is in the lines of `buf`, not a string.
    pub multi: bool,
    /// The window that a pattern can ask for the cursor and the Visual area.
    pub win: Option<LiveWindow<'a>>,
    pub buf: Option<LiveBuffer<'a>>,
    pub first: i32,
    pub maxline: i32,
    pub linebreak: bool,
    pub line_number: i32,
    /// The string, when the text is not in a buffer.
    pub text: &'a [u8],
    /// Where the NFA is in the line, and the length of the line that [`with_line`] lends now.
    pub col: i32,
    pub length: i32,
    /// The line and the place in it for the backtracking engine.
    pub line: *mut u8,
    pub input: *mut u8,
    pub clear: i32,
    pub clear_z: i32,
    pub ic: bool,
    pub icombine: bool,
    pub nobreak: bool,
    pub maxcol: i32,
    pub zend: i32,
    pub backref: i32,
    pub listid: i32,
    pub alt_listid: i32,
    pub zgroups: i32,
    /// When matching ends without a result, whether it did, and how often that was not looked at.
    pub deadline: Option<u64>,
    pub timed_out: bool,
    pub time_count: i32,
    /// The column up to which the line is known to have no overlong encoding, in this execution.
    pub clean: usize,
}
/// The number of bytes from `from` up to `to` in one text. nvim counts them with an `int`.
#[inline(always)]
fn text_distance(from: *const u8, to: *const u8) -> i32 {
    let distance = to.addr().wrapping_sub(from.addr()).cast_signed();
    i32::try_from(distance).unwrap_or_else(|_| exit_out_of_memory())
}

impl Rex<'_> {
    /// Whether the end of a group that is still open is looked at, which only a back-reference in a
    /// string does. The slots of the threads forget what earlier texts left in them then.
    #[inline(always)]
    fn open_ends_matter(&self) -> bool {
        self.backref != 0 && !self.multi
    }
    /// The column of the input in its line.
    #[inline(always)]
    fn column(&self) -> i32 {
        text_distance(self.line, self.input)
    }
    /// The place of the input.
    #[inline(always)]
    fn here(&self) -> Pos {
        Pos {
            line: self.line_number,
            col: self.column(),
        }
    }
}
impl<'a> Rex<'a> {
    /// An execution in the string at `line`.
    fn in_string(program: &Compiled, m: &'a mut Match, line: &'a CStr, linebreak: bool) -> Self {
        Self {
            linebreak,
            first: LastFirstLine::get(),
            text: line.to_bytes(),
            line: line.as_ptr().cast_mut().cast(),
            ..Self::new(
                program.flags,
                program.re_flags,
                m.ic,
                &mut m.start,
                &mut m.end,
                &mut m.col,
            )
        }
    }

    /// An execution in the lines of a buffer.
    fn in_lines(program: &Compiled, m: &'a mut MultiMatch, place: Place<'a>) -> Self {
        LastFirstLine::matched_from(place.line);
        Self {
            multi: true,
            buf: Some(place.buf),
            win: place.win,
            first: place.line,
            maxline: place.buf.line_count().wrapping_sub(place.line),
            maxcol: m.maxcol,
            ..Self::new(
                program.flags,
                program.re_flags,
                m.ic != 0,
                &mut m.start,
                &mut m.end,
                &mut m.col,
            )
        }
    }

    /// The start of an execution. `ic` holds unless the pattern itself says otherwise.
    fn new(
        flags: u32,
        re_flags: i32,
        ic: bool,
        start: &'a mut [Pos; 10],
        end: &'a mut [Pos; 10],
        match_col: &'a mut i32,
    ) -> Self {
        Self {
            start,
            end,
            match_col,
            multi: false,
            win: None,
            buf: reovim_base::live_state::current_buffer(),
            first: 0,
            maxline: 0,
            linebreak: false,
            line_number: 0,
            text: b"",
            col: 0,
            length: 0,
            line: ptr::null_mut(),
            input: ptr::null_mut(),
            clear: 0,
            clear_z: 0,
            ic: match flags & 3 {
                0 => ic,
                own => own & 1 != 0,
            },
            icombine: flags & 8 != 0,
            nobreak: re_flags & 16 != 0,
            maxcol: 0,
            zend: 0,
            backref: 0,
            listid: 0,
            alt_listid: 0,
            zgroups: 0,
            deadline: None,
            timed_out: false,
            time_count: 0,
            clean: 0,
        }
    }

    /// The address of the buffer whose options hold, for the calls that take one.
    fn buffer_ptr(&self) -> *mut c_void {
        self.buf.map_or(ptr::null_mut(), LiveBuffer::as_ptr)
    }

    /// The window of the match, or else the current one.
    fn live_window(&self) -> Option<LiveWindow<'a>> {
        self.win.or_else(reovim_base::live_state::current_window)
    }

    /// The place of the NFA.
    #[inline(always)]
    fn place(&self) -> Pos {
        Pos {
            line: self.line_number,
            col: self.col,
        }
    }

    /// Goes to the line before this one, or stays when there is none.
    fn go_to_previous_line(&mut self) -> bool {
        let exists = self.first + self.line_number > 1;
        self.line_number -= i32::from(exists);
        exists
    }

    #[inline]
    fn is_keyword(&self, c: i32) -> bool {
        is_keyword(&keywords_of(self.buf), c)
    }

    /// The class of the character that `text` starts with: 0 for white space and the end of the
    /// line, 1 for punctuation, more for a word.
    #[inline]
    fn class(&self, text: &[u8]) -> i32 {
        let keywords = keywords_of(self.buf);
        match text.first() {
            Some(&byte) if byte < 0x80 => {
                classify_ascii_regex_class(byte, &[keywords[0], keywords[1]])
            }
            _ => unicode::mb_class_slice(
                text,
                &keywords,
                reovim_base::utf8proc::unicode_property_bits,
            ),
        }
    }

    /// The window of the match, or else the current one.
    fn window(&self) -> *mut c_void {
        self.win.map_or_else(
            reovim_base::live_state::current_window_ptr,
            LiveWindow::as_ptr,
        )
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubMatch {
    pub single: *mut Match,
    pub multi: *mut MultiMatch,
    pub first: i32,
    pub maxline: i32,
    pub linebreak: i32,
}
impl SubMatch {
    const fn zeroed() -> Self {
        Self {
            single: ptr::null_mut(),
            multi: ptr::null_mut(),
            first: 0,
            maxline: 0,
            linebreak: 0,
        }
    }
}
impl Default for SubMatch {
    fn default() -> Self {
        Self::zeroed()
    }
}
mod states;
pub(crate) use states::{State, StateId, StateRef, States};
/// A part of a pattern while its states are built: where it starts, and the ends in it that
/// lead nowhere yet.
#[derive(Clone, Copy)]
pub struct Frag {
    pub start: StateId,
    pub out: states::OpenEnd,
}
/// Where a group starts and ends.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Capture {
    pub start: Pos,
    /// `Pos::UNSET` in a match that has no such group, and in a group that is open for the first
    /// time. Where [`Rex::open_ends_matter`] such a group keeps what its thread has here: an end
    /// from this execution, or `NOT_ENDED`.
    pub end: Pos,
}
impl Capture {
    pub const UNSET: Self = Self {
        start: Pos::UNSET,
        end: Pos::UNSET,
    };
    /// The end of a group in a thread that no group ended in yet. nvim has memory without a value
    /// there, so that a back-reference inside of its own group finds no text that is the same.
    pub const NOT_ENDED: Pos = Pos { line: -2, col: 0 };
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Sub {
    pub used: i32,
    pub positions: [Capture; 10],
    pub original_col: i32,
}
impl Sub {
    const fn zeroed() -> Self {
        Self {
            used: 0,
            positions: [Capture::UNSET; 10],
            original_col: 0,
        }
    }

    /// Drops the captures. Of the positions from `used` on only the end of a group that starts to
    /// be used is looked at, by a back-reference inside of the group.
    #[inline]
    fn reset(&mut self) {
        self.used = 0;
        self.original_col = 0;
    }
}
impl Default for Sub {
    fn default() -> Self {
        Self::zeroed()
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Subs {
    pub normal: Sub,
    pub syntax: Sub,
}
impl Subs {
    const fn zeroed() -> Self {
        Self {
            normal: Sub::zeroed(),
            syntax: Sub::zeroed(),
        }
    }

    /// Takes the captures of the thread that these stand for while its states are added. With
    /// `ends_matter` that includes the ends it has for groups that it does not use yet.
    fn follow(&mut self, thread: &Self, ends_matter: bool, syntax_groups: bool) {
        if ends_matter {
            self.normal = thread.normal;
        } else {
            copy_sub(&mut self.normal, &thread.normal);
        }
        if syntax_groups {
            copy_sub(&mut self.syntax, &thread.syntax);
        }
    }
}
impl Default for Subs {
    fn default() -> Self {
        Self::zeroed()
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pim {
    pub result: i32,
    pub state: StateId,
    pub subs: Subs,
    pub end: Pos,
}
impl Pim {
    pub const fn zeroed() -> Self {
        Self {
            result: 0,
            state: StateId::NONE,
            subs: Subs::zeroed(),
            end: Pos { line: 0, col: 0 },
        }
    }
}
impl Default for Pim {
    fn default() -> Self {
        Self::zeroed()
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Thread {
    pub state: StateId,
    pub count: i32,
    pub pim: Pim,
    pub subs: Subs,
}
impl Thread {
    pub const fn zeroed() -> Self {
        Self {
            state: StateId::NONE,
            count: 0,
            pim: Pim::zeroed(),
            subs: Subs::zeroed(),
        }
    }

    /// Makes the ends that groups of other executions had unknown.
    #[cold]
    #[inline(never)]
    fn forget_ends(&mut self) {
        let unknown = Capture {
            start: Pos::UNSET,
            end: Capture::NOT_ENDED,
        };
        self.subs.normal.positions = [unknown; 10];
        self.pim.subs.normal.positions = [unknown; 10];
    }
}
/// Threads of a state list. A `Thread` has room for every capture of three groups of positions,
/// far more than a match uses, so emptying the list keeps its slots and adding a thread fills in
/// only what that thread has.
#[derive(Default)]
pub struct ThreadList {
    slots: Vec<Thread>,
    used: usize,
}

impl core::ops::Deref for ThreadList {
    type Target = [Thread];
    #[inline]
    fn deref(&self) -> &[Thread] {
        &self.slots[..self.used]
    }
}

impl core::ops::DerefMut for ThreadList {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Thread] {
        &mut self.slots[..self.used]
    }
}

impl ThreadList {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            used: 0,
        }
    }

    fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    #[inline]
    fn clear(&mut self) {
        self.used = 0;
    }

    /// Starts an execution. `ends_matter`: see [`Rex::open_ends_matter`].
    fn start(&mut self, ends_matter: bool) {
        if ends_matter {
            // The slots have ends from other texts. This keeps their memory.
            self.slots.clear();
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let mut thread = Thread::zeroed();
        thread.forget_ends();
        self.slots.push(thread);
    }

    /// Appends a thread in `state` without captures or a postponed look-around.
    #[inline(always)]
    fn add(&mut self, state: StateId) -> &mut Thread {
        if self.used == self.slots.len() {
            self.grow();
        }
        let thread = &mut self.slots[self.used];
        self.used += 1;
        thread.state = state;
        thread.count = 0;
        thread.pim.result = 0;
        thread.pim.state = StateId::NONE;
        thread.subs.normal.reset();
        thread.subs.syntax.reset();
        thread
    }

    /// Puts the last `count` threads where thread `idx` is, which goes away.
    fn replace_with_last(&mut self, idx: usize, count: usize) {
        let last = self.used - 1;
        if count == 1 {
            self.slots.swap(idx, last);
        } else {
            self.slots[idx..=last].rotate_left(1);
            self.slots[idx..last].rotate_right(count);
        }
        self.used = last;
    }
}

#[derive(Default)]
pub struct StateList {
    pub threads: ThreadList,
    pub len: i32,
    pub id: i32,
    pub has_pim: i32,
    /// The ASCII character the threads are tried at, -1 when it is not known.
    pub at: i32,
    /// A thread that is certain to end at `at` was left out.
    pub left_out: bool,
    /// Thread being replaced by `addstate_here`. nvim updates the captures of that thread in
    /// place while it adds the new states, so it always holds the positions being added.
    pub current: Option<usize>,
}
impl StateList {
    pub const fn zeroed() -> Self {
        Self {
            threads: ThreadList::new(),
            len: 0,
            id: 0,
            has_pim: 0,
            at: -1,
            left_out: false,
            current: None,
        }
    }
}
#[repr(C)]
pub struct AChar {
    pub c: u32,
    pub isolated: u32,
    pub initial: u32,
    pub medial: u32,
    pub final_form: u32,
}

/// `offsetof(win_T, w_cursor)`.
pub const WINDOW_CURSOR: usize = reovim_base::typed_refs::win::CURSOR.offset();
/// `offsetof(win_T, w_buffer)`.
pub const WINDOW_BUFFER: usize = reovim_base::typed_refs::win::BUFFER.offset();

/// Atomic regex pattern parser cursor state (replaces 7 scattered `SyncCell<i32>` globals).
pub(crate) struct ParserCursor {
    prev_len: AtomicI32,
    current: AtomicI32,
    prev: AtomicI32,
    prevprev: AtomicI32,
    next: AtomicI32,
    at_start: AtomicI32,
    prev_at_start: AtomicI32,
}

impl ParserCursor {
    const fn new() -> Self {
        Self {
            prev_len: AtomicI32::new(0),
            current: AtomicI32::new(0),
            prev: AtomicI32::new(0),
            prevprev: AtomicI32::new(0),
            next: AtomicI32::new(0),
            at_start: AtomicI32::new(0),
            prev_at_start: AtomicI32::new(0),
        }
    }

    #[inline]
    pub(crate) fn reset(&self) {
        self.prev_len.store(0, Ordering::Relaxed);
        self.current.store(-1, Ordering::Relaxed);
        self.prevprev.store(-1, Ordering::Relaxed);
        self.prev.store(-1, Ordering::Relaxed);
        self.next.store(-1, Ordering::Relaxed);
        self.at_start.store(1, Ordering::Relaxed);
        self.prev_at_start.store(0, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn snapshot(&self, parse_pos: usize, groups: i32) -> ParseState {
        ParseState {
            parse_pos,
            prev_len: self.prev_len.load(Ordering::Relaxed),
            current: self.current.load(Ordering::Relaxed),
            prev: self.prev.load(Ordering::Relaxed),
            prevprev: self.prevprev.load(Ordering::Relaxed),
            next: self.next.load(Ordering::Relaxed),
            start: self.at_start.load(Ordering::Relaxed),
            prev_start: self.prev_at_start.load(Ordering::Relaxed),
            groups,
        }
    }

    #[inline]
    pub(crate) fn restore(&self, state: &ParseState) {
        self.prev_len.store(state.prev_len, Ordering::Relaxed);
        self.current.store(state.current, Ordering::Relaxed);
        self.prev.store(state.prev, Ordering::Relaxed);
        self.prevprev.store(state.prevprev, Ordering::Relaxed);
        self.next.store(state.next, Ordering::Relaxed);
        self.at_start.store(state.start, Ordering::Relaxed);
        self.prev_at_start
            .store(state.prev_start, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn advance(&self, step_len: i32) {
        self.prev_len.store(step_len, Ordering::Relaxed);
        let old_start = self.at_start.swap(0, Ordering::Relaxed);
        self.prev_at_start.store(old_start, Ordering::Relaxed);
        let old_prev = self.prev.load(Ordering::Relaxed);
        self.prevprev.store(old_prev, Ordering::Relaxed);
        let old_cur = self.current.load(Ordering::Relaxed);
        self.prev.store(old_cur, Ordering::Relaxed);
        let old_next = self.next.swap(-1, Ordering::Relaxed);
        self.current.store(old_next, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn unget(&self) -> usize {
        let old_cur = self.current.load(Ordering::Relaxed);
        self.next.store(old_cur, Ordering::Relaxed);
        let old_prev = self.prev.load(Ordering::Relaxed);
        self.current.store(old_prev, Ordering::Relaxed);
        let old_prevprev = self.prevprev.load(Ordering::Relaxed);
        self.prev.store(old_prevprev, Ordering::Relaxed);
        let old_prev_start = self.prev_at_start.swap(0, Ordering::Relaxed);
        self.at_start.store(old_prev_start, Ordering::Relaxed);
        self.prev_len.load(Ordering::Relaxed) as usize
    }

    #[inline]
    pub(crate) fn curchr(&self) -> i32 {
        self.current.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn set_curchr(&self, v: i32) {
        self.current.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn set_prevchr_len(&self, v: i32) {
        self.prev_len.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn prevchr(&self) -> i32 {
        self.prev.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn set_prevchr(&self, v: i32) {
        self.prev.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn prevprevchr(&self) -> i32 {
        self.prevprev.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn set_prevprevchr(&self, v: i32) {
        self.prevprev.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn at_start(&self) -> i32 {
        self.at_start.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn set_at_start(&self, v: i32) {
        self.at_start.store(v, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn prev_at_start(&self) -> i32 {
        self.prev_at_start.load(Ordering::Relaxed)
    }

    #[inline]
    pub(crate) fn set_prev_at_start(&self, v: i32) {
        self.prev_at_start.store(v, Ordering::Relaxed);
    }
}

pub(crate) static PARSER_CURSOR: ParserCursor = ParserCursor::new();
#[inline(always)]
pub(crate) fn regnpar_get() -> i32 {
    REGNPAR.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn regnpar_set(v: i32) {
    REGNPAR.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn regnpar_fetch_inc() -> i32 {
    REGNPAR.fetch_add(1, Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn regnzpar_get() -> i32 {
    REGNZPAR.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn regnzpar_set(v: i32) {
    REGNZPAR.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn regnzpar_fetch_inc() -> i32 {
    REGNZPAR.fetch_add(1, Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn re_has_z_get() -> i32 {
    RE_HAS_Z.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn re_has_z_set(v: i32) {
    RE_HAS_Z.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub fn had_eol_get() -> i32 {
    HAD_EOL.with(core::cell::Cell::get)
}
#[inline(always)]
pub(crate) fn had_eol_set(v: i32) {
    HAD_EOL.with(|c| c.set(v));
}
#[inline(always)]
pub(crate) fn reg_magic_get() -> i32 {
    REG_MAGIC.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn reg_magic_set(v: i32) {
    REG_MAGIC.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn reg_string_get() -> i32 {
    REG_STRING.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn reg_string_set(v: i32) {
    REG_STRING.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn reg_strict_get() -> i32 {
    REG_STRICT.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn reg_strict_set(v: i32) {
    REG_STRICT.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn num_complex_braces_get() -> i32 {
    NUM_COMPLEX_BRACES.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn num_complex_braces_set(v: i32) {
    NUM_COMPLEX_BRACES.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn num_complex_braces_inc() {
    NUM_COMPLEX_BRACES.fetch_add(1, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn reg_toolong_get() -> i32 {
    REG_TOOLONG.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn reg_toolong_set(v: i32) {
    REG_TOOLONG.store(v, Ordering::Relaxed);
}
/// Adds `by` to a counter only the editor thread changes, and returns the new value. An atomic
/// addition would make every state of a match wait for the one before.
#[inline(always)]
fn step(counter: &AtomicI32, by: i32) -> i32 {
    let value = counter.load(Ordering::Relaxed).wrapping_add(by);
    counter.store(value, Ordering::Relaxed);
    value
}
#[inline(always)]
pub(crate) fn nfa_ll_index_get() -> i32 {
    NFA_LL_INDEX.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn nfa_ll_index_inc() {
    step(&NFA_LL_INDEX, 1);
}
#[inline(always)]
pub(crate) fn nfa_ll_index_dec() {
    step(&NFA_LL_INDEX, -1);
}
#[inline(always)]
pub(crate) fn wants_nfa_get() -> bool {
    WANTS_NFA.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn wants_nfa_set(v: bool) {
    WANTS_NFA.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn reg_cpo_lit_get() -> i32 {
    REG_CPO_LIT.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn reg_cpo_lit_set(v: i32) {
    REG_CPO_LIT.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub fn rc_did_emsg() -> bool {
    RC_DID_EMSG.with(core::cell::Cell::get)
}
#[inline(always)]
pub fn rc_did_emsg_set(v: bool) {
    RC_DID_EMSG.with(|c| c.set(v));
}
struct RegParseBuf {
    bytes: Vec<u8>,
    pos: usize,
}

impl RegParseBuf {
    const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            pos: 0,
        }
    }

    #[inline]
    fn init(&mut self, src: &[u8]) {
        self.bytes.clear();
        self.bytes.extend_from_slice(src);
        self.bytes.push(0);
        self.pos = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.bytes.len().saturating_sub(1)
    }

    #[inline]
    fn tail(&self) -> &[u8] {
        let end = self.len();
        let start = self.pos.min(end);
        &self.bytes[start..end]
    }

    #[inline]
    fn slice_from(&self, pos: usize) -> &[u8] {
        let end = self.len();
        let start = pos.min(end);
        &self.bytes[start..end]
    }

    #[inline]
    fn byte_at(&self, off: usize) -> u8 {
        let idx = self.pos + off;
        if idx < self.len() { self.bytes[idx] } else { 0 }
    }

    #[inline]
    fn set_pos(&mut self, pos: usize) {
        self.pos = pos.min(self.len());
    }
}

thread_local! {
    static REGPARSE_BUF: core::cell::RefCell<RegParseBuf> =
        const { core::cell::RefCell::new(RegParseBuf::new()) };
    static BT_CODE_BUF: core::cell::RefCell<Vec<u8>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

#[inline]
pub(crate) fn regparse_init(src: &[u8]) {
    REGPARSE_BUF.with(|cell| cell.borrow_mut().init(src));
}
#[inline]
pub(crate) fn regparse_pos() -> usize {
    REGPARSE_BUF.with(|cell| cell.borrow().pos)
}
#[inline]
pub(crate) fn regparse_set_pos(pos: usize) {
    REGPARSE_BUF.with(|cell| cell.borrow_mut().set_pos(pos));
}
#[inline]
pub(crate) fn regparse_advance(n: usize) {
    REGPARSE_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        let next = buf.pos.saturating_add(n);
        buf.set_pos(next);
    });
}
#[inline]
pub(crate) fn regparse_back(n: usize) {
    REGPARSE_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        buf.pos = buf.pos.saturating_sub(n);
    });
}
#[inline]
pub(crate) fn regparse_peek() -> u8 {
    REGPARSE_BUF.with(|cell| cell.borrow().byte_at(0))
}
#[inline]
pub(crate) fn regparse_byte_at(off: usize) -> u8 {
    REGPARSE_BUF.with(|cell| cell.borrow().byte_at(off))
}
#[inline]
pub(crate) fn regparse_with_tail<R>(f: impl FnOnce(&[u8]) -> R) -> R {
    REGPARSE_BUF.with(|cell| f(cell.borrow().tail()))
}
#[inline]
pub(crate) fn regparse_with_slice_from<R>(pos: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    REGPARSE_BUF.with(|cell| f(cell.borrow().slice_from(pos)))
}
pub(crate) fn regparse_step_back(old: usize) {
    REGPARSE_BUF.with(|cell| {
        let mut buf = cell.borrow_mut();
        if buf.pos > old && buf.pos < buf.bytes.len() {
            let base = &buf.bytes[old..];
            let p_idx = buf.pos - old - 1;
            // SAFETY: `buf.bytes` ends with NUL and `p_idx < base.len()`.
            let off = unsafe { utf_head_off(base.as_ptr(), base.as_ptr().add(p_idx)) } as usize;
            buf.pos = buf.pos.saturating_sub(off + 1).max(old);
        }
    });
}
#[inline]
pub(crate) fn regparse_engine_directive_digit() -> Option<u8> {
    regparse_with_tail(|tail| {
        if tail.first() == Some(&b'=') && matches!(tail.get(1), Some(b'0'..=b'2')) {
            Some(tail[1])
        } else {
            None
        }
    })
}
pub(crate) fn regparse_next_composing(state: &mut i32) -> Option<i32> {
    let arabic = arabic_enabled();
    regparse_with_tail(|tail| {
        if tail.is_empty() {
            return None;
        }
        let bytes = utf8::byte_length_slice(tail).min(tail.len());
        if !compose_slice(tail, &tail[bytes..], state, arabic) {
            return None;
        }
        Some(utf8::decode_with_length_slice(tail).1)
    })
}
#[inline]
pub(crate) fn bt_code_clear() {
    BT_CODE_BUF.with(|cell| cell.borrow_mut().clear());
}
#[inline]
pub(crate) fn bt_code_with<R>(f: impl FnOnce(&[u8]) -> R) -> R {
    BT_CODE_BUF.with(|cell| f(&cell.borrow()))
}
#[inline]
pub(crate) fn bt_code_byte(pos: usize) -> u8 {
    BT_CODE_BUF.with(|cell| cell.borrow()[pos])
}
#[inline]
pub(crate) fn bt_code_set_byte(pos: usize, val: u8) {
    BT_CODE_BUF.with(|cell| cell.borrow_mut()[pos] = val);
}
/// The cursor for `\%.l`, `\%.c` and `\%.v`; the program then holds this position.
pub(crate) fn cursor_and_end_vcol_for_program(need_vcol: bool) -> (Position, i32) {
    set_regex_program_embeds_state(true);
    let window = reovim_base::live_state::current_window();
    let mut cursor = window.map_or(Position::default(), |window| {
        window.read(reovim_base::typed_refs::win::CURSOR)
    });
    let end = match window {
        Some(window) if need_vcol => {
            crate::upcalls::reovim_upcall_l5c_vvcols(window, &mut cursor).1
        }
        _ => 0,
    };
    (cursor, end)
}
#[inline(always)]
pub(crate) fn regflags_get() -> u32 {
    REGFLAGS.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn regflags_set(v: u32) {
    REGFLAGS.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn regflags_or(bits: u32) {
    REGFLAGS.fetch_or(bits, Ordering::Relaxed);
}
/// What the pattern that is parsed has: back-references, and `\ze`.
#[inline(always)]
pub(crate) fn rex_set_backref() {
    PATTERN_BACKREF.store(1, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn rex_set_zend() {
    PATTERN_ZEND.store(1, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn rsm_get() -> SubMatch {
    RSM.with(core::cell::Cell::get)
}
#[inline(always)]
pub(crate) fn rsm_set(v: SubMatch) {
    RSM.with(|c| c.set(v));
}
/// Backtracking stack of one match. An item says where to go on; the items for `*`, `\{}` and
/// look-behind also own the entry on top of the matching payload stack, so an item without a
/// payload stays small.
#[derive(Default)]
pub(crate) struct RegStack {
    items: Vec<RegItem>,
    stars: Vec<Star>,
    behinds: Vec<Behind>,
    logical_bytes: usize,
}

/// Payload stack an item in `state` owns an entry of.
enum Payload {
    None,
    Star,
    Behind,
}

impl Payload {
    #[inline]
    const fn of(state: i32) -> Self {
        match state {
            10 | 11 => Self::Behind,
            12 | 13 => Self::Star,
            _ => Self::None,
        }
    }
}

impl RegStack {
    const fn new() -> Self {
        Self {
            items: Vec::new(),
            stars: Vec::new(),
            behinds: Vec::new(),
            logical_bytes: 0,
        }
    }

    #[cfg(test)]
    #[inline]
    fn len_bytes(&self) -> usize {
        self.logical_bytes
    }

    #[inline]
    fn exceeds_maxmem(&self, maxmem_kb: i64) -> bool {
        i64::from((self.logical_bytes as u32) >> 10) >= maxmem_kb
    }

    #[inline]
    pub(crate) fn reset(&mut self) {
        self.items.clear();
        self.stars.clear();
        self.behinds.clear();
        self.logical_bytes = 0;
    }

    #[inline]
    fn trim_if_over(&mut self, max_items: usize) {
        if self.items.capacity() > max_items {
            *self = Self::new();
        }
    }

    #[inline]
    #[must_use]
    pub(crate) fn push(&mut self, item: RegItem, maxmem_kb: i64) -> bool {
        if self.exceeds_maxmem(maxmem_kb) {
            return false;
        }
        self.logical_bytes += size_of::<RegItem>();
        self.items.push(item);
        true
    }

    #[inline]
    #[must_use]
    pub(crate) fn push_star(&mut self, item: RegItem, star: Star, maxmem_kb: i64) -> bool {
        let pushed = self.push(item, maxmem_kb);
        if pushed {
            self.logical_bytes += size_of::<Star>();
            self.stars.push(star);
        }
        pushed
    }

    #[inline]
    #[must_use]
    pub(crate) fn push_behind(&mut self, item: RegItem, behind: Behind, maxmem_kb: i64) -> bool {
        let pushed = self.push(item, maxmem_kb);
        if pushed {
            self.logical_bytes += BEHIND_BYTES;
            self.behinds.push(behind);
        }
        pushed
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[inline]
    pub(crate) fn top(&self) -> Option<RegItem> {
        self.items.last().copied()
    }

    #[inline]
    pub(crate) fn set_top(&mut self, item: RegItem) {
        if let Some(top) = self.items.last_mut() {
            *top = item;
        }
    }

    /// Payload of the topmost `*` or `\{}` item.
    #[inline]
    pub(crate) fn top_star(&mut self) -> Option<&mut Star> {
        self.stars.last_mut()
    }

    /// Payload of the topmost look-behind item.
    #[inline]
    pub(crate) fn top_behind(&mut self) -> Option<&mut Behind> {
        self.behinds.last_mut()
    }

    #[inline]
    pub(crate) fn pop(&mut self) {
        let Some(item) = self.items.pop() else {
            return;
        };
        let payload = match Payload::of(item.state) {
            Payload::None => 0,
            Payload::Star => {
                self.stars.pop();
                size_of::<Star>()
            }
            Payload::Behind => {
                self.behinds.pop();
                BEHIND_BYTES
            }
        };
        self.logical_bytes -= size_of::<RegItem>() + payload;
    }
}

thread_local! {
    static REG_STACK: core::cell::RefCell<RegStack> =
        const { core::cell::RefCell::new(RegStack::new()) };
}

/// Runs `f` on the emptied backtracking stack, keeping its buffers for the next match.
#[inline]
pub(crate) fn with_regstack<R>(f: impl FnOnce(&mut RegStack) -> R) -> R {
    let mut stack = REG_STACK.with(core::cell::RefCell::take);
    stack.reset();
    let result = f(&mut stack);
    REG_STACK.with(|s| s.replace(stack));
    result
}

#[inline]
pub(crate) fn regstack_clear() {
    REG_STACK.with(|s| s.replace(RegStack::new()));
}

#[inline]
pub(crate) fn regstack_trim() {
    REG_STACK.with(|s| s.borrow_mut().trim_if_over(64));
}
#[inline(always)]
pub(crate) fn had_endbrace_clear() {
    HAD_ENDBRACE.store(0, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn had_endbrace_set(idx: usize) {
    debug_assert!(idx < 10);
    if idx < 10 {
        HAD_ENDBRACE.fetch_or(1u16 << idx, Ordering::Relaxed);
    }
}
#[inline(always)]
pub(crate) fn had_endbrace_has(idx: usize) -> bool {
    idx < 10 && (HAD_ENDBRACE.load(Ordering::Relaxed) & (1u16 << idx)) != 0
}
#[inline(always)]
pub(crate) fn class_tab_at(b: u8) -> i16 {
    CLASS_TAB[b as usize]
}
#[inline(always)]
pub(crate) fn class_tab_has(c: i32, flag: i16) -> bool {
    (0..256).contains(&c) && CLASS_TAB[c as usize] & flag != 0
}
/// Safe Rust storage for `\z(...\)` external submatch capture slots (replaces 4 `SyncCell<[T; 10]>` globals).
struct ZSubmatches {
    start_pos: [Pos; 10],
    end_pos: [Pos; 10],
}

impl ZSubmatches {
    const fn new() -> Self {
        Self {
            start_pos: [Pos { line: 0, col: 0 }; 10],
            end_pos: [Pos { line: 0, col: 0 }; 10],
        }
    }

    fn clear(&mut self) {
        self.start_pos.fill(Pos::UNSET);
        self.end_pos.fill(Pos::UNSET);
    }

    #[inline]
    fn get_pos(&self, end: bool, idx: usize) -> Pos {
        if end {
            self.end_pos[idx]
        } else {
            self.start_pos[idx]
        }
    }

    #[inline]
    fn set_pos(&mut self, end: bool, idx: usize, pos: Pos) {
        if end {
            self.end_pos[idx] = pos;
        } else {
            self.start_pos[idx] = pos;
        }
    }

    #[inline]
    fn swap_pos(&mut self, end: bool, idx: usize, pos: Pos) -> Pos {
        let slot = if end {
            &mut self.end_pos[idx]
        } else {
            &mut self.start_pos[idx]
        };
        core::mem::replace(slot, pos)
    }
}
thread_local! {
    static Z_SUBMATCHES: core::cell::RefCell<ZSubmatches> =
        const { core::cell::RefCell::new(ZSubmatches::new()) };
}

#[inline]
pub(crate) fn zsub_clear() {
    Z_SUBMATCHES.with(|z| z.borrow_mut().clear());
}

#[inline]
pub(crate) fn zsub_get_pos(end: bool, idx: usize) -> Pos {
    Z_SUBMATCHES.with(|z| z.borrow().get_pos(end, idx))
}

#[inline]
pub(crate) fn zsub_set_pos(end: bool, idx: usize, pos: Pos) {
    Z_SUBMATCHES.with(|z| z.borrow_mut().set_pos(end, idx, pos));
}

#[inline]
pub(crate) fn zsub_swap_pos(end: bool, idx: usize, pos: Pos) -> Pos {
    Z_SUBMATCHES.with(|z| z.borrow_mut().swap_pos(end, idx, pos))
}

struct LineCopyBuffer {
    buf: Vec<u8>,
}

impl LineCopyBuffer {
    const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    fn is_current_ptr(&self, ptr: *const u8) -> bool {
        !self.buf.is_empty() && core::ptr::eq(self.buf.as_ptr(), ptr)
    }

    fn copy_nul_terminated(&mut self, src: &[u8]) -> *mut u8 {
        if self.buf.capacity() <= src.len() {
            self.buf = Vec::with_capacity(src.len() + 50);
        }
        self.buf.clear();
        self.buf.extend_from_slice(src);
        self.buf.push(0);
        self.buf.as_mut_ptr()
    }

    fn trim_if_large(&mut self) {
        if self.buf.capacity() > 400 {
            self.buf = Vec::new();
        }
    }

    fn clear(&mut self) {
        self.buf = Vec::new();
    }
}

static LINE_COPY_BUF: std::sync::Mutex<LineCopyBuffer> =
    std::sync::Mutex::new(LineCopyBuffer::new());

pub(crate) fn trim_line_copy_buf() {
    LINE_COPY_BUF
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .trim_if_large();
}

pub(crate) fn clear_line_copy_buf() {
    LINE_COPY_BUF
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

static PREVIOUS_SUBSTITUTION: std::sync::Mutex<Option<Vec<u8>>> = std::sync::Mutex::new(None);

pub(crate) fn with_previous_sub<R>(f: impl FnOnce(Option<&[u8]>) -> R) -> R {
    let guard = PREVIOUS_SUBSTITUTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    f(guard.as_deref())
}

pub(crate) fn set_previous_sub(bytes: &[u8]) {
    let mut guard = PREVIOUS_SUBSTITUTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = if bytes.is_empty() {
        None
    } else {
        Some(bytes.to_vec())
    };
}

pub(crate) fn clear_previous_sub() {
    let mut guard = PREVIOUS_SUBSTITUTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = None;
}

#[inline(always)]
pub fn meta_flags() -> *const u8 {
    META_FLAGS.as_ptr()
}
#[inline(always)]
fn advance_breakcheck_atomic() -> bool {
    let next = step(&REOVIM_BREAKCHECK_COUNT, 1);
    if next >= 10_000 {
        REOVIM_BREAKCHECK_COUNT.store(0, Ordering::Relaxed);
        true
    } else {
        false
    }
}
#[inline(always)]
pub(crate) fn end_position_get() -> Option<Pos> {
    END_POSITION.get()
}
#[inline(always)]
pub(crate) fn end_position_set(end: Option<Pos>) {
    END_POSITION.set(end);
}
/// Sets the `\z(...\)` groups that `\z1`..`\z9` match against.
pub fn set_ext_in(groups: Option<Rc<ExtMatch>>) {
    RE_EXTMATCH_IN.with(|slot| *slot.borrow_mut() = groups);
}
/// Takes the `\z(...\)` groups the last syntax match captured.
pub fn take_ext_out() -> Option<Rc<ExtMatch>> {
    RE_EXTMATCH_OUT.with(|slot| slot.borrow_mut().take())
}
fn set_ext_out(groups: Option<Rc<ExtMatch>>) {
    RE_EXTMATCH_OUT.with(|slot| *slot.borrow_mut() = groups);
}
/// The groups set by [`set_ext_in`], for `\z1`..`\z9`.
fn ext_in() -> Option<Rc<ExtMatch>> {
    RE_EXTMATCH_IN.with(|slot| slot.borrow().clone())
}
#[inline(always)]
pub(crate) fn matched_get() -> i32 {
    REOVIM_NFA_MATCH.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn matched_set(v: i32) {
    REOVIM_NFA_MATCH.store(v, Ordering::Relaxed);
}

#[inline(always)]
pub(crate) fn compiler_engine_get() -> i32 {
    REGEXP_ENGINE.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn compiler_engine_set(v: i32) {
    REGEXP_ENGINE.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn extmatch_flags_get() -> i32 {
    REG_DO_EXTMATCH.with(core::cell::Cell::get)
}
#[inline(always)]
pub fn extmatch_flags_set(v: i32) {
    REG_DO_EXTMATCH.with(|c| c.set(v));
}
#[inline(always)]
pub(crate) fn can_submatch_get() -> bool {
    CAN_F_SUBMATCH.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn can_submatch_set(v: bool) {
    CAN_F_SUBMATCH.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn nfa_flags_get() -> i32 {
    NFA_RE_FLAGS.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn nfa_flags_set(v: i32) {
    NFA_RE_FLAGS.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn sub_nesting_get() -> i32 {
    REOVIM_SUB_NESTING.load(Ordering::Relaxed)
}
/// RAII guard incrementing `REOVIM_SUB_NESTING` on entry and decrementing on drop.
pub(crate) struct SubNestingGuard;
impl SubNestingGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        REOVIM_SUB_NESTING.fetch_add(1, Ordering::Relaxed);
        Self
    }
}
impl Drop for SubNestingGuard {
    #[inline]
    fn drop(&mut self) {
        REOVIM_SUB_NESTING.fetch_sub(1, Ordering::Relaxed);
    }
}
/// Takes the buffer whose lines `submatch()` gives, which a pattern that is compiled sets, and puts
/// it back on drop.
pub(crate) struct SubmatchBufferGuard(Option<BufferRef>);
impl SubmatchBufferGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        Self(SUBMATCH_BUFFER.get())
    }
}
impl Drop for SubmatchBufferGuard {
    #[inline]
    fn drop(&mut self) {
        SUBMATCH_BUFFER.set(self.0);
    }
}
/// The line where the last match in the lines of a buffer, or the last replacement in them, started.
/// It is a number only: `\%'m` compares the line of the mark with it in a text that is no buffer line,
/// as in nvim, where `rex.reg_firstlnum` stays from that match.
struct LastFirstLine {
    line: Cell<i32>,
    /// A replacement is made. What is matched then does not change the line for what comes next.
    replacing: Cell<bool>,
}
thread_local! {
    static LAST_FIRST_LINE: LastFirstLine = const {
        LastFirstLine { line: Cell::new(0), replacing: Cell::new(false) }
    };
}
impl LastFirstLine {
    fn get() -> i32 {
        LAST_FIRST_LINE.with(|last| last.line.get())
    }
    #[inline]
    fn matched_from(line: i32) {
        LAST_FIRST_LINE.with(|last| {
            if !last.replacing.get() {
                last.line.set(line);
            }
        });
    }
}
/// A replacement, for a match in lines from `line` on. Drop ends it.
pub(crate) struct Replacing {
    /// The line before, where another replacement goes on after this one.
    outer: Option<i32>,
}
impl Replacing {
    pub(crate) fn enter(line: Option<i32>) -> Self {
        LAST_FIRST_LINE.with(|last| {
            let outer = last.replacing.replace(true).then(|| last.line.get());
            if let Some(line) = line {
                last.line.set(line);
            }
            Self { outer }
        })
    }
}
impl Drop for Replacing {
    fn drop(&mut self) {
        LAST_FIRST_LINE.with(|last| match self.outer {
            Some(line) => last.line.set(line),
            None => last.replacing.set(false),
        });
    }
}
/// Makes the current buffer the one whose lines `submatch()` gives.
#[inline]
pub(crate) fn submatch_in_current_buffer() {
    SUBMATCH_BUFFER.set(reovim_base::live_state::current_buffer().map(LiveBuffer::raw));
}
/// RAII guard that snapshots the active `SubMatch` state on nested substitute
/// evaluation entry and restores both `CAN_F_SUBMATCH` and `RSM` on drop.
pub(crate) struct SubMatchGuard {
    saved: Option<SubMatch>,
}
impl SubMatchGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        let saved = can_submatch_get().then(rsm_get);
        can_submatch_set(true);
        Self { saved }
    }
}
impl Drop for SubMatchGuard {
    #[inline]
    fn drop(&mut self) {
        if let Some(prev) = self.saved {
            rsm_set(prev);
            can_submatch_set(true);
        } else {
            can_submatch_set(false);
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct BackPosition {
    pub scan: *mut u8,
    pub saved: Saved,
}

/// Safe Rust backtracking loop-detection stack (replaces `BACKPOS: SyncCell<GArray>`).
struct BackposStack {
    entries: Vec<BackPosition>,
}

impl BackposStack {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    #[inline]
    fn reset(&mut self) {
        self.entries.clear();
    }

    #[inline]
    fn clear(&mut self) {
        self.entries = Vec::new();
    }

    #[inline]
    fn trim_if_over(&mut self, max_cap: usize) {
        if self.entries.capacity() > max_cap {
            self.entries = Vec::new();
        }
    }

    #[inline]
    fn len(&self) -> i32 {
        self.entries.len() as i32
    }

    #[inline]
    fn truncate(&mut self, len: i32) {
        self.entries.truncate(len.max(0) as usize);
    }

    #[inline]
    fn find_saved(&self, scan: *mut u8) -> Option<(usize, Saved)> {
        self.entries
            .iter()
            .position(|e| e.scan == scan)
            .map(|idx| (idx, self.entries[idx].saved))
    }

    #[inline]
    fn set_or_push(&mut self, idx: Option<usize>, scan: *mut u8, saved: Saved) {
        if let Some(i) = idx {
            self.entries[i].saved = saved;
        } else {
            self.entries.push(BackPosition { scan, saved });
        }
    }
}

thread_local! {
    static BACKPOS_STACK: core::cell::RefCell<BackposStack> =
        const { core::cell::RefCell::new(BackposStack::new()) };
    /// Where a look-behind has to end.
    static END_POSITION: core::cell::Cell<Option<Pos>> = const { core::cell::Cell::new(None) };
    static BEHIND_POS_CELL: core::cell::Cell<Saved> =
        const { core::cell::Cell::new(Saved::zeroed()) };
}

#[inline]
pub(crate) fn backpos_reset() {
    BACKPOS_STACK.with(|s| s.borrow_mut().reset());
}

#[inline]
pub(crate) fn backpos_clear() {
    BACKPOS_STACK.with(|s| s.borrow_mut().clear());
}

#[inline]
pub(crate) fn backpos_trim() {
    BACKPOS_STACK.with(|s| s.borrow_mut().trim_if_over(64));
}

#[inline]
pub(crate) fn backpos_len() -> i32 {
    BACKPOS_STACK.with(|s| s.borrow().len())
}

#[inline]
pub(crate) fn backpos_truncate(len: i32) {
    BACKPOS_STACK.with(|s| s.borrow_mut().truncate(len));
}

#[inline]
pub(crate) fn backpos_find_saved(scan: *mut u8) -> Option<(usize, Saved)> {
    BACKPOS_STACK.with(|s| s.borrow().find_saved(scan))
}

#[inline]
pub(crate) fn backpos_set_or_push(idx: Option<usize>, scan: *mut u8, saved: Saved) {
    BACKPOS_STACK.with(|s| s.borrow_mut().set_or_push(idx, scan, saved));
}
#[inline(always)]
pub(crate) fn one_exactly_get() -> i32 {
    ONE_EXACTLY.load(Ordering::Relaxed)
}
/// Runs `f` (one `\%[]` item) with "exactly one item" parsing on, and restores the previous
/// value on every exit path, including `?` error returns and unwinding.
pub(crate) fn with_one_exactly<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(i32);
    impl Drop for Restore {
        fn drop(&mut self) {
            ONE_EXACTLY.store(self.0, Ordering::Relaxed);
        }
    }
    let _restore = Restore(ONE_EXACTLY.swap(1, Ordering::Relaxed));
    f()
}
/// Bounds-checked atomic storage for the 10 complex brace quantifier slots (`\{n,m\}`).
pub(crate) struct ComplexBraceSlots {
    min: [AtomicI64; 10],
    max: [AtomicI64; 10],
    count: [AtomicI32; 10],
}

impl ComplexBraceSlots {
    const fn new() -> Self {
        Self {
            min: [const { AtomicI64::new(0) }; 10],
            max: [const { AtomicI64::new(0) }; 10],
            count: [const { AtomicI32::new(0) }; 10],
        }
    }

    #[inline]
    pub(crate) fn init(&self, slot: usize, min: i64, max: i64) {
        self.min[slot].store(min, Ordering::Relaxed);
        self.max[slot].store(max, Ordering::Relaxed);
        self.count[slot].store(0, Ordering::Relaxed);
    }

    #[inline]
    pub(crate) fn inc_and_bounds(&self, slot: usize) -> (i64, i64, i64) {
        let count = i64::from(step(&self.count[slot], 1));
        let min = self.min[slot].load(Ordering::Relaxed);
        let max = self.max[slot].load(Ordering::Relaxed);
        (count, min, max)
    }

    #[inline]
    pub(crate) fn dec(&self, slot: usize) {
        step(&self.count[slot], -1);
    }
}

pub(crate) static COMPLEX_BRACES: ComplexBraceSlots = ComplexBraceSlots::new();
#[inline(always)]
pub(crate) fn brace_simple_min_get() -> i64 {
    BL_MINVAL.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn brace_simple_min_set(v: i64) {
    BL_MINVAL.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) fn brace_simple_max_get() -> i64 {
    BL_MAXVAL.load(Ordering::Relaxed)
}
#[inline(always)]
pub(crate) fn brace_simple_max_set(v: i64) {
    BL_MAXVAL.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub(crate) const fn window_cursor() -> usize {
    WINDOW_CURSOR
}
#[inline(always)]
pub(crate) const fn window_buffer() -> usize {
    WINDOW_BUFFER
}
#[inline(always)]
pub(crate) fn behind_pos_get() -> Saved {
    BEHIND_POS_CELL.with(core::cell::Cell::get)
}
#[inline(always)]
pub(crate) fn behind_pos_set(v: Saved) {
    BEHIND_POS_CELL.with(|c| c.set(v));
}

macro_rules! kernel { ($(#[$attr:meta])* $name:ident, ($($a:ident:$t:ty),*) -> $ret:ty, $body:block) => {
 $(#[$attr])*
 #[allow(non_snake_case,unused_variables,unused_unsafe)]
 unsafe fn $name($($a:$t),*) -> $ret {
  // SAFETY: Caller upholds the regex host/engine pointer invariants for this kernel.
  unsafe {$body}
 }
}; }
macro_rules! safe_kernel { ($(#[$attr:meta])* $name:ident, ($($a:ident:$t:ty),*) -> $ret:ty, $body:block) => {
 $(#[$attr])*
 fn $name($($a:$t),*) -> $ret {
  // SAFETY: Caller upholds the editor-thread regex host/state invariants for this kernel.
  unsafe {$body}
 }
}; }
#[cfg(test)]
#[inline]
fn advance_breakcheck(count: &mut i32) -> bool {
    *count += 1;
    if *count >= 10_000 {
        *count = 0;
        true
    } else {
        false
    }
}

#[inline]
fn reg_breakcheck(rex: &Rex<'_>) {
    if !rex.nobreak && advance_breakcheck_atomic() {
        poll_breakcheck();
    }
}
#[inline]
fn legacy_composing(c: i32) -> bool {
    // SAFETY: The pinned utf8proc Mn/Me categories begin at U+0300; pure codepoint lookup.
    c >= 0x300 && iscomposing(c)
}
/// Returns the byte length of the first grapheme cluster in `bytes` (stopping at NUL or slice end).
#[inline]
fn cluster_slice(bytes: &[u8], arabic: bool) -> usize {
    if bytes.len() >= 2 && (1..128).contains(&bytes[0]) && bytes[1] < 128 {
        return 1;
    }
    grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
}
/// Returns the byte length of the grapheme cluster at NUL-terminated UTF-8 pointer `p`.
/// # Safety
/// Caller guarantees `p` points to NUL-terminated UTF-8 text.
#[inline]
pub unsafe fn cluster(p: *const u8) -> usize {
    // SAFETY: Caller guarantees `p` points to NUL-terminated UTF-8 text (so `*p.add(1)` is valid when `*p != 0`).
    unsafe {
        // A non-NUL ASCII byte followed by ASCII/NUL has no combining suffix.
        if (1..128).contains(&*p) && *p.add(1) < 128 {
            return 1;
        }
        grapheme::reovim_cluster_len(p, 0, false, arabic_enabled()) as usize
    }
}
#[inline]
fn arabic_enabled() -> bool {
    reovim_base::live_state::arabic_shaping()
}
#[inline]
fn compose_slice(first: &[u8], second: &[u8], state: &mut i32, arabic: bool) -> bool {
    second.first().copied().unwrap_or(0) >= 128
        && grapheme::composes_with(
            utf8::decode_with_length_slice(first).1,
            utf8::decode_with_length_slice(second).1,
            state,
            arabic,
            |a, b, st| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(st)),
        )
}
#[inline]
fn compose(first: *const u8, second: *const u8, state: &mut i32) -> bool {
    // SAFETY: Caller supplies valid UTF-8 pointers.
    unsafe { grapheme::reovim_composinglike(first, second, state, arabic_enabled()) }
}
#[inline]
fn char_bytes(c: i32) -> usize {
    if c < 0x80 {
        1
    } else if c < 0x800 {
        2
    } else if c < 0x10000 {
        3
    } else if c < 0x200000 {
        4
    } else if c < 0x4000000 {
        5
    } else {
        6
    }
}
#[inline]
fn duplicate(s: &[u8]) -> *mut u8 {
    let n = s.len();
    // SAFETY: `alloc(n + 1)` returns a live allocation for `n + 1` bytes; `s` is valid for `n` bytes.
    unsafe {
        let p = alloc(n + 1).cast::<u8>();
        ptr::copy_nonoverlapping(s.as_ptr(), p, n);
        *p.add(n) = 0;
        p
    }
}
/// Pure Safe Rust C `strncmp(a, b, n)` on NUL-trimmed byte slices (`-1` / `0` / `1`).
pub fn cstr_strncmp_bytes(a: &[u8], b: &[u8], n: usize) -> i32 {
    let left = &a[..a.len().min(n)];
    let right = &b[..b.len().min(n)];
    match left.cmp(right) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// Pure Safe Rust predicate for single-byte non-NUL ASCII codepoints (`1..=127`).
/// `128` (`U+0080`) is a 2-byte UTF-8 sequence (`0xC2 0x80`) and must never take the single-byte
/// `memchr` fast path.
#[inline]
pub const fn is_single_byte_ascii_codepoint(c: i32) -> bool {
    c > 0 && c < 128
}

#[inline]
fn find_char_in_slice(slice: &[u8], c: i32) -> Option<usize> {
    if c <= 0 {
        return None;
    }
    if is_single_byte_ascii_codepoint(c) {
        return memchr::memchr(c as u8, slice);
    }
    let mut encoded = [0u8; 7];
    let n = unicode::char2bytes_slice(c, &mut encoded);
    memchr::memmem::find(slice, &encoded[..n])
}

#[inline(always)]
#[allow(non_snake_case)]
fn no_Magic(x: i32) -> i32 {
    if x < 0 { x + 256 } else { x }
}
#[inline(always)]
#[allow(non_snake_case)]
fn toggle_Magic(x: i32) -> i32 {
    if x < 0 { x + 256 } else { x - 256 }
}
#[inline(always)]
fn re_multi_type(c: i32) -> i32 {
    match c + 256 {
        64 | 61 | 63 => 1,
        42 | 43 | 123 => 2,
        _ => 0,
    }
}
#[inline(always)]
fn backslash_trans(c: i32) -> i32 {
    match c {
        114 => 13,
        116 => 9,
        101 => 27,
        98 => 8,
        _ => c,
    }
}
/// Pure Safe Rust parser for Vim POSIX/extended character classes (`[:alnum:]`, `[:ident:]`, etc.).
/// Returns `(class_id, consumed_len)` starting at `[` (e.g. `b"[:digit:]"` -> `Some((4, 9))`).
pub fn parse_posix_char_class(input: &[u8]) -> Option<(i32, usize)> {
    const CLASSES: &[(&[u8], i32)] = &[
        (b"alnum:]", 0),
        (b"alpha:]", 1),
        (b"backspace:]", 14),
        (b"blank:]", 2),
        (b"cntrl:]", 3),
        (b"digit:]", 4),
        (b"escape:]", 15),
        (b"fname:]", 18),
        (b"graph:]", 5),
        (b"ident:]", 16),
        (b"keyword:]", 17),
        (b"lower:]", 6),
        (b"print:]", 7),
        (b"punct:]", 8),
        (b"return:]", 13),
        (b"space:]", 9),
        (b"tab:]", 12),
        (b"upper:]", 10),
        (b"xdigit:]", 11),
    ];
    if input.get(1) != Some(&b':') {
        return None;
    }
    let rest = &input[2..];
    for &(name, id) in CLASSES {
        if rest.starts_with(name) {
            return Some((id, name.len() + 2));
        }
    }
    None
}
pub(crate) fn regparse_char_class() -> i32 {
    regparse_with_tail(parse_posix_char_class).map_or(99, |(id, consumed)| {
        regparse_advance(consumed);
        id
    })
}
const fn build_class_tab() -> [i16; 256] {
    let mut tab = [0i16; 256];
    let mut i = 0;
    while i < 256 {
        tab[i] = match i {
            48..=55 => 15,
            56..=57 => 11,
            97..=102 => 122,
            103..=122 => 120,
            65..=70 => 186,
            71..=90 => 184,
            95 => 24,
            _ => 0,
        };
        i += 1;
    }
    tab[32] |= 256;
    tab[9] |= 256;
    tab
}
fn parse_equi_class(bytes: &[u8], arabic: bool) -> Option<(i32, usize)> {
    if bytes.len() >= 3 && bytes[1] == b'=' && bytes[2] != 0 {
        let n = cluster_slice(&bytes[2..], arabic);
        if bytes.get(n + 2) == Some(&b'=') && bytes.get(n + 3) == Some(&b']') {
            let ch = utf8::decode_with_length_slice(&bytes[2..]).1;
            return Some((ch, n + 4));
        }
    }
    None
}
fn parse_coll_element(bytes: &[u8], arabic: bool) -> Option<(i32, usize)> {
    if !bytes.is_empty() && bytes.get(1) == Some(&b'.') && bytes.get(2).copied().unwrap_or(0) != 0 {
        let n = cluster_slice(&bytes[2..], arabic);
        if bytes.get(n + 2) == Some(&b'.') && bytes.get(n + 3) == Some(&b']') {
            let ch = utf8::decode_with_length_slice(&bytes[2..]).1;
            return Some((ch, n + 4));
        }
    }
    None
}
pub(crate) fn regparse_equi_class() -> i32 {
    let arabic = arabic_enabled();
    regparse_with_tail(|tail| parse_equi_class(tail, arabic)).map_or(0, |(ch, consumed)| {
        regparse_advance(consumed);
        ch
    })
}
pub(crate) fn regparse_coll_element() -> i32 {
    let arabic = arabic_enabled();
    regparse_with_tail(|tail| parse_coll_element(tail, arabic)).map_or(0, |(ch, consumed)| {
        regparse_advance(consumed);
        ch
    })
}
pub(crate) fn skip_anyof_slice(bytes: &[u8], cpo_lit: bool, arabic: bool) -> usize {
    let mut i = 0usize;
    if bytes.get(i) == Some(&b'^') {
        i += 1;
    }
    if matches!(bytes.get(i).copied(), Some(b']' | b'-')) {
        i += 1;
    }
    while i < bytes.len() && bytes[i] != 0 && bytes[i] != b']' {
        let n = cluster_slice(&bytes[i..], arabic);
        if n > 1 {
            i += n;
        } else if bytes[i] == b'-' {
            i += 1;
            if i < bytes.len() && bytes[i] != 0 && bytes[i] != b']' {
                i += cluster_slice(&bytes[i..], arabic);
            }
        } else if bytes[i] == b'\\'
            && let Some(&next) = bytes.get(i + 1)
            && (b"]^-n\\".contains(&next) || (!cpo_lit && b"nrtebdoxuU".contains(&next)))
        {
            i += 2;
        } else if bytes[i] == b'[' {
            if let Some((_, adv)) = parse_posix_char_class(&bytes[i..]) {
                i += adv;
            } else if let Some((_, adv)) = parse_equi_class(&bytes[i..], arabic) {
                i += adv;
            } else if let Some((_, adv)) = parse_coll_element(&bytes[i..], arabic) {
                i += adv;
            } else if i < bytes.len() && bytes[i] != 0 {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    i
}
/// A pattern at the start of a longer text.
#[derive(Debug, PartialEq, Eq)]
pub struct PatternSpan<'a> {
    /// The pattern. When '?' is the delimiter, a "\?" in the text is "?" here.
    pub pattern: Cow<'a, [u8]>,
    /// Where the delimiter is in the text, or the text's length without one.
    pub end: usize,
    /// How special characters are at the end of the pattern: 1 (`\V`) to 4 (`\v`).
    pub magic: i32,
}

/// Finds the end of the pattern that `text` starts with: the first `delimiter` that is not escaped
/// and not in a `[]` collection.
pub fn split_pattern(text: &[u8], delimiter: u8, magic: bool) -> PatternSpan<'_> {
    cpo();
    let byte = |at: usize| text.get(at).copied().unwrap_or(0);
    let mut mode = if magic { 3 } else { 2 };
    let mut at = 0;
    // The pattern up to `copied`, once an escaped delimiter was shortened.
    let mut shortened = Vec::new();
    let mut copied = 0;
    while at < text.len() && text[at] != delimiter {
        let next = byte(at + 1);
        if (text[at] == b'[' && mode >= 3) || (text[at] == b'\\' && next == b'[' && mode <= 2) {
            at += 1 + skip_anyof_slice(&text[at + 1..], reg_cpo_lit_get() != 0, arabic_enabled());
            if at >= text.len() {
                break;
            }
        } else if text[at] == b'\\' && next != 0 {
            if delimiter == b'?' && next == b'?' {
                shortened.extend_from_slice(&text[copied..at]);
                copied = at + 1;
            }
            at += 1;
            match next {
                b'v' => mode = 4,
                b'V' => mode = 1,
                _ => {}
            }
        }
        at += cluster_slice(&text[at..], arabic_enabled());
    }
    let end = at.min(text.len());
    let pattern = if copied == 0 {
        Cow::Borrowed(&text[..end])
    } else {
        shortened.extend_from_slice(&text[copied..end]);
        Cow::Owned(shortened)
    };
    PatternSpan {
        pattern,
        end,
        magic: mode,
    }
}

#[cfg(test)]
mod split_pattern_tests {
    use super::*;

    fn split(text: &[u8], delimiter: u8) -> (Vec<u8>, usize) {
        let span = split_pattern(text, delimiter, true);
        (span.pattern.into_owned(), span.end)
    }

    #[test]
    fn ends_at_the_first_bare_delimiter() {
        assert_eq!(split(b"a/b", b'/'), (b"a".to_vec(), 1));
        assert_eq!(split(b"a\\/b/c", b'/'), (b"a\\/b".to_vec(), 4));
        assert_eq!(split(b"a[/]b/c", b'/'), (b"a[/]b".to_vec(), 5));
        assert_eq!(split(b"abc", b'/'), (b"abc".to_vec(), 3));
        assert_eq!(split(b"a\\", b'/'), (b"a\\".to_vec(), 2));
        assert_eq!(split(b"", b'/'), (Vec::new(), 0));
    }

    #[test]
    fn an_escaped_question_mark_loses_its_backslash() {
        assert_eq!(split(b"a\\?b\\?c?p", b'?'), (b"a?b?c".to_vec(), 7));
        assert_eq!(split(b"\\?", b'?'), (b"?".to_vec(), 2));
        assert_eq!(split(b"a\\?b/c", b'/'), (b"a\\?b".to_vec(), 4));
    }

    #[test]
    fn reports_the_magic_in_effect_at_the_end() {
        assert_eq!(split_pattern(b"a\\v[/]b/", b'/', true).end, 7);
        assert_eq!(split_pattern(b"a\\v", b'/', true).magic, 4);
        assert_eq!(
            split_pattern(b"\\V[/", b'/', true),
            PatternSpan {
                pattern: Cow::Borrowed(b"\\V["),
                end: 3,
                magic: 1,
            }
        );
        assert_eq!(split_pattern(b"[/", b'/', false).end, 1);
    }
}

pub(crate) fn initchr(s: &[u8]) {
    regparse_init(s);
    PARSER_CURSOR.reset();
}
#[inline]
pub(crate) fn save_parse_state() -> ParseState {
    PARSER_CURSOR.snapshot(regparse_pos(), regnpar_get())
}
#[inline]
pub(crate) fn restore_parse_state(state: &ParseState) {
    regparse_set_pos(state.parse_pos);
    PARSER_CURSOR.restore(state);
    regnpar_set(state.groups);
}
fn skipchr() {
    let n = regparse_with_tail(|tail| {
        let mut n = usize::from(tail.first() == Some(&b'\\'));
        if tail.get(n).copied().unwrap_or(0) != 0 {
            n += utf8::byte_length_slice(&tail[n..]).min(tail.len() - n);
        }
        n
    });
    regparse_advance(n);
    PARSER_CURSOR.advance(n as i32);
}
fn skipchr_keepstart() {
    let (a, b, c) = (
        PARSER_CURSOR.prev_at_start(),
        PARSER_CURSOR.prevchr(),
        PARSER_CURSOR.prevprevchr(),
    );
    skipchr();
    PARSER_CURSOR.set_at_start(a);
    PARSER_CURSOR.set_prevchr(b);
    PARSER_CURSOR.set_prevprevchr(c);
}
fn getchr() -> i32 {
    let c = peekchr();
    skipchr();
    c
}
fn ungetchr() {
    let back = PARSER_CURSOR.unget();
    regparse_back(back);
}
#[inline]
fn hex(c: u8) -> i64 {
    match c {
        b'0'..=b'9' => i64::from(c - b'0'),
        b'a'..=b'f' => i64::from(c - b'a' + 10),
        b'A'..=b'F' => i64::from(c - b'A' + 10),
        _ => -1,
    }
}
fn gethexchrs(max: i32) -> i64 {
    let mut n = 0i64;
    let mut used = 0;
    for _ in 0..max {
        let c = hex(regparse_peek());
        if c < 0 {
            break;
        }
        n = n.wrapping_shl(4) | c;
        regparse_advance(1);
        used += 1;
    }
    if used == 0 { -1 } else { n }
}
fn getdecchrs() -> i64 {
    let mut n = 0i64;
    let mut used = false;
    loop {
        let b = regparse_peek();
        if !b.is_ascii_digit() {
            break;
        }
        n = n.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
        regparse_advance(1);
        PARSER_CURSOR.set_curchr(-1);
        used = true;
    }
    if used { n } else { -1 }
}
fn getoctchrs() -> i64 {
    let mut n = 0i64;
    let mut used = false;
    for _ in 0..3 {
        let c = regparse_peek();
        if n >= 32 || !(b'0'..=b'7').contains(&c) {
            break;
        }
        n = n.wrapping_shl(3) | i64::from(c - b'0');
        regparse_advance(1);
        used = true;
    }
    if used { n } else { -1 }
}
fn read_limits(min: &mut i32, max: &mut i32) -> i32 {
    let reverse = regparse_peek() == b'-';
    if reverse {
        regparse_advance(1);
    }
    let first_is_digit = regparse_peek().is_ascii_digit();
    *min = regparse_getdigits(false, 0);
    if regparse_peek() == b',' {
        regparse_advance(1);
        *max = if regparse_peek().is_ascii_digit() {
            regparse_getdigits(false, 32767 << 16)
        } else {
            32767 << 16
        }
    } else {
        *max = if first_is_digit { *min } else { 32767 << 16 }
    }
    if regparse_peek() == b'\\' {
        regparse_advance(1);
    }
    if regparse_peek() != b'}' {
        crate::spell_affix::semsg_fmt(
            b"E554: Syntax error in %s{...}",
            &[crate::spell_affix::FormatArg::Bytes(
                if reg_magic_get() == 4 { b"" } else { b"\\" },
            )],
        );
        rc_did_emsg_set(true);
        return 0;
    }
    if (!reverse && *min > *max) || (reverse && *min < *max) {
        core::mem::swap(min, max);
    }
    skipchr();
    1
}
/// Line `n` of the match, null before the start of the buffer.
#[inline]
fn line(rex: &Rex<'_>, n: i32) -> *mut u8 {
    if rex.first + n < 1 {
        return ptr::null_mut();
    }
    if n > rex.maxline {
        return c"".as_ptr().cast_mut().cast();
    }
    // SAFETY: the buffer of the match is live.
    unsafe { get_line(rex.buffer_ptr(), rex.first + n) }
}
#[inline]
fn line_len(rex: &Rex<'_>, n: i32) -> i32 {
    match rex.buf {
        Some(buf) if rex.first + n >= 1 && n <= rex.maxline => {
            with_buffer_line(buf, rex.first + n, |line| line.len() as i32)
        }
        _ => 0,
    }
}
/// Line `n` of the text that is matched, which is the only one in a string.
fn matched_line(rex: &Rex<'_>, n: i32) -> *mut u8 {
    if rex.multi { line(rex, n) } else { rex.line }
}
fn reg_prev_class(rex: &Rex<'_>) -> i32 {
    if rex.input <= rex.line {
        return -1;
    }
    // SAFETY: the byte before the input is in the line of the match.
    unsafe {
        let p = rex.input.sub(1);
        reovim_regex_class(
            p.sub(reovim_regex_head_off(rex.line, p) as usize),
            rex.buffer_ptr(),
        )
    }
}
fn cleanup_subexpr(rex: &mut Rex<'_>) {
    if rex.clear != 0 {
        *rex.start = [Pos::UNSET; 10];
        *rex.end = [Pos::UNSET; 10];
        rex.clear = 0;
    }
}
fn cleanup_zsubexpr(rex: &mut Rex<'_>) {
    if rex.clear_z != 0 {
        zsub_clear();
        rex.clear_z = 0;
    }
}
fn reg_nextline(rex: &mut Rex<'_>) {
    rex.line_number += 1;
    rex.line = line(rex, rex.line_number);
    rex.input = rex.line;
    reg_breakcheck(rex);
}
safe_kernel!(match_with_backref,(rex:&mut Rex<'_>,start_line:i32,start_col:i32,end_line:i32,end_col:i32,bytes:&mut i32)->i32, {
    let mut n = start_line;
    let mut col = start_col;
    *bytes = 0;
    loop {
        let mut line_buf = LINE_COPY_BUF.lock().unwrap_or_else(|e| e.into_inner());
        if !line_buf.is_current_ptr(rex.line) {
            let len = garray::string_len(rex.line);
            let offset = rex.input.offset_from(rex.line);
            let copied = line_buf.copy_nul_terminated(core::slice::from_raw_parts(rex.line, len));
            rex.line = copied;
            rex.input = copied.offset(offset);
        }
        drop(line_buf);
        let p = line(rex, n);
        debug_assert!(!p.is_null());
        let mut len = if n == end_line {
            end_col - col
        } else {
            line_len(rex, n) - col
        };
        let p_off = p.offset(col as isize);
        if (!rex.ic && cstrncmp(rex, p_off, rex.input, &mut len) != 0)
            || (rex.ic && {
                let p_slice = core::slice::from_raw_parts(p_off, strnlen(p_off.cast(), len as usize));
                let in_slice = core::slice::from_raw_parts(
                    rex.input,
                    strnlen(rex.input.cast(), len as usize),
                );
                strnicmp(p_slice, in_slice) != 0
            })
        {
            return 5;
        }
        *bytes += len;
        if n == end_line {
            break;
        }
        if rex.line_number >= rex.maxline {
            return 5;
        }
        reg_nextline(rex);
        *bytes = 0;
        n += 1;
        col = 0;
        if reovim_base::editor_globals::got_int() {
            return 1;
        }
    }
    4
});
pub(crate) fn re_mult_next(what: &core::ffi::CStr) -> bool {
    if re_multi_type(peekchr()) == 2 {
        crate::spell_affix::semsg_fmt(
            b"E888: (NFA regexp) cannot repeat %s",
            &[crate::spell_affix::FormatArg::Bytes(what.to_bytes())],
        );
        rc_did_emsg_set(true);
        false
    } else {
        true
    }
}
#[inline]
fn mb_decompose(c: i32) -> [i32; 3] {
    if (0xfb20..=0xfb4f).contains(&c) {
        DECOMP_TABLE[(c - 0xfb20) as usize]
    } else {
        [c, 0, 0]
    }
}
kernel!(cstrncmp,(rex:&Rex<'_>,a:*mut u8,b:*mut u8,n:*mut i32)->i32, {
    let mut result;
    if !rex.ic {
        let len = *n as usize;
        result = cstr_strncmp_bytes(terminated::prefix(a, len), terminated::prefix(b, len), len)
    } else {
        let mut p = a;
        let mut left = *n;
        let mut count = 0;
        if left > 0 && *p != 0 {
            let first_width = cluster(a);
            left -= first_width as i32;
            p = p.add(first_width);
            count = 1;
            while left > 0 && *p != 0 {
                left -= first_width as i32;
                p = p.add(cluster(p));
                count += 1;
            }
        }
        p = b;
        while count > 0 && *p != 0 {
            p = p.add(cluster(p));
            count -= 1;
        }
        let bytes = text_distance(b, p);
        let a_slice = core::slice::from_raw_parts(a, strnlen(a.cast(), *n as usize));
        let b_slice = core::slice::from_raw_parts(b, strnlen(b.cast(), bytes as usize));
        result = compare(a_slice, b_slice);
        if result == 0 && bytes < *n {
            *n = bytes
        }
    }
    if result != 0 && rex.icombine {
        let mut p = a;
        let mut q = b;
        let (mut c1, mut c2) = (0, 0);
        while p.offset_from(a) < *n as isize {
            c1 = utf8::reovim_utf_ptr2char(p);
            p = p.add(cluster(p));
            c2 = utf8::reovim_utf_ptr2char(q);
            q = q.add(cluster(q));
            if c1 != c2 && (!rex.ic || fold(c1) != fold(c2)) {
                c1 = mb_decompose(c1)[0];
                c2 = mb_decompose(c2)[0];
                if c1 != c2 && (!rex.ic || fold(c1) != fold(c2)) {
                    break;
                }
            }
        }
        result = c2 - c1;
        if result == 0 {
            *n = text_distance(b, q)
        }
    }
    result
});
static CSTRCHR_IC_SCALAR_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump ignorecase scalar-byte scan count if `RVI_REGEX_IC_STATS_PATH` is set.
pub fn dump_regex_ic_stats() {
    if let Ok(path) = std::env::var("RVI_REGEX_IC_STATS_PATH")
        && !path.is_empty()
    {
        let count = CSTRCHR_IC_SCALAR_BYTES.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"scalar_bytes\":{count}}}\n"));
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn memchr_ic_non_ascii_avx2(haystack: &[u8], lower: u8) -> (usize, Option<usize>) {
    use core::arch::x86_64::{
        __m256i, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_or_si256,
        _mm256_set1_epi8,
    };
    let len = haystack.len();
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    let ptr = haystack.as_ptr();
    let mut i = 0usize;
    let v_case = _mm256_set1_epi8(0x20);
    let v_lower = _mm256_set1_epi8(lower as i8);
    while i + 32 <= len {
        // SAFETY: caller verified AVX2 support; `i + 32 <= len` guarantees 32 readable bytes.
        let v = unsafe { _mm256_loadu_si256(ptr.add(i).cast::<__m256i>()) };
        let eq = _mm256_cmpeq_epi8(_mm256_or_si256(v, v_case), v_lower);
        let mask = _mm256_movemask_epi8(_mm256_or_si256(eq, v));
        if mask != 0 {
            return (i, Some(i + (mask as u32).trailing_zeros() as usize));
        }
        i += 32;
    }
    (i, None)
}

/// Find the first byte in `haystack` matching ASCII letter `lower` (`b'a'..=b'z'`)
/// case-insensitively (`(b | 0x20) == lower`). When `stop_non_ascii` is true (needed
/// for `b'k'`/`b's'` whose Unicode case-folding has non-ASCII preimages U+212A/U+017F),
/// also stops at the first byte `>= 0x80` so the caller can decode UTF-8.
#[inline]
fn memchr_ic_ascii_letter(haystack: &[u8], lower: u8, stop_non_ascii: bool) -> Option<usize> {
    debug_assert!(lower.is_ascii_lowercase());
    if !stop_non_ascii {
        return memchr::memchr2(lower, lower ^ 0x20, haystack);
    }
    let len = haystack.len();
    #[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
    let ptr = haystack.as_ptr();
    let mut i = 0usize;

    #[cfg(target_arch = "aarch64")]
    {
        use core::arch::aarch64::{
            vceqq_u8, vcgeq_u8, vdupq_n_u8, vget_lane_u64, vld1q_u8, vmaxvq_u8, vorrq_u8,
            vreinterpret_u64_u8, vreinterpretq_u16_u8, vshrn_n_u16,
        };
        // SAFETY: NEON is mandatory on aarch64; `i + 16 <= len` guarantees 16 readable bytes.
        unsafe {
            let v_case = vdupq_n_u8(0x20);
            let v_lower = vdupq_n_u8(lower);
            let v_hi = vdupq_n_u8(0x80);
            while i + 16 <= len {
                let v = vld1q_u8(ptr.add(i));
                let eq = vorrq_u8(vceqq_u8(vorrq_u8(v, v_case), v_lower), vcgeq_u8(v, v_hi));
                if vmaxvq_u8(eq) != 0 {
                    let nibbles = vshrn_n_u16(vreinterpretq_u16_u8(eq), 4);
                    let mask = vget_lane_u64(vreinterpret_u64_u8(nibbles), 0);
                    return Some(i + (mask.trailing_zeros() as usize >> 2));
                }
                i += 16;
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    {
        if len >= 32 && std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: runtime AVX2 detection succeeded above.
            let (next_i, found) = unsafe { memchr_ic_non_ascii_avx2(haystack, lower) };
            if found.is_some() {
                return found;
            }
            i = next_i;
        }
        use core::arch::x86_64::{
            __m128i, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_or_si128,
            _mm_set1_epi8,
        };
        // SAFETY: SSE2 is mandatory on baseline x86-64; `i + 16 <= len` guarantees 16 readable bytes.
        unsafe {
            let v_case = _mm_set1_epi8(0x20);
            let v_lower = _mm_set1_epi8(lower as i8);
            while i + 16 <= len {
                let v = _mm_loadu_si128(ptr.add(i).cast::<__m128i>());
                let eq = _mm_cmpeq_epi8(_mm_or_si128(v, v_case), v_lower);
                let mask = _mm_movemask_epi8(_mm_or_si128(eq, v));
                if mask != 0 {
                    return Some(i + (mask as u32).trailing_zeros() as usize);
                }
                i += 16;
            }
        }
    }

    // Portable 8-byte SWAR loop (handles non-SIMD targets and 8..15-byte SIMD tails).
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const CASE: u64 = 0x2020_2020_2020_2020;
    let target = LO * u64::from(lower);
    while i + 8 <= len {
        let Ok(chunk) = haystack[i..i + 8].try_into() else {
            unreachable!();
        };
        let word = u64::from_ne_bytes(chunk);
        let diff = (word | CASE) ^ target;
        let hit = (diff.wrapping_sub(LO) & !diff & HI) | (word & HI);
        if hit != 0 {
            #[cfg(target_endian = "little")]
            let lane = (hit.trailing_zeros() >> 3) as usize;
            #[cfg(target_endian = "big")]
            let lane = (hit.leading_zeros() >> 3) as usize;
            return Some(i + lane);
        }
        i += 8;
    }

    while i < len {
        let b = haystack[i];
        if (b | 0x20) == lower || b >= 0x80 {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Pure Safe Rust character search in `slice` with optional Vim `ignorecase` and UTF-8 cluster handling.
fn find_char_known_len_slice(slice: &[u8], ic: bool, c: i32, arabic: bool) -> Option<usize> {
    if !ic {
        return find_char_in_slice(slice, c);
    }
    let len = slice.len();
    if (65..=90).contains(&c) || (97..=122).contains(&c) {
        let lower = (c as u8) | 0x20;
        let stop_non_ascii = matches!(lower, b'k' | b's');
        let mut pos = 0usize;
        while pos < len {
            let off = memchr_ic_ascii_letter(&slice[pos..], lower, stop_non_ascii)?;
            let idx = pos + off;
            let b = slice[idx];
            if b < 128 {
                return Some(idx);
            }
            let tail = &slice[idx..];
            let decoded = utf8::decode_with_length_slice(tail).1;
            if (decoded < 128 || decoded != i32::from(b)) && fold(decoded) == i32::from(lower) {
                return Some(idx);
            }
            pos = idx + cluster_slice(tail, arabic);
        }
        return None;
    }
    if c < 128 {
        if !is_single_byte_ascii_codepoint(c) {
            return None;
        }
        return memchr::memchr(c as u8, slice);
    }
    let lower = fold(c);
    let mut pos = 0usize;
    while pos < len {
        while pos < len && slice[pos] < 128 {
            CSTRCHR_IC_SCALAR_BYTES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let byte = i32::from(slice[pos]);
            if literal_fold(byte) == lower {
                return Some(pos);
            }
            let next_ascii = pos + 1 >= len || slice[pos + 1] < 128;
            pos += if next_ascii {
                1
            } else {
                cluster_slice(&slice[pos..], arabic)
            };
        }
        if pos >= len {
            break;
        }
        let tail = &slice[pos..];
        let decoded = utf8::decode_with_length_slice(tail).1;
        if (decoded < 128 || decoded != i32::from(slice[pos])) && fold(decoded) == lower {
            return Some(pos);
        }
        pos += cluster_slice(tail, arabic);
    }
    None
}

kernel!(cstrchr,(rex:&Rex<'_>,s:*const u8,c:i32)->*mut u8, {
    let ic = rex.ic;
    if !ic && is_single_byte_ascii_codepoint(c) {
        return strchr(s, c);
    }
    let arabic = arabic_enabled();
    terminated::settle(s, |text| {
        find_char_known_len_slice(text, ic, c, arabic).map(|idx| (idx, idx))
    })
    .map_or(ptr::null_mut(), |idx| s.add(idx).cast_mut())
});
pub(crate) fn regcomp_start_bytes(s: &[u8], flags: i32) {
    initchr(s);
    reg_magic_set(if flags & 1 != 0 { 3 } else { 2 });
    reg_string_set(flags & 2);
    reg_strict_set(flags & 4);
    cpo();
    num_complex_braces_set(0);
    regnpar_set(1);
    had_endbrace_clear();
    regnzpar_set(1);
    re_has_z_set(0);
    set_regex_program_embeds_state(false);
    bt_code_clear();
    reg_toolong_set(0);
    regflags_set(0);
    had_eol_set(0);
    ONE_EXACTLY.store(0, Ordering::Relaxed);
}
fn use_multibytecode(c: i32) -> bool {
    char_bytes(c) > 1 && (re_multi_type(peekchr()) != 0 || iscomposing(c))
}
pub(crate) fn regc(b: i32) {
    BT_CODE_BUF.with(|cell| cell.borrow_mut().push(b as u8));
}
pub(crate) fn regmbc(c: i32) {
    let mut encoded = [0u8; 7];
    let n = unicode::char2bytes_slice(c, &mut encoded);
    BT_CODE_BUF.with(|cell| cell.borrow_mut().extend_from_slice(&encoded[..n]));
}
pub(crate) fn reg_emit_u32(value: u32) {
    BT_CODE_BUF.with(|cell| cell.borrow_mut().extend_from_slice(&value.to_be_bytes()));
}
pub(crate) fn regnode(op: i32) -> Option<usize> {
    BT_CODE_BUF.with(|cell| {
        let mut code = cell.borrow_mut();
        let pos = code.len();
        code.extend_from_slice(&[op as u8, 0, 0]);
        Some(pos)
    })
}
#[inline]
pub(crate) fn bt_code_next(code: &[u8], pos: usize) -> Option<usize> {
    if reg_toolong_get() != 0 {
        return None;
    }
    let n = (usize::from(code[pos + 1]) << 8) | usize::from(code[pos + 2]);
    if n == 0 {
        None
    } else if code[pos] == 4 {
        pos.checked_sub(n)
    } else {
        Some(pos + n)
    }
}
kernel!(regnext,(p:*mut u8)->*mut u8, {
    if p as usize == usize::MAX || reg_toolong_get() != 0 {
        return ptr::null_mut();
    }
    let n = (usize::from(*p.add(1)) << 8) | usize::from(*p.add(2));
    if n == 0 {
        ptr::null_mut()
    } else if *p == 4 {
        p.sub(n)
    } else {
        p.add(n)
    }
});
pub(crate) fn regtail(pos: usize, value: usize) {
    BT_CODE_BUF.with(|cell| {
        let mut code = cell.borrow_mut();
        let mut scan = pos;
        while let Some(next) = bt_code_next(&code, scan) {
            scan = next;
        }
        let n = if code[scan] == 4 {
            scan - value
        } else {
            value - scan
        };
        if n > 65535 {
            reg_toolong_set(1);
        } else {
            code[scan + 1] = (n >> 8) as u8;
            code[scan + 2] = n as u8;
        }
    });
}
pub(crate) fn regoptail(pos: Option<usize>, value: usize) {
    let Some(pos) = pos else {
        return;
    };
    let is_branch = bt_code_with(|code| code[pos] == 3 || (140..=149).contains(&code[pos]));
    if is_branch {
        regtail(pos + 3, value);
    }
}
#[inline]
fn insert_bt_bytes(op: i32, pos: usize, n: usize) {
    BT_CODE_BUF.with(|cell| {
        let mut code = cell.borrow_mut();
        let tail_len = code.len() - pos;
        let new_len = code.len() + n;
        code.resize(new_len, 0);
        code.copy_within(pos..pos + tail_len, pos + n);
        code[pos] = op as u8;
        code[pos + 1] = 0;
        code[pos + 2] = 0;
    });
}
pub(crate) fn reginsert(op: i32, pos: usize) {
    insert_bt_bytes(op, pos, 3);
}
pub(crate) fn reginsert_nr(op: i32, n: i64, pos: usize) {
    insert_bt_bytes(op, pos, 7);
    debug_assert!(n >= 0 && n as u64 <= u64::from(u32::MAX));
    let bytes = (n as u32).to_be_bytes();
    BT_CODE_BUF.with(|cell| {
        cell.borrow_mut()[pos + 3..pos + 7].copy_from_slice(&bytes);
    });
}
pub(crate) fn reginsert_limits(op: i32, min: i64, max: i64, pos: usize) {
    insert_bt_bytes(op, pos, 11);
    debug_assert!(min >= 0 && min as u64 <= u64::from(u32::MAX));
    debug_assert!(max >= 0 && max as u64 <= u64::from(u32::MAX));
    BT_CODE_BUF.with(|cell| {
        let mut code = cell.borrow_mut();
        code[pos + 3..pos + 7].copy_from_slice(&(min as u32).to_be_bytes());
        code[pos + 7..pos + 11].copy_from_slice(&(max as u32).to_be_bytes());
    });
    regtail(pos, pos + 11);
}
/// Pure Safe check for whether a regex pattern tail contains a lookbehind atom
/// (`@<=` or `@<!`), avoiding raw pointer OOB reads past NUL.
pub(crate) fn has_lookbehind_atom(bytes: &[u8]) -> bool {
    bytes
        .windows(3)
        .any(|w| w[0] == b'@' && w[1] == b'<' && (w[2] == b'!' || w[2] == b'='))
}

fn seen_endbrace(n: i32) -> i32 {
    if !had_endbrace_has(n as usize) {
        let ok = regparse_with_tail(has_lookbehind_atom);
        if !ok {
            emsg_cstr(c"E65: Illegal back reference");
            rc_did_emsg_set(true);
            return 0;
        }
    }
    1
}
fn coll_get_char() -> i32 {
    let c = regparse_peek();
    regparse_advance(1);
    let mut n = match c {
        b'd' => getdecchrs(),
        b'o' => getoctchrs(),
        b'x' => gethexchrs(2),
        b'u' => gethexchrs(4),
        b'U' => gethexchrs(8),
        _ => -1,
    };
    if n < 0 {
        regparse_back(1);
        n = 92;
    }
    n.min(i64::from(i32::MAX)) as i32
}
fn reg_save(rex: &Rex<'_>, s: &mut Saved) {
    s.pos = rex.here();
    s.len = backpos_len();
}
safe_kernel!(reg_restore,(rex:&mut Rex<'_>,s:&Saved)->(), {
    if rex.line_number != s.pos.line {
        rex.line_number = s.pos.line;
        rex.line = line(rex, rex.line_number);
    }
    rex.input = rex.line.offset(s.pos.col as isize);
    backpos_truncate(s.len);
});
fn reg_save_equal(rex: &Rex<'_>, s: &Saved) -> bool {
    rex.here() == s.pos
}
fn save_subexpr(rex: &Rex<'_>, s: &mut Behind) {
    s.need_clear = rex.clear;
    if rex.clear == 0 {
        s.start = *rex.start;
        s.end = *rex.end;
    }
}
fn restore_subexpr(rex: &mut Rex<'_>, s: &Behind) {
    rex.clear = s.need_clear;
    if rex.clear == 0 {
        *rex.start = s.start;
        *rex.end = s.end;
    }
}
#[inline]
fn re_num_cmp(value: u32, p: &[u8]) -> i32 {
    let n = u32::from_be_bytes([p[3], p[4], p[5], p[6]]);
    i32::from(match p[7] {
        b'>' => value > n,
        b'<' => value < n,
        _ => value == n,
    })
}
const COMPILE_SCRATCH_MAX_BYTES: usize = 256 * 1024;

/// Thread-local Safe Rust `Vec`-backed scratch pool for NFA compilation (`post` bytecode buffer
/// and `Frag` stack). Owning `Vec`s guarantees zero leaks across early returns and eliminates
/// manual `xmalloc`/`xrealloc`/`xfree` management.
struct NfaCompileScratch {
    post: Vec<i32>,
    frag: Vec<Frag>,
}

impl NfaCompileScratch {
    const fn new() -> Self {
        Self {
            post: Vec::new(),
            frag: Vec::new(),
        }
    }
}

std::thread_local! {
    static NFA_COMPILE_SCRATCH: core::cell::RefCell<NfaCompileScratch> =
        const { core::cell::RefCell::new(NfaCompileScratch::new()) };
}

pub(crate) fn postfix_init(reserve: usize) {
    NFA_COMPILE_SCRATCH.with(|cell| {
        let mut s = cell.borrow_mut();
        s.post.clear();
        if s.post.capacity() < reserve {
            s.post.reserve(reserve);
        }
    });
}

#[inline]
pub(crate) fn postfix_push(c: i32) {
    NFA_COMPILE_SCRATCH.with(|cell| {
        cell.borrow_mut().post.push(c);
    });
}

#[inline]
pub(crate) fn postfix_len() -> usize {
    NFA_COMPILE_SCRATCH.with(|cell| cell.borrow().post.len())
}

#[inline]
pub(crate) fn postfix_truncate(len: usize) {
    NFA_COMPILE_SCRATCH.with(|cell| {
        cell.borrow_mut().post.truncate(len);
    });
}

#[inline]
pub(crate) fn postfix_pop() {
    NFA_COMPILE_SCRATCH.with(|cell| {
        cell.borrow_mut().post.pop();
    });
}

pub(crate) fn postfix_take() -> Vec<i32> {
    NFA_COMPILE_SCRATCH.with(|cell| core::mem::take(&mut cell.borrow_mut().post))
}

pub(crate) fn postfix_return(mut buf: Vec<i32>) {
    buf.clear();
    if buf.capacity() * size_of::<i32>() <= COMPILE_SCRATCH_MAX_BYTES {
        NFA_COMPILE_SCRATCH.with(|cell| {
            cell.borrow_mut().post = buf;
        });
    }
}

pub(crate) fn frag_stack_take(reserve: usize) -> Vec<Frag> {
    NFA_COMPILE_SCRATCH.with(|cell| {
        let mut buf = core::mem::take(&mut cell.borrow_mut().frag);
        buf.clear();
        if buf.capacity() < reserve {
            buf.reserve(reserve);
        }
        buf
    })
}

pub(crate) fn frag_stack_return(mut buf: Vec<Frag>) {
    buf.clear();
    if buf.capacity() * size_of::<Frag>() <= COMPILE_SCRATCH_MAX_BYTES {
        NFA_COMPILE_SCRATCH.with(|cell| {
            cell.borrow_mut().frag = buf;
        });
    }
}

fn nfa_regcomp_start(s: &[u8], flags: i32) {
    let n = (s.len() + 1) * 25 + 1000;
    postfix_init(n);
    wants_nfa_set(false);
    PATTERN_ZEND.store(0, Ordering::Relaxed);
    PATTERN_BACKREF.store(0, Ordering::Relaxed);
    regcomp_start_bytes(s, flags);
}
#[inline]
fn token(n: usize) -> i32 {
    REOVIM_REGEX_TOKENS[n]
}
#[inline]
fn zero_width(c: i32, anchor: bool) -> bool {
    (8..=12).any(|i| c == token(i))
        || (c >= token(8) && c <= token(9))
        || (c >= token(11) && c <= token(12))
        || [4, 5, 6, 7].into_iter().any(|i| c == token(i))
        || (!anchor
            && [0, 1, 2, 3, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25]
                .into_iter()
                .any(|i| c == token(i)))
}
fn nfa_get_reganch(start: Option<StateRef<'_>>, depth: i32) -> i32 {
    if depth > 4 {
        return 0;
    }
    let mut p = start;
    while let Some(st) = p {
        let c = st.c;
        if c == token(0) || c == token(1) {
            return 1;
        }
        if zero_width(c, true) {
            p = st.next();
        } else if c == token(13) {
            return i32::from(
                nfa_get_reganch(st.next(), depth + 1) != 0
                    && nfa_get_reganch(st.other(), depth + 1) != 0,
            );
        } else {
            return 0;
        }
    }
    0
}
fn nfa_get_regstart(start: Option<StateRef<'_>>, depth: i32) -> i32 {
    if depth > 4 {
        return 0;
    }
    let mut p = start;
    while let Some(st) = p {
        let c = st.c;
        if zero_width(c, false) {
            p = st.next();
        } else if c == token(13) {
            let a = nfa_get_regstart(st.next(), depth + 1);
            let b = nfa_get_regstart(st.other(), depth + 1);
            return if a == b { a } else { 0 };
        } else {
            return c.max(0);
        }
    }
    0
}
/// What follows the first character of a pattern that is only literal characters, `None` for any
/// other pattern.
fn nfa_get_match_text(start: StateRef<'_>) -> Option<CString> {
    if start.c != token(8) {
        return None;
    }
    let mut text = Vec::new();
    let mut first_length = 0;
    let mut state = start.next()?;
    while state.c > 0 {
        let mut bytes = [0; 8];
        let len = reovim_base::unicode::char2bytes_slice(state.c, &mut bytes);
        if text.is_empty() {
            first_length = len;
        }
        text.extend_from_slice(&bytes[..len]);
        state = state.next()?;
    }
    if state.c != token(26) || state.next()?.c != token(27) {
        return None;
    }
    CString::new(&text[first_length..]).ok()
}
fn copy_pim(rex: &Rex<'_>, to: &mut Pim, from: &Pim) {
    to.result = from.result;
    to.state = from.state;
    copy_sub(&mut to.subs.normal, &from.subs.normal);
    if rex.zgroups != 0 {
        copy_sub(&mut to.subs.syntax, &from.subs.syntax);
    }
    to.end = from.end;
}
/// Copies the groups that `from` uses. The usual numbers of groups are copied without a loop.
#[inline(always)]
fn copy_sub(to: &mut Sub, from: &Sub) {
    fn first<const N: usize>(to: &mut [Capture; 10], from: &[Capture; 10]) {
        if let (Some(to), Some(from)) = (to.first_chunk_mut::<N>(), from.first_chunk::<N>()) {
            *to = *from;
        }
    }
    to.used = from.used;
    match from.used {
        ..=0 => return,
        1 => first::<1>(&mut to.positions, &from.positions),
        2 => first::<2>(&mut to.positions, &from.positions),
        3 => first::<3>(&mut to.positions, &from.positions),
        4 => first::<4>(&mut to.positions, &from.positions),
        10 => to.positions = from.positions,
        used => {
            let used = used as usize;
            to.positions[..used].copy_from_slice(&from.positions[..used]);
        }
    }
    to.original_col = from.original_col;
}
fn copy_sub_off(to: &mut Sub, from: &Sub) {
    if to.used == 0 {
        to.positions[0] = Capture::UNSET;
    }
    to.used = to.used.max(from.used);
    if from.used > 1 {
        let others = 1..from.used as usize;
        to.positions[others.clone()].copy_from_slice(&from.positions[others]);
    }
}
fn copy_ze_off(rex: &Rex<'_>, to: &mut Sub, from: &Sub) {
    if rex.zend != 0 && from.positions[0].end.line != Pos::UNSET.line {
        to.positions[0].end = from.positions[0].end;
    }
}
fn pim_equal(a: Option<&Pim>, b: Option<&Pim>) -> bool {
    let Some(a) = a.filter(|p| p.result != 0) else {
        return b.is_none_or(|p| p.result == 0);
    };
    b.is_some_and(|b| b.result != 0 && a.state == b.state && a.end == b.end)
}
fn has_state_with_pos(
    rex: &Rex<'_>,
    l: &StateList,
    state: StateId,
    subs: &Subs,
    pim: Option<&Pim>,
) -> bool {
    // Empty lists must not dereference the optional query state or captures.
    if l.threads.is_empty() {
        return false;
    }
    let same_captures = |i: usize, t: &Thread| {
        l.current == Some(i)
            || nfa::sub_equal(rex, &t.subs.normal, &subs.normal)
                && (rex.zgroups == 0 || nfa::sub_equal(rex, &t.subs.syntax, &subs.syntax))
    };
    // An active query rejects inactive or different Pim before copying through
    // capture slots. Keep the original order for the common inactive query.
    if pim.is_some_and(|p| p.result != 0) {
        for (i, t) in l.threads.iter().enumerate() {
            if t.state == state && pim_equal(Some(&t.pim), pim) && same_captures(i, t) {
                return true;
            }
        }
    } else {
        for (i, t) in l.threads.iter().enumerate() {
            if t.state == state && same_captures(i, t) && pim_equal(Some(&t.pim), pim) {
                return true;
            }
        }
    }
    false
}
fn state_in_list(rex: &Rex<'_>, l: &StateList, state: StateRef<'_>, subs: &Subs) -> bool {
    state.last[nfa_ll_index_get() as usize].get() == l.id
        && (rex.backref == 0 || has_state_with_pos(rex, l, state.id(), subs, None))
}
fn nfa_save_listids(p: &NfaProgram, list: &mut Vec<i32>) {
    list.clear();
    list.extend(p.states.iter().rev().map(|state| state.last[1].take()));
}
fn nfa_restore_listids(p: &NfaProgram, list: &[i32]) {
    for (state, &id) in p.states.iter().rev().zip(list) {
        state.last[1].set(id);
    }
}
#[inline(always)]
fn nfa_re_num_cmp(value: u64, op: i32, pos: u64) -> bool {
    match op {
        1 => pos > value,
        2 => pos < value,
        _ => value == pos,
    }
}
/// Whether the clock passed the deadline of the match.
#[inline]
fn did_time_out(rex: &mut Rex<'_>) -> bool {
    let passed = rex
        .deadline
        .is_some_and(|at| crate::upcalls::reovim_upcall_l4e_profile_passed_limit(at));
    rex.timed_out |= passed;
    passed
}
#[inline]
fn achar(c: i32) -> Option<&'static AChar> {
    let key = c as u32;
    ARABIC_TABLE
        .binary_search_by_key(&key, |entry| entry.c)
        .ok()
        .map(|idx| &ARABIC_TABLE[idx])
}
#[inline]
fn join(a: i32, b: i32) -> bool {
    let (Some(p), Some(q)) = (achar(a), achar(b)) else {
        return false;
    };
    (p.initial != 0 || p.medial != 0) && (q.final_form != 0 || q.medial != 0)
}
#[inline]
fn lam_isolated(c: i32) -> i32 {
    match c {
        0x622 => 0xfef5,
        0x623 => 0xfef7,
        0x625 => 0xfef9,
        0x627 => 0xfefb,
        _ => 0,
    }
}
#[inline]
fn lam_final(c: i32) -> i32 {
    match c {
        0x622 => 0xfef6,
        0x623 => 0xfef8,
        0x625 => 0xfefa,
        0x627 => 0xfefc,
        _ => 0,
    }
}
#[inline]
fn arabic_ok(c: i32) -> bool {
    c == 0xfeff || achar(c).is_some()
}
#[inline]
fn arabic_valid(c: i32) -> bool {
    arabic_ok(c) && c != 0x621
}
/// The form of the Arabic character `c` between `prev` and `next`, and what is still combined with
/// it: a lam takes the alef in `compose` into its own form.
pub fn arabic_shape(c: i32, compose: i32, prev: i32, prev_compose: i32, next: i32) -> (i32, i32) {
    if !arabic_ok(c) {
        return (c, compose);
    }
    let enabled = regex_arabic_shaping();
    let current_lam = enabled && c == 0x644 && lam_isolated(compose) != 0;
    let prev_lam = enabled && prev == 0x644 && lam_isolated(prev_compose) != 0;
    let shaped = if current_lam {
        if arabic_valid(prev) && join(prev, 0x644) && !prev_lam {
            lam_final(compose)
        } else {
            lam_isolated(compose)
        }
    } else if let Some(p) = achar(c) {
        let backward = !prev_lam && join(prev, c);
        let forward = join(c, next);
        if backward {
            if forward {
                p.medial as i32
            } else {
                p.final_form as i32
            }
        } else if forward {
            p.initial as i32
        } else {
            p.isolated as i32
        }
    } else {
        0
    };
    let shaped = if shaped == 0 { c } else { shaped };
    (shaped, if current_lam { 0 } else { compose })
}
/// The column widths in a value of 'vartabstop' or 'varsofttabstop'; `Some(None)` for a value that
/// sets none. `None` when the value is wrong, which was reported.
pub fn parse_tabstops(spec: &CStr) -> Option<Option<Vec<i32>>> {
    let spec = spec.to_bytes();
    match parse_tabstop_spec_bytes(spec) {
        Ok(values) => return Some(values),
        Err(TabstopParseError::MustBePositive) => {
            emsg_cstr(c"E487: Argument must be positive");
        }
        Err(TabstopParseError::InvalidAt(offset)) => crate::spell_affix::semsg_fmt(
            b"E475: Invalid argument: %s",
            &[crate::spell_affix::FormatArg::Bytes(&spec[offset..])],
        ),
    }
    None
}
/// Pure Safe Rust base-10 `strtol` parser returning `(value, bytes_consumed)`.
pub fn parse_c_strtol10_bytes(bytes: &[u8]) -> (i64, usize) {
    let mut i = 0usize;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let sign_idx = i;
    let neg = match bytes.get(i).copied() {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let digits_start = i;
    let mut acc: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let d = i64::from(bytes[i] - b'0');
        acc = if neg {
            acc.saturating_mul(10).saturating_sub(d)
        } else {
            acc.saturating_mul(10).saturating_add(d)
        };
        i += 1;
    }
    if i == digits_start {
        let _ = sign_idx;
        return (0, 0);
    }
    (acc, i)
}

/// Diagnostic error from parsing Vim's `'vartabstop'` / `'varsofttabstop'` option string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabstopParseError {
    /// `E487: Argument must be positive`
    MustBePositive,
    /// `E475: Invalid argument: %s` starting at the given byte offset in the input spec.
    InvalidAt(usize),
}

/// Pure Safe Rust parser for Vim's `'vartabstop'` / `'varsofttabstop'` comma-separated list.
pub fn parse_tabstop_spec_bytes(spec: &[u8]) -> Result<Option<Vec<i32>>, TabstopParseError> {
    if spec.is_empty() || spec == b"0" {
        return Ok(None);
    }
    for (idx, &b) in spec.iter().enumerate() {
        if idx == 0 || spec[idx - 1] == b',' {
            let (val, consumed) = parse_c_strtol10_bytes(&spec[idx..]);
            if val <= 0 {
                if consumed > 0 {
                    return Err(TabstopParseError::MustBePositive);
                }
                return Err(TabstopParseError::InvalidAt(idx));
            }
        }
        if !b.is_ascii_digit() {
            if b == b',' && idx > 0 && spec[idx - 1] != b',' && idx + 1 < spec.len() {
                continue;
            }
            return Err(TabstopParseError::InvalidAt(0));
        }
    }
    let mut values = Vec::new();
    let mut start = 0usize;
    while start < spec.len() {
        let end = spec[start..]
            .iter()
            .position(|&b| b == b',')
            .map_or(spec.len(), |off| start + off);
        let (val, _) = parse_c_strtol10_bytes(&spec[start..end]);
        let n = val as i32;
        if n <= 0 || n > 9999 {
            return Err(TabstopParseError::InvalidAt(start));
        }
        values.push(n);
        start = if end < spec.len() { end + 1 } else { end };
    }
    Ok(Some(values))
}

/// The width of the tab at screen column `col`; for `left` of the one before it.
pub fn tabstop_at(col: i32, ts: i64, vts: &[i32], left: bool) -> i32 {
    let Some(&last) = vts.last() else {
        return ts as i32;
    };
    let mut total = 0;
    for (idx, &width) in vts.iter().enumerate() {
        total += width;
        if total > col {
            return if left {
                if idx == 0 { col } else { vts[idx - 1] }
            } else {
                width
            };
        }
    }
    last
}
/// The screen column where the tab at `col` starts.
pub fn tabstop_start(col: i32, ts: i32, vts: &[i32]) -> i32 {
    let Some(&last) = vts.last() else {
        return col - col % ts;
    };
    let mut total = 0;
    for &width in vts {
        total += width;
        if total > col {
            return total - width;
        }
    }
    let excess = total % last;
    col - (col - excess) % last
}
fn tabstop_fromto_slice(start: i32, end: i32, ts: i32, vts: &[i32]) -> (i32, i32) {
    let mut left = end - start;
    let Some(&last) = vts.last() else {
        let first = ts - start % ts;
        let mut count = 0;
        if left >= first {
            left -= first;
            count += 1;
        }
        count += left / ts;
        left -= left / ts * ts;
        return (count, left);
    };
    let mut total = 0;
    let mut next_idx = vts.len();
    let mut padding = 0;
    for (idx, &width) in vts.iter().enumerate() {
        total += width;
        if total > start {
            padding = total - start;
            next_idx = idx + 1;
            break;
        }
    }
    if next_idx == vts.len() && total <= start {
        padding = last - (start - total) % last;
    }
    if left < padding {
        return (0, left);
    }
    let mut tabs = 1;
    left -= padding;
    while left != 0 && next_idx < vts.len() {
        let p = vts[next_idx];
        if left < p {
            return (tabs, left);
        }
        tabs += 1;
        left -= p;
        next_idx += 1;
    }
    tabs += left / last;
    (tabs, left % last)
}
/// The TABs and spaces that go from screen column `start` to `end`. `vts` holds the column widths
/// of 'vartabstop'; without them each column has `ts` cells, or 'tabstop' cells when that is 0.
pub fn tabs_and_spaces(start: i32, end: i32, ts: i32, vts: &[i32]) -> (i32, i32) {
    let ts = if ts == 0 {
        crate::upcalls::reovim_upcall_l5e_i_native_tabstop()
    } else {
        ts
    };
    debug_assert!(ts != 0);
    tabstop_fromto_slice(start, end, ts, vts)
}
#[cfg(test)]
mod indent_host_tests {
    use super::*;

    #[test]
    fn tabstop_spec_parser_and_slice_helpers() {
        let parsed = parse_tabstop_spec_bytes(b"4,8,12").unwrap().unwrap();
        assert_eq!(parsed, vec![4, 8, 12]);
        assert_eq!(tabstop_at(0, 8, &parsed, false), 4);
        assert_eq!(tabstop_at(5, 8, &parsed, false), 8);
        assert_eq!(tabstop_start(6, 8, &parsed), 4);
        assert_eq!(tabstop_fromto_slice(0, 12, 8, &parsed), (2, 0));

        type ExpectedTabstop<'a> = Result<Option<&'a [i32]>, TabstopParseError>;
        let cases: &[(&str, ExpectedTabstop<'_>)] = &[
            ("", Ok(None)),
            ("0", Ok(None)),
            ("1", Ok(Some(&[1]))),
            ("8", Ok(Some(&[8]))),
            ("1,2,3", Ok(Some(&[1, 2, 3]))),
            ("9999", Ok(Some(&[9999]))),
            ("10000", Err(TabstopParseError::InvalidAt(0))),
            ("-1", Err(TabstopParseError::MustBePositive)),
            ("+1", Err(TabstopParseError::InvalidAt(0))),
            (" 1", Err(TabstopParseError::InvalidAt(0))),
            ("a", Err(TabstopParseError::InvalidAt(0))),
            ("1,", Err(TabstopParseError::InvalidAt(0))),
            ("1,,2", Err(TabstopParseError::InvalidAt(2))),
            ("1,0", Err(TabstopParseError::MustBePositive)),
            ("0,1", Err(TabstopParseError::MustBePositive)),
            ("1,-1", Err(TabstopParseError::MustBePositive)),
            ("2147483648", Err(TabstopParseError::InvalidAt(0))),
            ("4294967297", Ok(Some(&[1]))),
            (
                "999999999999999999999",
                Err(TabstopParseError::InvalidAt(0)),
            ),
            ("1,2x", Err(TabstopParseError::InvalidAt(0))),
        ];
        for &(input, expected) in cases {
            let actual = parse_tabstop_spec_bytes(input.as_bytes());
            match (actual, expected) {
                (Ok(None), Ok(None)) => {}
                (Ok(Some(v)), Ok(Some(exp))) => assert_eq!(v.as_slice(), exp, "input={input:?}"),
                (Err(e), Err(exp)) => assert_eq!(e, exp, "input={input:?}"),
                (got, exp) => panic!("input={input:?}: got {got:?}, expected {exp:?}"),
            }
        }
    }

    #[test]
    fn safe_fold_find_char_scratch_and_depth_helpers() {
        assert_eq!(fold(b'A' as i32), b'a' as i32);
        assert_eq!(fold(b'z' as i32), b'z' as i32);
        assert_eq!(fold(0x00C9), 0x00E9); // É -> é
        assert_eq!(fold(0x00DF), 0x00DF); // ß stays unchanged
        assert_eq!(literal_fold(b'Z' as i32), b'z' as i32);
        assert_eq!(literal_fold(0x00C9), 0x00E9);

        assert_eq!(find_char_in_slice(b"hello", b'e' as i32), Some(1));
        assert_eq!(find_char_in_slice("aéb".as_bytes(), 'é' as i32), Some(1));
        assert_eq!(find_char_in_slice(b"hello", 0), None);

        postfix_init(64);
        postfix_push(10);
        postfix_push(20);
        postfix_push(30);
        assert_eq!(postfix_len(), 3);
        postfix_pop();
        assert_eq!(postfix_len(), 2);
        postfix_truncate(1);
        let taken = postfix_take();
        assert_eq!(taken, vec![10]);
        postfix_return(taken);

        let mut fstack = frag_stack_take(32);
        assert!(fstack.capacity() >= 32);
        fstack.push(Frag {
            start: StateId::NONE,
            out: states::OpenEnd::NONE,
        });
        assert_eq!(fstack.len(), 1);
        frag_stack_return(fstack);
    }

    #[test]
    fn safe_cstr_cpo_and_tabstop_helpers() {
        assert_eq!(cstr_strncmp_bytes(b"abcdef", b"abcxyz", 3), 0);
        assert_eq!(cstr_strncmp_bytes(b"abcdef", b"abcxyz", 4), -1);
        assert_eq!(cstr_strncmp_bytes(b"abcxyz", b"abcdef", 4), 1);
        assert_eq!(cstr_strncmp_bytes(b"ab", b"abc", 5), -1);
        assert_eq!(cstr_strncmp_bytes(b"ab", b"ab", 5), 0);

        assert!(cpo_has_literal_backslash(b"aABceFs_l"));
        assert!(!cpo_has_literal_backslash(b"aABceFs_"));
        assert!(!cpo_has_literal_backslash(b""));

        assert_eq!(parse_c_strtol10_bytes(b"  -42abc"), (-42, 5));
        assert_eq!(parse_c_strtol10_bytes(b"+17"), (17, 3));
        assert_eq!(parse_c_strtol10_bytes(b"xyz"), (0, 0));
        assert_eq!(parse_c_strtol10_bytes(b"-"), (0, 0));

        assert_eq!(parse_tabstop_spec_bytes(b""), Ok(None));
        assert_eq!(parse_tabstop_spec_bytes(b"0"), Ok(None));
        assert_eq!(
            parse_tabstop_spec_bytes(b"4,8,12"),
            Ok(Some(vec![4, 8, 12]))
        );
        assert_eq!(
            parse_tabstop_spec_bytes(b"-1"),
            Err(TabstopParseError::MustBePositive)
        );
        assert_eq!(
            parse_tabstop_spec_bytes(b"1,,2"),
            Err(TabstopParseError::InvalidAt(2))
        );

        assert_eq!(escape_backslash_bytes(b"abc", false), b"abc");
        assert_eq!(escape_backslash_bytes(b"a\\b\\", false), b"a\\\\b\\\\");
        assert_eq!(
            escape_backslash_bytes("\\\u{0301}x".as_bytes(), false),
            "\\\u{0301}x".as_bytes()
        );
    }
}

static ARABIC_TABLE: [AChar; 54] = [
    AChar {
        c: 0x0621,
        isolated: 0xfe80,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0622,
        isolated: 0xfe81,
        initial: 0,
        medial: 0,
        final_form: 0xfe82,
    },
    AChar {
        c: 0x0623,
        isolated: 0xfe83,
        initial: 0,
        medial: 0,
        final_form: 0xfe84,
    },
    AChar {
        c: 0x0624,
        isolated: 0xfe85,
        initial: 0,
        medial: 0,
        final_form: 0xfe86,
    },
    AChar {
        c: 0x0625,
        isolated: 0xfe87,
        initial: 0,
        medial: 0,
        final_form: 0xfe88,
    },
    AChar {
        c: 0x0626,
        isolated: 0xfe89,
        initial: 0xfe8b,
        medial: 0xfe8c,
        final_form: 0xfe8a,
    },
    AChar {
        c: 0x0627,
        isolated: 0xfe8d,
        initial: 0,
        medial: 0,
        final_form: 0xfe8e,
    },
    AChar {
        c: 0x0628,
        isolated: 0xfe8f,
        initial: 0xfe91,
        medial: 0xfe92,
        final_form: 0xfe90,
    },
    AChar {
        c: 0x0629,
        isolated: 0xfe93,
        initial: 0,
        medial: 0,
        final_form: 0xfe94,
    },
    AChar {
        c: 0x062a,
        isolated: 0xfe95,
        initial: 0xfe97,
        medial: 0xfe98,
        final_form: 0xfe96,
    },
    AChar {
        c: 0x062b,
        isolated: 0xfe99,
        initial: 0xfe9b,
        medial: 0xfe9c,
        final_form: 0xfe9a,
    },
    AChar {
        c: 0x062c,
        isolated: 0xfe9d,
        initial: 0xfe9f,
        medial: 0xfea0,
        final_form: 0xfe9e,
    },
    AChar {
        c: 0x062d,
        isolated: 0xfea1,
        initial: 0xfea3,
        medial: 0xfea4,
        final_form: 0xfea2,
    },
    AChar {
        c: 0x062e,
        isolated: 0xfea5,
        initial: 0xfea7,
        medial: 0xfea8,
        final_form: 0xfea6,
    },
    AChar {
        c: 0x062f,
        isolated: 0xfea9,
        initial: 0,
        medial: 0,
        final_form: 0xfeaa,
    },
    AChar {
        c: 0x0630,
        isolated: 0xfeab,
        initial: 0,
        medial: 0,
        final_form: 0xfeac,
    },
    AChar {
        c: 0x0631,
        isolated: 0xfead,
        initial: 0,
        medial: 0,
        final_form: 0xfeae,
    },
    AChar {
        c: 0x0632,
        isolated: 0xfeaf,
        initial: 0,
        medial: 0,
        final_form: 0xfeb0,
    },
    AChar {
        c: 0x0633,
        isolated: 0xfeb1,
        initial: 0xfeb3,
        medial: 0xfeb4,
        final_form: 0xfeb2,
    },
    AChar {
        c: 0x0634,
        isolated: 0xfeb5,
        initial: 0xfeb7,
        medial: 0xfeb8,
        final_form: 0xfeb6,
    },
    AChar {
        c: 0x0635,
        isolated: 0xfeb9,
        initial: 0xfebb,
        medial: 0xfebc,
        final_form: 0xfeba,
    },
    AChar {
        c: 0x0636,
        isolated: 0xfebd,
        initial: 0xfebf,
        medial: 0xfec0,
        final_form: 0xfebe,
    },
    AChar {
        c: 0x0637,
        isolated: 0xfec1,
        initial: 0xfec3,
        medial: 0xfec4,
        final_form: 0xfec2,
    },
    AChar {
        c: 0x0638,
        isolated: 0xfec5,
        initial: 0xfec7,
        medial: 0xfec8,
        final_form: 0xfec6,
    },
    AChar {
        c: 0x0639,
        isolated: 0xfec9,
        initial: 0xfecb,
        medial: 0xfecc,
        final_form: 0xfeca,
    },
    AChar {
        c: 0x063a,
        isolated: 0xfecd,
        initial: 0xfecf,
        medial: 0xfed0,
        final_form: 0xfece,
    },
    AChar {
        c: 0x0640,
        isolated: 0,
        initial: 0x0640,
        medial: 0x0640,
        final_form: 0x0640,
    },
    AChar {
        c: 0x0641,
        isolated: 0xfed1,
        initial: 0xfed3,
        medial: 0xfed4,
        final_form: 0xfed2,
    },
    AChar {
        c: 0x0642,
        isolated: 0xfed5,
        initial: 0xfed7,
        medial: 0xfed8,
        final_form: 0xfed6,
    },
    AChar {
        c: 0x0643,
        isolated: 0xfed9,
        initial: 0xfedb,
        medial: 0xfedc,
        final_form: 0xfeda,
    },
    AChar {
        c: 0x0644,
        isolated: 0xfedd,
        initial: 0xfedf,
        medial: 0xfee0,
        final_form: 0xfede,
    },
    AChar {
        c: 0x0645,
        isolated: 0xfee1,
        initial: 0xfee3,
        medial: 0xfee4,
        final_form: 0xfee2,
    },
    AChar {
        c: 0x0646,
        isolated: 0xfee5,
        initial: 0xfee7,
        medial: 0xfee8,
        final_form: 0xfee6,
    },
    AChar {
        c: 0x0647,
        isolated: 0xfee9,
        initial: 0xfeeb,
        medial: 0xfeec,
        final_form: 0xfeea,
    },
    AChar {
        c: 0x0648,
        isolated: 0xfeed,
        initial: 0,
        medial: 0,
        final_form: 0xfeee,
    },
    AChar {
        c: 0x0649,
        isolated: 0xfeef,
        initial: 0,
        medial: 0,
        final_form: 0xfef0,
    },
    AChar {
        c: 0x064a,
        isolated: 0xfef1,
        initial: 0xfef3,
        medial: 0xfef4,
        final_form: 0xfef2,
    },
    AChar {
        c: 0x064b,
        isolated: 0xfe70,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064c,
        isolated: 0xfe72,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064d,
        isolated: 0xfe74,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x064e,
        isolated: 0xfe76,
        initial: 0,
        medial: 0xfe77,
        final_form: 0,
    },
    AChar {
        c: 0x064f,
        isolated: 0xfe78,
        initial: 0,
        medial: 0xfe79,
        final_form: 0,
    },
    AChar {
        c: 0x0650,
        isolated: 0xfe7a,
        initial: 0,
        medial: 0xfe7b,
        final_form: 0,
    },
    AChar {
        c: 0x0651,
        isolated: 0xfe7c,
        initial: 0,
        medial: 0xfe7c,
        final_form: 0,
    },
    AChar {
        c: 0x0652,
        isolated: 0xfe7e,
        initial: 0,
        medial: 0xfe7f,
        final_form: 0,
    },
    AChar {
        c: 0x0653,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0654,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x0655,
        isolated: 0,
        initial: 0,
        medial: 0,
        final_form: 0,
    },
    AChar {
        c: 0x067e,
        isolated: 0xfb56,
        initial: 0xfb58,
        medial: 0xfb59,
        final_form: 0xfb57,
    },
    AChar {
        c: 0x0686,
        isolated: 0xfb7a,
        initial: 0xfb7c,
        medial: 0xfb7d,
        final_form: 0xfb7b,
    },
    AChar {
        c: 0x0698,
        isolated: 0xfb8a,
        initial: 0,
        medial: 0,
        final_form: 0xfb8b,
    },
    AChar {
        c: 0x06a9,
        isolated: 0xfb8e,
        initial: 0xfb90,
        medial: 0xfb91,
        final_form: 0xfb8f,
    },
    AChar {
        c: 0x06af,
        isolated: 0xfb92,
        initial: 0xfb94,
        medial: 0xfb95,
        final_form: 0xfb93,
    },
    AChar {
        c: 0x06cc,
        isolated: 0xfbfc,
        initial: 0xfbfe,
        medial: 0xfbff,
        final_form: 0xfbfd,
    },
];

#[cfg(test)]
mod layout_tests {
    use super::*;
    use core::mem::offset_of;

    #[test]
    fn regex_struct_invariants() {
        assert_eq!(offset_of!(Pos, line), 0);
        assert!(offset_of!(Pos, col) >= size_of::<i32>());
        assert_eq!(offset_of!(Saved, pos), 0);
        assert_eq!(offset_of!(RegItem, state), 0);
        assert_eq!(offset_of!(Behind, after), 0);
        assert_eq!(offset_of!(SubMatch, single), 0);
        assert_eq!(offset_of!(Capture, start), 0);
        assert_eq!(offset_of!(Sub, used), 0);
        assert_eq!(offset_of!(Subs, normal), 0);
        assert_eq!(offset_of!(Pim, result), 0);
        assert_eq!(offset_of!(Thread, state), 0);
        assert_eq!(offset_of!(AChar, c), 0);
    }
}
/// Runs `read` on the line that is matched: the string, or a line of the buffer, which is lent until
/// another line is read. `read` may not do that.
#[inline]
fn with_line<'a, R: Default>(
    rex: &mut Rex<'a>,
    mut read: impl FnMut(&mut Rex<'a>, &[u8]) -> R,
) -> R {
    let buf = match rex.buf {
        Some(buf) if rex.multi => buf,
        _ => {
            let text = rex.text;
            rex.length = int_length(text.len());
            return read(rex, text);
        }
    };
    if rex.line_number > rex.maxline {
        rex.length = 0;
        return read(rex, b"");
    }
    with_buffer_line(buf, rex.first + rex.line_number, |line| {
        let line = stored_text(line);
        rex.length = int_length(line.len());
        read(rex, line)
    })
}
/// The NFA goes on at the start of the next line.
fn to_next_line(rex: &mut Rex<'_>) {
    rex.line_number += 1;
    rex.col = 0;
    reg_breakcheck(rex);
}
/// The class of the character before the NFA, -1 at the start of the line.
fn previous_class(rex: &Rex<'_>, line: &[u8]) -> i32 {
    if rex.col <= 0 {
        return -1;
    }
    let at = reovim_base::mbyte::previous_start(line, rex.col as usize);
    rex.class(line.get(at..).unwrap_or_default())
}
/// The first `len` bytes of `line` from `col` on.
#[inline(always)]
fn cluster_at(line: &[u8], col: i32, len: i32) -> &[u8] {
    let text = text_at(line, col);
    &text[..text.len().min(len as usize)]
}
/// The byte of `line` at `col`, 0 at its end.
#[inline(always)]
fn byte_at(line: &[u8], col: i32) -> u8 {
    line.get(col as usize).copied().unwrap_or(0)
}
/// `line` from `col` on, empty at its end.
#[inline(always)]
fn text_at(line: &[u8], col: i32) -> &[u8] {
    line.get(col as usize..).unwrap_or_default()
}
/// The first column of `line` from `col` on that has the character `c`.
fn find_start(rex: &Rex<'_>, line: &[u8], c: i32, col: i32) -> Option<i32> {
    let text = line.get(col as usize..)?;
    find_char_known_len_slice(text, rex.ic, c, arabic_enabled())
        .map(|at| int_length(col as usize + at))
}
#[inline(always)]
fn literal_fold(c: i32) -> i32 {
    fold(c)
}
/// Ranges up to this width are checked by folding every member, as Neovim does.
const RANGE_FOLD_SCAN_LIMIT: i64 = 256;
/// Every code point whose fold differs from itself, as `(fold, code point)`
/// sorted by fold. Folding is the identity outside 0..=0x10FFFF.
static FOLD_PREIMAGES: std::sync::OnceLock<Box<[(i32, i32)]>> = std::sync::OnceLock::new();
fn fold_preimages(fold: impl Fn(i32) -> i32, universe: core::ops::Range<i32>) -> Box<[(i32, i32)]> {
    let mut table: Vec<(i32, i32)> = universe
        .filter_map(|c| {
            let f = fold(c);
            (f != c).then_some((f, c))
        })
        .collect();
    table.sort_unstable();
    table.into_boxed_slice()
}
/// Whether some `c` in `low..=high` has `fold(c) == fold(current)`. Wide ranges
/// answer from the preimage table instead of folding every member.
fn range_contains_fold<'a>(
    fold: impl Fn(i32) -> i32,
    preimages: impl FnOnce() -> &'a [(i32, i32)],
    low: i32,
    high: i32,
    current: i32,
) -> bool {
    let target = fold(current);
    if i64::from(high) - i64::from(low) < RANGE_FOLD_SCAN_LIMIT {
        return (low..=high).any(|c| fold(c) == target);
    }
    // Members that fold to themselves can only be `target` itself.
    if (low..=high).contains(&target) && fold(target) == target {
        return true;
    }
    let table = preimages();
    let start = table.partition_point(|&(f, _)| f < target);
    table[start..]
        .iter()
        .take_while(|&&(f, _)| f == target)
        .any(|&(_, c)| (low..=high).contains(&c))
}
/// The `ignorecase` branch of a collection range (`[a-z]`, `[가-힣]`, ...).
fn range_contains_folded(low: i32, high: i32, current: i32) -> bool {
    range_contains_fold(
        literal_fold,
        || FOLD_PREIMAGES.get_or_init(|| fold_preimages(literal_fold, 0..0x11_0000)),
        low,
        high,
        current,
    )
}
#[inline]
fn complete_literal_tail(text: &[u8]) -> bool {
    // Equal bytes imply equal decoded characters unless the pattern ends
    // inside a sequence which continues in the input. Inspect at most six
    // bytes, including Neovim's legacy 5/6-byte encodings.
    let len = text.len();
    if len == 0 {
        return true;
    }
    let mut tail = 1;
    while tail < len && tail < 6 && text[len - tail] & 0xc0 == 0x80 {
        tail += 1;
    }
    utf8::lead_length(text[len - tail]) <= tail
}
/// Matches literal `needle` at the start of `haystack`, returning the consumed byte length in `haystack`.
#[inline]
fn match_literal_tail_slice(haystack: &[u8], needle: &[u8], ic: bool) -> Option<usize> {
    let len = needle.len();
    let needle_is_ascii = needle.is_ascii();
    // U+0080 to U+00FF (lead bytes C2 and C3) also match the invalid byte of that value.
    let may_be_invalid_byte = || needle.iter().any(|&b| matches!(b, 0xc2 | 0xc3));
    if !ic && (needle_is_ascii || complete_literal_tail(needle) && !may_be_invalid_byte()) {
        // Other bytes can still be the same characters, with more bytes than they need: such a
        // character differs in its first byte, which is not ASCII.
        match haystack.iter().zip(needle).find(|(a, b)| a != b) {
            None => return (haystack.len() >= len).then_some(len),
            Some((..0x80, _)) => return None,
            Some(_) => {}
        }
    }
    if ic && needle_is_ascii {
        if haystack.len() < len {
            return None;
        }
        let cand = &haystack[..len];
        if cand.is_ascii() {
            return cand.eq_ignore_ascii_case(needle).then_some(len);
        }
    }
    let mut a = 0usize;
    let mut b = 0usize;
    while a < len {
        let (n, c) = utf8::decode_with_length_slice(&needle[a..]);
        let (m, d) = haystack
            .get(b..)
            .filter(|rest| !rest.is_empty())
            .map(utf8::decode_with_length_slice)?;
        if c != d && (!ic || literal_fold(c) != literal_fold(d)) {
            return None;
        }
        a += n;
        b += m;
    }
    Some(b)
}

/// Finds the first place in `line` where the character `first` and then `text` match, and returns
/// its start and end. A composing character may not follow.
fn find_literal(
    line: &[u8],
    first: i32,
    text: &[u8],
    ic: bool,
    arabic: bool,
) -> Option<(usize, usize)> {
    let first_len = char_bytes(first);
    let mut col = 0;
    loop {
        let here = line
            .get(col)
            .is_some_and(|&b| b < 128 && i32::from(b) == first);
        if !here {
            col += find_char_known_len_slice(line.get(col..)?, ic, first, arabic)?;
        }
        let mut first_bytes = first_len;
        if first_bytes > 1 && utf8::byte_length_slice(line.get(col..)?) != first_bytes {
            first_bytes = char_bytes(fold(first))
        }
        let start_off = col + first_bytes;
        if let Some(consumed) = line
            .get(start_off..)
            .and_then(|tail| match_literal_tail_slice(tail, text, ic))
        {
            let end_off = start_off + consumed;
            let next_byte = line.get(end_off).copied().unwrap_or(0);
            if next_byte < 128 || !iscomposing(utf8::decode_with_length_slice(&line[end_off..]).1) {
                return Some((col, end_off));
            }
        }
        col += first_len;
    }
}

/// The length of the first character of `text` with what is combined with it. `first` is its length
/// without that and the character.
#[inline(always)]
fn cluster_len(text: &[u8], first: (usize, i32)) -> usize {
    if text.get(first.0).is_none_or(|&byte| byte < 128) {
        // No non-ASCII suffix means the decoded character ends this cluster.
        return first.0;
    }
    grapheme::continue_cluster::<false>(text, first, arabic_enabled(), |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
}

/// The first column of `line` from `from` on where a match can start.
fn next_start(rex: &mut Rex<'_>, line: &[u8], set: &nfa::FirstBytes, from: i32) -> Option<i32> {
    let mut clean = rex.clean.saturating_sub(from as usize);
    let text = line.get(from as usize..)?;
    let start = set
        .find(text, rex.ic, &mut clean)
        .and_then(|found| allowed_start(text, found, rex.maxcol, from));
    rex.clean = from as usize + clean;
    start.map(|start| int_length(from as usize + start))
}
/// Where a match starts when a byte that can start one is at `found` of `text`, which begins at
/// column `from`. `None` when that is after `maxcol`.
fn allowed_start(text: &[u8], mut found: usize, maxcol: i32, from: i32) -> Option<usize> {
    let arabic = arabic_enabled();
    let step = |at: usize| cluster_slice(&text[at..], arabic);
    let continues = |at: usize| text.get(at).is_some_and(|&byte| byte >= 128);
    if found > 0 && continues(found) && step(found - 1) > 1 {
        // It is combined with the character before it, so a match starts there or after it.
        found -= 1;
    }
    if maxcol > 0 {
        // The last start is where the character that reaches the column ends.
        let limit = usize::try_from(maxcol - from).unwrap_or(0);
        if found > limit {
            let mut last = limit;
            while last > 0 && continues(last) {
                last -= 1;
            }
            while last < limit {
                last += step(last);
            }
            if found > last {
                return None;
            }
        }
    }
    Some(found)
}
/// Finds the text that the whole pattern is, from column `start` of `line` on.
fn find_match_text(
    rex: &Rex<'_>,
    line: &[u8],
    start: i32,
    p: &NfaProgram,
    text: &CStr,
) -> Option<(i32, i32)> {
    let ic = rex.ic;
    let line = line.get(start as usize..)?;
    // Up to the byte behind the place. The rest of the line does not count, and one who asks for the next
    // match again and again would read it each time.
    let of_ascii = p.ascii_literal().filter(|_| !ic).and_then(|whole| {
        let found = whole.find(line).map(|at| (at, at + whole.needle().len()));
        let read = found.map_or(line.len(), |(_, to)| line.len().min(to + 1));
        line[..read].is_ascii().then_some(found)
    });
    let (from, to) = match of_ascii {
        Some(found) => found?,
        None => find_literal(line, p.first, text.to_bytes(), ic, arabic_enabled())?,
    };
    let place = |at| int_length(start as usize + at);
    Some((place(from), place(to)))
}
/// What a look at the first line tells about a match.
#[derive(Default)]
enum Start {
    /// There is none.
    #[default]
    Nowhere,
    /// It can start at this column.
    At(i32),
    /// It is the text between these columns.
    Whole(i32, i32),
}
fn find_first_start(rex: &mut Rex<'_>, line: &[u8], p: &NfaProgram, start: i32) -> Start {
    let maxcol = rex.maxcol;
    let in_range = |col: i32| {
        if maxcol > 0 && col >= maxcol {
            Start::Nowhere
        } else {
            Start::At(col)
        }
    };
    if p.first != 0 {
        let text = p
            .text
            .as_deref()
            .filter(|text| !text.is_empty() && !rex.icombine);
        // The search for the text of a buffer line looks for its first character itself.
        let searched = text.is_some() && rex.multi;
        let start = if searched {
            Some(start)
        } else {
            find_start(rex, line, p.first, start)
        };
        let Some(start) = start else {
            return Start::Nowhere;
        };
        return match text {
            Some(text) => {
                *rex.match_col = start;
                find_match_text(rex, line, start, p, text)
                    .map_or(Start::Nowhere, |(from, to)| Start::Whole(from, to))
            }
            None => in_range(start),
        };
    }
    if maxcol > 0 && start >= maxcol {
        return Start::Nowhere;
    }
    if rex.icombine || !p.first_bytes.known() {
        return Start::At(start);
    }
    let first = if p.anchored {
        let byte = byte_at(line, start);
        p.first_bytes.contains(byte, rex.ic).then_some(start)
    } else {
        next_start(rex, line, &p.first_bytes, start)
    };
    first.map_or(Start::Nowhere, Start::At)
}
static NFA_REGTRY_NO_FIRST_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Dump NFA `nfa_regtry` call count (for patterns without a single `first` char)
/// if `RVI_NFA_PREFILTER_STATS_PATH` is set.
pub fn dump_nfa_prefilter_stats() {
    if let Ok(path) = std::env::var("RVI_NFA_PREFILTER_STATS_PATH")
        && !path.is_empty()
    {
        let count = NFA_REGTRY_NO_FIRST_COUNT.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"regtry_calls\":{count}}}\n"));
    }
}

fn nfa_regexec_both(rex: &mut Rex<'_>, p: &NfaProgram, start: i32) -> i32 {
    if rex.multi && rex.first < 1 {
        internal_message(c"E38: Null argument");
        return 0;
    }
    rex.zend = p.zend;
    rex.backref = p.backref;
    if p.anchored && start > 0 {
        return 0;
    }
    rex.clear = 1;
    rex.zgroups = i32::from(p.zgroups);
    rex.clear_z = rex.zgroups;
    let col = match with_line(rex, |rex, line| find_first_start(rex, line, p, start)) {
        Start::Nowhere => return 0,
        Start::At(col) => col,
        Start::Whole(from, to) => {
            cleanup_subexpr(rex);
            let line = rex.line_number;
            rex.start[0] = Pos { line, col: from };
            rex.end[0] = Pos { line, col: to };
            *rex.match_col = from;
            return 1;
        }
    };
    // List ids go on from the last execution, so its marks in the states mean nothing now and
    // the cost of an execution depends on the states it visits, not on the size of the pattern.
    if p.used_lists.get() > i32::MAX / 2 {
        for state in p.states.iter() {
            state.last.iter().for_each(|last| last.set(0));
        }
        p.used_lists.set(0);
    }
    rex.listid = p.used_lists.get() + 1;
    rex.alt_listid = p.used_lists.get() + 2;
    if p.first == 0 {
        NFA_REGTRY_NO_FIRST_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let result = nfa::nfa_regtry(rex, p, col);
    p.used_lists.set(if result == -1 {
        // Given up inside a look-around: marks of its lists may be left.
        i32::MAX
    } else {
        rex.listid.max(rex.alt_listid) + 1
    });
    if result > 0 {
        let (a, b) = (rex.start[0], rex.end[0]);
        if b.line < a.line || (b.line == a.line && b.col < a.col) {
            rex.end[0] = a
        }
        if !rex.multi {
            *rex.match_col = col;
        }
    }
    result
}
#[inline]
fn peekchr() -> i32 {
    peekchr_inner(false)
}
/// Pure Safe Rust regex token lookahead over a NUL-trimmed pattern slice `bytes`.
fn peekchr_in_slice(bytes: &[u8], after_slash: bool) -> i32 {
    if PARSER_CURSOR.curchr() != -1 {
        return PARSER_CURSOR.curchr();
    }
    let first = bytes.first().copied().unwrap_or(0);
    let mut c = i32::from(first);
    PARSER_CURSOR.set_curchr(c);
    let magic = reg_magic_get();
    match first {
        b'.' | b'[' | b'~' => {
            if magic >= 3 {
                c -= 256;
            }
        }
        b'(' | b')' | b'{' | b'%' | b'+' | b'=' | b'?' | b'@' | b'!' | b'&' | b'|' | b'<'
        | b'>' | b'#' | b'"' | b'\'' | b',' | b'-' | b':' | b';' | b'`' | b'/' => {
            if magic == 4 {
                c -= 256;
            }
        }
        b'*' => {
            if magic >= 3
                && PARSER_CURSOR.at_start() == 0
                && !(PARSER_CURSOR.prev_at_start() != 0
                    && PARSER_CURSOR.prevchr() == i32::from(b'^') - 256)
                && (after_slash || !matches!(PARSER_CURSOR.prevchr(), -216 | -218 | -132))
            {
                c -= 256;
            }
        }
        b'^' => {
            if magic >= 2
                && (PARSER_CURSOR.at_start() != 0
                    || magic == 4
                    || matches!(PARSER_CURSOR.prevchr(), -216 | -132 | -218 | -146)
                    || no_Magic(PARSER_CURSOR.prevchr()) == 40
                        && PARSER_CURSOR.prevprevchr() == 37 - 256)
            {
                c -= 256;
                PARSER_CURSOR.set_at_start(1);
                PARSER_CURSOR.set_prev_at_start(0);
            }
        }
        b'$' => {
            if magic >= 2 {
                let mut rest = &bytes[1..];
                let mut all = magic == 4;
                while rest.len() >= 2
                    && rest[0] == b'\\'
                    && matches!(rest[1], b'c' | b'C' | b'm' | b'M' | b'v' | b'V' | b'Z')
                {
                    match rest[1] {
                        b'v' => all = true,
                        b'm' | b'M' | b'V' => all = false,
                        _ => {}
                    }
                    rest = &rest[2..];
                }
                if rest.is_empty()
                    || (rest.len() >= 2
                        && rest[0] == b'\\'
                        && matches!(rest[1], b'|' | b'&' | b')' | b'n'))
                    || (all && matches!(rest.first().copied(), Some(b'|' | b'&' | b')')))
                    || magic == 4
                {
                    c -= 256;
                }
            }
        }
        b'\\' => {
            let following = bytes.get(1).copied().unwrap_or(0);
            if following == 0 {
                c = 92;
            } else if following <= b'~' && META_FLAGS[following as usize] != 0 {
                PARSER_CURSOR.set_curchr(-1);
                PARSER_CURSOR.set_prev_at_start(PARSER_CURSOR.at_start());
                PARSER_CURSOR.set_at_start(0);
                c = toggle_Magic(peekchr_in_slice(&bytes[1..], true));
            } else if b"nrtebdoxuU".contains(&following) {
                c = backslash_trans(i32::from(following));
            } else if magic == 1 && matches!(following, b'$' | b'^') {
                c = toggle_Magic(i32::from(following));
            } else {
                c = if following < 128 {
                    i32::from(following)
                } else {
                    utf8::decode_with_length_slice(&bytes[1..]).1
                };
            }
        }
        _ => {
            if c >= 128 {
                c = utf8::decode_with_length_slice(bytes).1;
            }
        }
    }
    PARSER_CURSOR.set_curchr(c);
    c
}
fn peekchr_inner(after_slash: bool) -> i32 {
    if PARSER_CURSOR.curchr() != -1 {
        return PARSER_CURSOR.curchr();
    }
    regparse_with_tail(|bytes| peekchr_in_slice(bytes, after_slash))
}
/// What is known of a place and the Visual area without a look at the text.
enum VisualPlace {
    Outside,
    Inside,
    /// The area is a block, in whose lines the place is.
    Block(VisualBlock),
}
#[derive(Clone, Copy)]
struct VisualBlock {
    top: Position,
    bottom: Position,
    want: i32,
}
/// Where column `col` of the line of the match is. Reads no line.
fn visual_place(rex: &Rex<'_>, col: i32) -> VisualPlace {
    use reovim_base::{
        editor_globals::{VISUAL, visual_active, visual_mode},
        typed_refs::{buf, win},
    };
    let Some(buffer) = reovim_base::live_state::current_buffer() else {
        return VisualPlace::Outside;
    };
    if rex.buffer_ptr() != buffer.as_ptr() || VISUAL.get().line == 0 || !rex.multi {
        return VisualPlace::Outside;
    }
    let Some(window) = rex.live_window() else {
        return VisualPlace::Outside;
    };
    let active = visual_active();
    let (mut top, mut bottom, mode, want) = if active {
        (
            VISUAL.get(),
            window.read(win::CURSOR),
            visual_mode(),
            window.read(win::CURSWANT),
        )
    } else {
        (
            buffer.read(buf::VISUAL_START),
            buffer.read(buf::VISUAL_END),
            buffer.read(buf::VISUAL_MODE),
            buffer.read(buf::VISUAL_CURSWANT),
        )
    };
    if (top.line, top.col) >= (bottom.line, bottom.col) {
        core::mem::swap(&mut top, &mut bottom);
    }
    if !active {
        bottom.line = bottom.line.min(buffer.line_count());
    }
    let line = rex.line_number + rex.first;
    if line < top.line || line > bottom.line {
        return VisualPlace::Outside;
    }
    if mode == 118 {
        let past = i32::from(!selection_is_exclusive());
        if line == top.line && col < top.col || line == bottom.line && col >= bottom.col + past {
            return VisualPlace::Outside;
        }
    } else if mode == 22 {
        return VisualPlace::Block(VisualBlock { top, bottom, want });
    }
    VisualPlace::Inside
}
fn selection_is_exclusive() -> bool {
    reovim_base::option_values::SELECTION.first_byte() == b'e'
}
/// Whether column `col` of the line of the match is in the block. Reads lines.
fn in_visual_block(rex: &mut Rex<'_>, col: i32, block: &VisualBlock) -> bool {
    use crate::upcalls::{reovim_upcall_l5c_text_cells, reovim_upcall_l5c_vvcols};
    let Some(window) = rex.live_window() else {
        return false;
    };
    let VisualBlock {
        mut top,
        mut bottom,
        want,
    } = *block;
    let (start, end) = reovim_upcall_l5c_vvcols(window, &mut top);
    let (start2, end2) = reovim_upcall_l5c_vvcols(window, &mut bottom);
    let start = start.min(start2);
    let end = if top.col == i32::MAX || bottom.col == i32::MAX || want == i32::MAX {
        i32::MAX
    } else {
        end.max(end2)
    };
    let cells = with_line(rex, |rex, line| {
        reovim_upcall_l5c_text_cells(window, rex.first + rex.line_number, line, col)
    });
    cells >= start && cells <= end - i32::from(selection_is_exclusive())
}
fn reg_match_visual(rex: &mut Rex<'_>) -> bool {
    let col = rex.column();
    match visual_place(rex, col) {
        VisualPlace::Outside => false,
        VisualPlace::Inside => true,
        VisualPlace::Block(block) => {
            let inside = in_visual_block(rex, col, &block);
            rex.line = line(rex, rex.line_number);
            rex.input = rex.line.wrapping_offset(col as isize);
            inside
        }
    }
}

fn report_re_switch(pattern: Option<&core::ffi::CStr>) {
    let Some(pat) = pattern else {
        return;
    };
    if verbose_level() > 0 {
        switch_message(pat);
    }
}
/// Pure Safe Rust check for whether `'cpoptions'` includes `'l'` (literal backslash in `[]`).
pub fn cpo_has_literal_backslash(cpo: &[u8]) -> bool {
    cpo.contains(&b'l')
}

fn cpo_literal() -> bool {
    cpo_has_literal_backslash(reovim_base::option_values::CPOPTIONS.read().to_bytes())
}

/// Live option key for callers retaining a compiled program with fixed flags.
pub fn compile_options_key() -> RegexCompileKey {
    reovim_base::globals_retired::regex_compile_options_key()
}

#[derive(Debug, PartialEq, Eq)]
enum RegexEngineDirective {
    None,
    Select { engine: i32, advance: usize },
    Invalid,
}

/// Parses a leading `\%#=N` regex engine selector directive (`0`, `1`, or `2`).
#[inline]
fn parse_regex_engine_directive(expr: &[u8]) -> RegexEngineDirective {
    if !expr.starts_with(b"\\%#=") {
        return RegexEngineDirective::None;
    }
    match expr.get(4).copied() {
        Some(b @ b'0'..=b'2') => RegexEngineDirective::Select {
            engine: i32::from(b - b'0'),
            advance: 5,
        },
        _ => RegexEngineDirective::Invalid,
    }
}

fn vim_regcomp(pattern: &CStr, flags: i32) -> Option<Program> {
    // SAFETY: Caller upholds the regex engine pointer and lifetime invariants.
    unsafe {
        // Synchronize all compiler-visible global/TLS state so a warm `ProgCache` hit
        // produces the exact same observable side effects as a cold `vim_regcomp()` miss
        // (including the buffer of `submatch()` during reentrant `:s/\=.../g` + `nvim_buf_call`).
        let sync_warm_hit =
            |prog: &Compiled, flags: i32, options: RegexCompileKey, had_eol_val: i32| {
                submatch_in_current_buffer();
                compiler_engine_set(prog.engine_number);
                had_eol_set(had_eol_val);
                reg_magic_set(if flags & 1 != 0 { 3 } else { 2 });
                reg_string_set(flags & 2);
                reg_strict_set(flags & 4);
                reg_cpo_lit_set(i32::from(options.cpo_literal));
                re_has_z_set(0);
                set_regex_program_embeds_state(false);
                regflags_set(prog.flags);
            };
        let mut expr = pattern.as_ptr().cast::<u8>();
        let pat_bytes = pattern.to_bytes();
        let options = compile_options_key();
        let extmatch = extmatch_flags_get();
        let can_cache = extmatch == 0 && verbose_level() == 0;
        if can_cache && let Some((cached_prog, had_eol)) = cache::lookup(pat_bytes, flags, options)
        {
            sync_warm_hit(cached_prog.compiled(), flags, options, had_eol);
            return Some(cached_prog);
        }
        compiler_engine_set(options.engine);
        match parse_regex_engine_directive(pat_bytes) {
            RegexEngineDirective::None => {}
            RegexEngineDirective::Select { engine, advance } => {
                compiler_engine_set(engine);
                expr = expr.add(advance);
            }
            RegexEngineDirective::Invalid => {
                emsg_cstr(c"E864: \\%#= can only be followed by 0, 1, or 2. The automatic engine will be used ");
                compiler_engine_set(0);
            }
        }
        submatch_in_current_buffer();
        let errors = reovim_base::editor_globals::called_emsg();
        REGCOMP_COUNT.fetch_add(1, Ordering::Relaxed);
        let mut code = if compiler_engine_get() != 1 {
            nfa::nfa_regcomp(
                expr.cast_mut(),
                flags + if compiler_engine_get() == 0 { 8 } else { 0 },
            )
        } else {
            bt::bt_regcomp(expr.cast_mut(), flags)
        };
        if code.is_none()
            && compiler_engine_get() == 0
            && reovim_base::editor_globals::called_emsg() == errors
        {
            compiler_engine_set(1);
            report_re_switch(Some(CStr::from_ptr(expr.cast())));
            code = bt::bt_regcomp(expr.cast_mut(), flags);
        }
        let (prog_flags, code) = code?;
        let prog = Program::new(Compiled {
            flags: prog_flags,
            engine_number: compiler_engine_get(),
            re_flags: flags,
            in_use: Cell::new(false),
            code,
        });
        if can_cache && re_has_z_get() == 0 && !regex_program_embeds_state() {
            cache::insert(pat_bytes, flags, options, prog.clone(), had_eol_get());
        }
        Some(prog)
    }
}
/// The pattern to compile again for the old engine when an execution of `prog` gave `result`:
/// the engine chosen for the pattern gave up because it needs too many states.
fn pattern_to_retry(prog: &Compiled, result: i32) -> Option<&CString> {
    match &prog.code {
        Code::Nfa(nfa) if prog.engine_number == 0 && result == -1 => Some(&nfa.pattern),
        _ => None,
    }
}
/// `prog` is another program afterwards when the match went over to the other engine. `col` is in
/// `line`.
fn vim_regexec_string(
    m: &mut Match,
    prog: &mut Option<Program>,
    line: &CStr,
    col: i32,
    nl: bool,
) -> bool {
    let Some(compiled) = prog.as_ref().map(Program::compiled) else {
        return false;
    };
    if compiled.in_use.replace(true) {
        recursive_error();
        return false;
    }
    m.text = line.as_ptr().cast();
    let mut result = execute(Rex::in_string(compiled, m, line, nl), compiled, col).lines;
    compiled.in_use.set(false);
    if let Some(pattern) = pattern_to_retry(compiled, result) {
        let _submatch_buffer = SubmatchBufferGuard::enter();
        let option = reovim_base::option_values::REGEXPENGINE.get();
        reovim_base::option_values::REGEXPENGINE.set(1);
        report_re_switch(Some(pattern));
        let retry = vim_regcomp(pattern, compiled.re_flags);
        if let Some(retry) = &retry {
            let retry = retry.compiled();
            retry.in_use.set(true);
            result = execute(Rex::in_string(retry, m, line, nl), retry, col).lines;
            retry.in_use.set(false);
        }
        *prog = retry;
        reovim_base::option_values::REGEXPENGINE.set(option);
    }
    result > 0
}
/// Runs the engine of `prog` on the match that `rex` is set up for.
#[inline]
fn execute(mut rex: Rex<'_>, prog: &Compiled, col: i32) -> Found {
    if rex.multi && matches!(prog.code, Code::Bt(_)) {
        rex.line = line(&rex, 0);
    }
    let lines = match &prog.code {
        Code::Nfa(nfa) => nfa_regexec_both(&mut rex, nfa, col),
        Code::Bt(bt) => bt::bt_regexec_both(&mut rex, bt, col),
    };
    Found {
        lines,
        timed_out: rex.timed_out,
    }
}
#[inline]
fn execute_multi(
    prog: &Compiled,
    m: &mut MultiMatch,
    place: Place<'_>,
    deadline: Option<u64>,
) -> Found {
    let mut rex = Rex::in_lines(prog, m, place);
    rex.deadline = deadline;
    if place.col > 0 && place.col > line_len(&rex, 0) {
        return Found::default();
    }
    execute(rex, prog, place.col.max(0))
}
fn vim_regexec_multi(
    m: &mut MultiMatch,
    prog: &mut Option<Program>,
    place: Place<'_>,
    deadline: Option<u64>,
) -> Found {
    let Some(compiled) = prog.as_ref().map(Program::compiled) else {
        return Found::default();
    };
    if compiled.in_use.replace(true) {
        recursive_error();
        return Found::default();
    }
    let mut result = execute_multi(compiled, m, place, deadline);
    compiled.in_use.set(false);
    if let Some(pattern) = pattern_to_retry(compiled, result.lines) {
        let _submatch_buffer = SubmatchBufferGuard::enter();
        let option = reovim_base::option_values::REGEXPENGINE.get();
        reovim_base::option_values::REGEXPENGINE.set(1);
        report_re_switch(Some(pattern));
        extmatch_flags_set(3);
        let retry = vim_regcomp(pattern, compiled.re_flags);
        extmatch_flags_set(0);
        if let Some(retry) = retry {
            retry.compiled().in_use.set(true);
            result = execute_multi(retry.compiled(), m, place, deadline);
            retry.compiled().in_use.set(false);
            *prog = Some(retry);
        }
        reovim_base::option_values::REGEXPENGINE.set(option);
    }
    result.lines = result.lines.max(0);
    result
}
/// Lends line `n` of `buf` to `read`. The line is valid until the next one is read, which `read` may
/// not do.
fn with_buffer_line<R: Default>(
    buf: LiveBuffer<'_>,
    n: i32,
    mut read: impl FnMut(&[u8]) -> R,
) -> R {
    let mut result = R::default();
    crate::upcalls::reovim_upcall_l2s_ml_with_line(buf, n, &mut |line| result = read(line));
    result
}
/// Runs `read` on line `n` of the match that `submatch()` asks for, which is empty when there is no
/// such line now. A callback can leave another buffer there than that of the match, as in nvim.
fn with_submatch_line<R: Default>(rsm: &SubMatch, n: i32, mut read: impl FnMut(&[u8]) -> R) -> R {
    let buf = SUBMATCH_BUFFER.get().and_then(BufferRef::live);
    match buf {
        Some(buf) if rsm.first + n >= 1 && n <= rsm.maxline => {
            with_buffer_line(buf, rsm.first + n, |line| read(stored_text(line)))
        }
        _ => read(b""),
    }
}
/// The text from `start` of a line up to `end`, or up to the end of the line when that is before
/// `start`.
fn part_of_line(line: &[u8], start: i32, end: i32) -> &[u8] {
    let text = line.get(start as usize..).unwrap_or_default();
    let len = group_len(start as usize, end as usize, || text.len());
    &text[..len.min(text.len())]
}
/// Runs `read` on the text of a group that is in one line. When the callback left a buffer with a
/// shorter line, the start can lie past its end. nvim then reads on in the block of the file, where
/// line `n - 1` is stored behind line `n`.
fn with_group_in_line<R: Default>(
    rsm: &SubMatch,
    start: Pos,
    end: i32,
    mut read: impl FnMut(&[u8]) -> R,
) -> R {
    let Pos { mut line, mut col } = start;
    let mut end = end;
    while rsm.first + line >= 1 {
        let mut stored = 0;
        let result = with_submatch_line(rsm, line, |text| {
            stored = text.len() as i32 + 1;
            (col < stored).then(|| read(part_of_line(text, col, end)))
        });
        if let Some(result) = result {
            return result;
        }
        line -= 1;
        col -= stored;
        end -= stored;
    }
    read(b"")
}
fn reg_submatch(no: i32) -> *mut u8 {
    if !can_submatch_get() || no < 0 {
        return ptr::null_mut();
    }
    let n = no as usize;
    let rsm = rsm_get();
    if !rsm.single.is_null() {
        // SAFETY: the match and its text are kept while the replacement is evaluated, and the
        // groups are in the text.
        return unsafe {
            let m = &*rsm.single;
            m.range(n).map_or(ptr::null_mut(), |(start, end)| {
                let s = m.text.add(start);
                let len = group_len(start, end, || garray::string_len(s));
                duplicate(core::slice::from_raw_parts(s, len))
            })
        };
    }
    // SAFETY: the match is kept while the replacement is evaluated.
    let (start, end) = unsafe { ((*rsm.multi).start[n], (*rsm.multi).end[n]) };
    if start.line < 0 || end.line < 0 || rsm.first + start.line < 1 {
        return ptr::null_mut();
    }
    if start.line != end.line {
        return duplicate(&submatch_lines(&rsm, start, end));
    }
    let mut copy = ptr::null_mut();
    with_group_in_line(&rsm, start, end.col, |text| copy = duplicate(text));
    copy
}
/// Text between match positions in two different lines, joined by NL. A group that ends in an
/// earlier line takes the line after its start as the last one, as in nvim.
fn submatch_lines(rsm: &SubMatch, start: Pos, end: Pos) -> Vec<u8> {
    let last = end.line.max(start.line + 1);
    let mut text = Vec::new();
    for number in start.line..=last {
        with_submatch_line(rsm, number, |line| {
            let from = if number == start.line {
                start.col as usize
            } else {
                0
            };
            let to = if number == last {
                line.len().min(end.col as usize)
            } else {
                line.len()
            };
            text.extend_from_slice(line.get(from..to).unwrap_or_default());
        });
        if number < last {
            text.push(b'\n');
        }
    }
    text
}
fn reg_submatch_list(no: i32) -> *mut c_void {
    if !can_submatch_get() || no < 0 {
        return ptr::null_mut();
    }
    let n = no as usize;
    let rsm = rsm_get();
    // SAFETY: the match is kept while the replacement is evaluated.
    let (start, end) = unsafe {
        if rsm.single.is_null() {
            ((*rsm.multi).start[n], (*rsm.multi).end[n])
        } else {
            ((*rsm.single).start[n], (*rsm.single).end[n])
        }
    };
    if start.line < 0 || end.line < 0 {
        return ptr::null_mut();
    }
    // SAFETY: the list is new, and each text is valid for its length.
    unsafe {
        let list = regex_tv_list_alloc(i64::from(end.line - start.line + 1));
        let append = |text: &[u8]| {
            regex_tv_list_append_string(list, text.as_ptr(), text.len() as isize);
        };
        if !rsm.single.is_null() {
            let s = (*rsm.single).text.add(start.col as usize);
            regex_tv_list_append_string(list, s, (end.col - start.col) as isize);
        } else if start.line == end.line {
            with_group_in_line(&rsm, start, end.col, append);
        } else {
            with_submatch_line(&rsm, start.line, |line| {
                append(line.get(start.col as usize..).unwrap_or_default());
            });
            for number in start.line + 1..end.line {
                with_submatch_line(&rsm, number, append);
            }
            with_submatch_line(&rsm, end.line, |line| {
                append(&line[..line.len().min(end.col as usize)]);
            });
        }
        list
    }
}
/// `reg_submatch()`: an owned copy of submatch `no`, or null.
pub extern "C" fn reovim_reg_submatch(no: i32) -> *mut u8 {
    reg_submatch(no)
}
/// `reg_submatch_list()`: a new list with the lines of submatch `no`, or null.
pub extern "C" fn reovim_reg_submatch_list_raw(no: i32) -> *mut c_void {
    reg_submatch_list(no)
}
#[derive(Debug, PartialEq, Eq)]
struct RegtildeTooLong;

/// Pure Safe Rust single-pass O(N) expansion of `~` (when `magic`) or `\~` (when `!magic`)
/// in a substitution string.
///
/// Returns:
/// - `Ok(None)` when no unescaped tilde token occurs (zero allocation).
/// - `Ok(Some(expanded))` when at least one tilde token was expanded.
/// - `Err(RegtildeTooLong)` when the expanded length would exceed `i32::MAX`.
fn expand_regtilde_bytes(
    source: &[u8],
    prev_sub: &[u8],
    magic: bool,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> Result<Option<Vec<u8>>, RegtildeTooLong> {
    let tilde: &[u8] = if magic { b"~" } else { b"\\~" };
    let mut out: Option<Vec<u8>> = None;
    let mut i = 0usize;
    while i < source.len() {
        if source[i..].starts_with(tilde) {
            let buf = out.get_or_insert_with(|| {
                let mut v = Vec::with_capacity(source.len().saturating_add(prev_sub.len()));
                v.extend_from_slice(&source[..i]);
                v
            });
            let remaining = source.len() - (i + tilde.len());
            let projected = buf
                .len()
                .saturating_add(prev_sub.len())
                .saturating_add(remaining);
            if projected > i32::MAX as usize {
                return Err(RegtildeTooLong);
            }
            buf.extend_from_slice(prev_sub);
            i += tilde.len();
        } else {
            let start = i;
            if source[i] == b'\\' && i + 1 < source.len() {
                i += 1;
            }
            let step = cluster_len(&source[i..]).max(1).min(source.len() - i);
            i += step;
            if let Some(buf) = out.as_mut() {
                buf.extend_from_slice(&source[start..i]);
            }
        }
    }
    Ok(out)
}

/// Whether a `:substitute` with a new text ran before, so that `~` stands for something.
pub fn has_previous_replacement() -> bool {
    with_previous_sub(|previous| previous.is_some())
}

/// `source` with each `~` (`\\~` without `magic`) replaced by the previous new text, or `None` when it
/// has none or the result is too long, which is reported. Unless this is for a `preview`, the result
/// is the previous new text from now on.
pub fn expand_tildes(source: &CStr, magic: bool, preview: bool) -> Option<CString> {
    let source = source.to_bytes();
    let arabic = arabic_enabled();
    let expanded = with_previous_sub(|previous| {
        expand_regtilde_bytes(source, previous.unwrap_or_default(), magic, |rest| {
            cluster_slice(rest, arabic)
        })
    });
    let Ok(expanded) = expanded else {
        sub_too_long();
        return None;
    };
    if !preview {
        set_previous_sub(expanded.as_deref().unwrap_or(source));
    }
    expanded.and_then(|text| CString::new(text).ok())
}

fn reg_equi_class(c: i32) {
    if let Some(chars) = equivalence::members(c, false) {
        for &code in chars {
            regmbc(code);
        }
    } else {
        regmbc(c);
    }
}

#[cfg(test)]
mod literal_boundary_tests {
    use super::*;

    #[test]
    fn byte_fast_path_never_accepts_a_truncated_character() {
        let mut seed = 0x6e656f76696du64;
        for _ in 0..100_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let len = (seed as usize % 6) + 1;
            let mut pattern = [0u8; 7];
            let mut input = [0u8; 14];
            for i in 0..len {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                pattern[i] = ((seed >> 32) as u8).max(1);
                input[i] = pattern[i];
            }
            for byte in &mut input[len..len + 6] {
                *byte = 0x80;
            }
            if complete_literal_tail(&pattern[..len]) {
                let (mut a, mut b) = (0usize, 0usize);
                while pattern[a] != 0 {
                    let (n, c) = utf8::decode_with_length_slice(&pattern[a..]);
                    let (m, d) = utf8::decode_with_length_slice(&input[b..]);
                    assert_eq!(c, d, "pattern={pattern:x?}");
                    a += n;
                    b += m;
                }
            }
        }
        for prefix in [
            b"\xe2".as_slice(),
            b"\xe2\x82",
            b"\xf0\x90\x80",
            b"\xfc\x80\x80\x80\x80",
        ] {
            assert!(!complete_literal_tail(prefix));
        }
    }
}

#[cfg(test)]
mod range_fold_tests {
    use super::{RANGE_FOLD_SCAN_LIMIT, fold_preimages, range_contains_fold};

    /// Synthetic fold with ASCII lowering, many-to-one targets, a fold chain
    /// (not idempotent) and a target that lies outside its preimages' block.
    fn fold(c: i32) -> i32 {
        match c {
            65..=90 => c + 32,
            0x17f => 's' as i32,
            0x212a => 'k' as i32,
            0x400..=0x40f => c + 0x50,
            0x1000 => 0x1001,
            0x1001 => 0x1002,
            0x2000..=0x20ff if c % 3 == 0 => c + 1,
            0x3000..=0x30ff => 0x5555,
            _ => c,
        }
    }

    #[test]
    fn wide_range_fold_matches_member_scan() {
        let table = fold_preimages(fold, 0..0x6000);
        let wide = RANGE_FOLD_SCAN_LIMIT as i32;
        let ranges = [
            (0x41, 0x41 + wide - 1), // scan path
            (0x41, 0x41 + wide),     // first table path width
            (0x100, 0x2200),
            (0x0, 0x5fff),
            (0x1001, 0x1001 + wide),
            (0x1002, 0x1002 + wide),
            (0x3080, 0x3080 + wide),
            (0x5000, 0x5600),
            (0x5556, 0x5556 + wide),
            (10, 5),
        ];
        for &(low, high) in &ranges {
            // The member scan's answer for every input: folds reachable from the range.
            let folds: std::collections::HashSet<i32> = (low..=high).map(fold).collect();
            for c in 0..0x6000 {
                let expected = folds.contains(&fold(c));
                let actual = range_contains_fold(fold, || &table, low, high, c);
                assert_eq!(actual, expected, "range {low:#x}-{high:#x} char {c:#x}");
            }
        }
    }
}

#[cfg(test)]
mod breakcheck_tests {
    #[test]
    fn shared_poll_counter_retains_fast_threshold_and_reset() {
        for initial in [0, 999, 9_998, 9_999, 10_000, 99_999] {
            let mut count = initial;
            let mut polls = 0;
            for _ in 0..20_000 {
                polls += usize::from(super::advance_breakcheck(&mut count));
            }
            assert_eq!(polls, 2);
            assert_eq!(count, if initial < 10_000 { initial } else { 9_999 });
        }
    }
}

#[inline]
pub(crate) fn maxmem_value() -> i64 {
    reovim_base::option_values::MAXMEMPATTERN.get()
}

// File-scope state of the retired regexp.c.
static REGNPAR: AtomicI32 = AtomicI32::new(0);
static REGNZPAR: AtomicI32 = AtomicI32::new(0);
static RE_HAS_Z: AtomicI32 = AtomicI32::new(0);
static REG_MAGIC: AtomicI32 = AtomicI32::new(0);
static REG_STRING: AtomicI32 = AtomicI32::new(0);
static REG_STRICT: AtomicI32 = AtomicI32::new(0);
static NUM_COMPLEX_BRACES: AtomicI32 = AtomicI32::new(0);
static REG_TOOLONG: AtomicI32 = AtomicI32::new(0);
static NFA_LL_INDEX: AtomicI32 = AtomicI32::new(0);
static WANTS_NFA: AtomicBool = AtomicBool::new(false);
static REG_CPO_LIT: AtomicI32 = AtomicI32::new(0);
static PATTERN_BACKREF: AtomicI32 = AtomicI32::new(0);
static PATTERN_ZEND: AtomicI32 = AtomicI32::new(0);
static REGFLAGS: AtomicU32 = AtomicU32::new(0);
static HAD_ENDBRACE: AtomicU16 = AtomicU16::new(0);
static CLASS_TAB: [i16; 256] = build_class_tab();
static REOVIM_BREAKCHECK_COUNT: AtomicI32 = AtomicI32::new(0);
static REGEXP_ENGINE: AtomicI32 = AtomicI32::new(0);
static REOVIM_NFA_MATCH: AtomicI32 = AtomicI32::new(0);
static CAN_F_SUBMATCH: AtomicBool = AtomicBool::new(false);
static NFA_RE_FLAGS: AtomicI32 = AtomicI32::new(0);
static REOVIM_SUB_NESTING: AtomicI32 = AtomicI32::new(0);
static ONE_EXACTLY: AtomicI32 = AtomicI32::new(0);
static BL_MINVAL: AtomicI64 = AtomicI64::new(0);
static BL_MAXVAL: AtomicI64 = AtomicI64::new(0);

thread_local! {
    static HAD_EOL: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
    static RC_DID_EMSG: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    /// The buffer whose lines `submatch()` gives.
    static SUBMATCH_BUFFER: Cell<Option<BufferRef>> = const { Cell::new(None) };
    static RSM: core::cell::Cell<SubMatch> = const { core::cell::Cell::new(SubMatch::zeroed()) };
    static RE_EXTMATCH_IN: core::cell::RefCell<Option<Rc<ExtMatch>>> =
        const { core::cell::RefCell::new(None) };
    static RE_EXTMATCH_OUT: core::cell::RefCell<Option<Rc<ExtMatch>>> =
        const { core::cell::RefCell::new(None) };
    static REG_DO_EXTMATCH: core::cell::Cell<i32> = const { core::cell::Cell::new(0) };
}

static META_FLAGS: [u8; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1,
    1, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 0, 1, 1, 0, 0, 0, 1,
    0, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 1, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 0, 1, 0,
];

static DECOMP_TABLE: [[i32; 3]; 48] = [
    [0x5e2, 0, 0],
    [0x5d0, 0, 0],
    [0x5d3, 0, 0],
    [0x5d4, 0, 0],
    [0x5db, 0, 0],
    [0x5dc, 0, 0],
    [0x5dd, 0, 0],
    [0x5e8, 0, 0],
    [0x5ea, 0, 0],
    [b'+' as i32, 0, 0],
    [0x5e9, 0x5c1, 0],
    [0x5e9, 0x5c2, 0],
    [0x5e9, 0x5c1, 0x5bc],
    [0x5e9, 0x5c2, 0x5bc],
    [0x5d0, 0x5b7, 0],
    [0x5d0, 0x5b8, 0],
    [0x5d0, 0x5b4, 0],
    [0x5d1, 0x5bc, 0],
    [0x5d2, 0x5bc, 0],
    [0x5d3, 0x5bc, 0],
    [0x5d4, 0x5bc, 0],
    [0x5d5, 0x5bc, 0],
    [0x5d6, 0x5bc, 0],
    [0xfb37, 0, 0],
    [0x5d8, 0x5bc, 0],
    [0x5d9, 0x5bc, 0],
    [0x5da, 0x5bc, 0],
    [0x5db, 0x5bc, 0],
    [0x5dc, 0x5bc, 0],
    [0xfb3d, 0, 0],
    [0x5de, 0x5bc, 0],
    [0xfb3f, 0, 0],
    [0x5e0, 0x5bc, 0],
    [0x5e1, 0x5bc, 0],
    [0xfb42, 0, 0],
    [0x5e3, 0x5bc, 0],
    [0x5e4, 0x5bc, 0],
    [0xfb45, 0, 0],
    [0x5e6, 0x5bc, 0],
    [0x5e7, 0x5bc, 0],
    [0x5e8, 0x5bc, 0],
    [0x5e9, 0x5bc, 0],
    [0x5ea, 0x5bc, 0],
    [0x5d5, 0x5b9, 0],
    [0x5d1, 0x5bf, 0],
    [0x5db, 0x5bf, 0],
    [0x5e4, 0x5bf, 0],
    [0x5d0, 0x5dc, 0],
];

static REOVIM_REGEX_TOKENS: [i32; 28] = [
    -1008, -1004, -1006, -1005, -1001, -1000, -855, -842, -957, -948, -999, -937, -928, -1024,
    -854, -853, -852, -851, -850, -849, -848, -847, -846, -845, -844, -843, -947, -1023,
];

/// # Safety
/// Returns UTF-8 lead-byte offset of `p` within `base`.
pub unsafe extern "C" fn reovim_regex_head_off(base: *const u8, p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` lies inside NUL-terminated UTF-8 string `base`.
    unsafe { utf_head_off(base, p) }
}
/// # Safety
/// Returns line byte length for `(buf, lnum)`.
pub unsafe extern "C" fn reovim_regex_line_len(buf: *mut c_void, lnum: i32) -> i32 {
    // SAFETY: caller guarantees live `buf` and valid 1-based `lnum`.
    unsafe { regex_line_len(buf, lnum) }
}
/// 'iskeyword' of `buf`, a bit for each byte.
#[inline(always)]
fn keywords_of(buf: Option<LiveBuffer<'_>>) -> [u64; 4] {
    buf.map_or([0; 4], |buf| {
        buf.read(reovim_base::typed_refs::buf::CHARTAB)
    })
}
/// `vim_iswordc_tab()`.
#[inline]
fn is_keyword(keywords: &[u64; 4], c: i32) -> bool {
    unicode::isword_with(c, keywords, reovim_base::utf8proc::unicode_property_bits)
}
/// Pure Safe Rust ASCII character class lookup (`0` whitespace/NUL, `2` word, `1` other).
#[inline]
const fn classify_ascii_regex_class(b0: u8, chartab_words: &[u64; 2]) -> i32 {
    if b0 == 0 || b0 == b' ' || b0 == b'\t' {
        return 0;
    }
    let word = (chartab_words[(b0 >> 6) as usize] & (1u64 << (b0 & 63))) != 0;
    if word { 2 } else { 1 }
}

pub(crate) fn reovim_regex_class(p: *const u8, buf: *const c_void) -> i32 {
    // SAFETY: `buf` is a live buffer with a chartab; `p` is NUL-terminated.
    unsafe {
        let chartab = buf
            .cast::<u8>()
            .add(reovim_base::typed_refs::buf::CHARTAB.offset())
            .cast::<u64>();
        let b0 = *p;
        if b0 < 0x80 {
            let words = &*chartab.cast::<[u64; 2]>();
            return classify_ascii_regex_class(b0, words);
        }
        // No character has more than six bytes.
        let text = core::slice::from_raw_parts(p, reovim_base::libc_ext::strnlen(p.cast(), 6));
        unicode::mb_class_slice(
            text,
            &*chartab.cast::<[u64; 4]>(),
            reovim_base::utf8proc::unicode_property_bits,
        )
    }
}
/// Whether `c` is a character of 'isfname'.
pub extern "C" fn reovim_regex_is_file(c: i32) -> bool {
    regex_is_file(c)
}

/// Pure Safe Rust backslash-escaping for evaluated regex substitution strings (`\=`),
/// doubling every standalone `\` byte that is not part of a multibyte grapheme cluster.
pub(crate) fn escape_backslash_bytes(src: &[u8], arabic: bool) -> Vec<u8> {
    let needs_escape = |pos: usize, b: u8| {
        b == b'\\'
            && (src.get(pos + 1).copied().unwrap_or(0) < 128
                || cluster_slice(&src[pos..], arabic) == 1)
    };
    let extra = src
        .iter()
        .enumerate()
        .filter(|&(pos, &b)| needs_escape(pos, b))
        .count();
    let mut out = Vec::with_capacity(src.len() + extra);
    if extra == 0 {
        out.extend_from_slice(src);
        return out;
    }
    for (pos, &b) in src.iter().enumerate() {
        if needs_escape(pos, b) {
            out.push(b'\\');
        }
        out.push(b);
    }
    out
}

pub extern "C" fn entry_free_regexp_stuff() {
    boundaries::reovim_regex_free_scratch();
}
/// SIMD-accelerated per-line pre-filter extracted from a compiled `NfaProgram`.
///
/// When `SearchFastFilter::from_multi_match` returns `Some`, a buffer line slice `&line[col..len]`
/// cannot match the regex unless `line_may_match` returns `true`. Returning `true` still delegates
/// to `reovim_vim_regexec_multi`, preserving every Vim match semantic bit-for-bit.
#[derive(Clone)]
pub struct SearchFastFilter {
    prog: Program,
    first: u8,
    tail: Box<[u8]>,
    ic: bool,
    first_ic: bool,
    stop_non_ascii: bool,
    anchored: bool,
    must_lit: [u8; 64],
    must_lit_len: u8,
    scan: LiteralScan,
}

impl SearchFastFilter {
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn from_nfa_fields(
        prog: Program,
        anchored: i32,
        first: i32,
        flags: u32,
        caller_ic: bool,
        text: &[u8],
        text_is_ascii: bool,
        must_lit: [u8; 64],
        must_lit_len: u8,
    ) -> Option<Self> {
        if flags & 8 != 0 || !(1..128).contains(&first) || first == i32::from(b'\n') {
            return None;
        }
        let ic = if flags & 1 != 0 {
            true
        } else if flags & 2 != 0 {
            false
        } else {
            caller_ic
        };
        let first_byte = first as u8;
        let is_anchored = anchored != 0;
        let (eff_lit, eff_len) = if must_lit_len > 0 {
            (must_lit, must_lit_len)
        } else {
            let mut b = [0u8; 64];
            b[0] = first_byte;
            (b, 1)
        };
        let first_ic = ic && first_byte.is_ascii_alphabetic();
        let eff_first = if first_ic {
            first_byte | 0x20
        } else {
            first_byte
        };
        let stop_non_ascii = first_ic && matches!(eff_first, b'k' | b's');
        let tail = if !text.is_empty() && text_is_ascii {
            Box::from(text)
        } else {
            Box::default()
        };
        Some(Self {
            prog,
            first: eff_first,
            tail,
            ic,
            first_ic,
            stop_non_ascii,
            anchored: is_anchored,
            must_lit: eff_lit,
            must_lit_len: eff_len,
            scan: LiteralScan::new(&eff_lit[..usize::from(eff_len)], ic),
        })
    }

    /// Walks the linear prefix of a compiled `NfaProgram` starting at `start`, skipping leading
    /// single-edge zero-width tokens (`^`, `\%^`, `MOPEN`, `\zs`, `\<`, etc.), and collects the
    /// guaranteed ASCII literal prefix (stopping at the first branch, quantifier, lookaround,
    /// non-ASCII char, or newline). Sound by construction for all magic/nomagic/cpo modes.
    fn extract_nfa_prefix_literal(start: Option<StateRef<'_>>) -> ([u8; 64], u8) {
        let mut out = [0u8; 64];
        let mut len = 0usize;
        let mut p = start;
        let mut steps = 0usize;
        while let Some(st) = p {
            if steps >= 64 {
                break;
            }
            steps += 1;
            if zero_width(st.c, false) {
                p = st.next();
            } else {
                break;
            }
        }
        while let Some(st) = p {
            if len >= out.len() {
                break;
            }
            let c = st.c;
            if (1..128).contains(&c) && c != i32::from(b'\n') {
                out[len] = c as u8;
                len += 1;
                p = st.next();
            } else {
                break;
            }
        }
        (out, len as u8)
    }

    pub fn from_multi_match(matched: &MultiMatch) -> Option<Self> {
        let prog = matched.prog.as_ref()?;
        let compiled = prog.compiled();
        let Code::Nfa(nfa) = &compiled.code else {
            return None;
        };
        let text = nfa.text.as_deref().map_or(&[][..], CStr::to_bytes);
        let (must_lit, must_lit_len) = Self::extract_nfa_prefix_literal(nfa.states.get(nfa.start));
        Self::from_nfa_fields(
            prog.clone(),
            i32::from(nfa.anchored),
            nfa.first,
            compiled.flags,
            matched.ic != 0,
            text,
            !text.is_empty() && text.is_ascii(),
            must_lit,
            must_lit_len,
        )
    }

    /// Whether the filter was made for the program that `matched` has now.
    #[inline(always)]
    pub fn is_for(&self, matched: &MultiMatch) -> bool {
        matched.prog.as_ref().is_some_and(|prog| self.prog.is(prog))
    }

    /// Returns `(needle, ignore_case)` guaranteed by the compiled `NfaProgram` to appear on any
    /// matching line (covering `NfaProgram::text`, linear NFA literal prefixes, `first` byte, and
    /// anchored `^` patterns).
    #[inline]
    pub fn must_contain_literal(&self) -> Option<(&[u8], bool)> {
        if self.must_lit_len > 0 {
            Some((&self.must_lit[..self.must_lit_len as usize], self.ic))
        } else if !self.tail.is_empty() {
            Some((&self.tail, self.ic))
        } else {
            None
        }
    }

    /// Safe slice-based pre-filter matching `slice` against `self`.
    #[inline]
    fn line_may_match_slice(&self, slice: &[u8], tail: &[u8]) -> bool {
        if self.first_ic {
            let mut pos = 0usize;
            while pos < slice.len() {
                let Some(off) =
                    memchr_ic_ascii_letter(&slice[pos..], self.first, self.stop_non_ascii)
                else {
                    return false;
                };
                let idx = pos + off;
                if slice[idx] >= 128 || tail.is_empty() {
                    return true;
                }
                let rest = &slice[idx + 1..];
                if rest.len() < tail.len() {
                    return false;
                }
                let cand = &rest[..tail.len()];
                if cand.iter().any(|&b| b >= 128) || cand.eq_ignore_ascii_case(tail) {
                    return true;
                }
                pos = idx + 1;
            }
            return false;
        }
        if tail.is_empty() {
            return memchr::memchr(self.first, slice).is_some();
        }
        let need = tail.len() + 1;
        let mut pos = 0usize;
        while slice.len() - pos >= need {
            let search_end = slice.len() - tail.len();
            let Some(off) = memchr::memchr(self.first, &slice[pos..search_end]) else {
                return false;
            };
            let hit = pos + off;
            let cand = &slice[hit + 1..hit + 1 + tail.len()];
            if self.ic {
                if cand.iter().any(|&b| b >= 128) || cand.eq_ignore_ascii_case(tail) {
                    return true;
                }
            } else if cand == tail {
                return true;
            }
            pos = hit + 1;
        }
        false
    }

    /// Returns `false` if `line[col..len]` provably cannot contain a match for `self.prog`.
    ///
    /// # Safety
    /// Caller guarantees `line` is readable for at least `len` bytes.
    #[inline]
    pub unsafe fn line_may_match(&self, line: *const u8, len: usize, col: usize) -> bool {
        if self.anchored && col > 0 {
            return true;
        }
        if col >= len {
            return false;
        }
        // SAFETY: caller guarantees `line` has at least `len` readable bytes.
        let slice = unsafe { core::slice::from_raw_parts(line.add(col), len - col) };
        let is_in = |part: &[u8]| self.line_may_match_slice(part, &self.tail);
        self.scan.may_be_in_line(slice, is_in)
    }
}

#[cfg(test)]
mod rs071_simd_ic_tests {
    use super::*;

    #[test]
    fn memchr_ic_ascii_letter_matches_across_lengths_and_alignments() {
        let mut buf = vec![b'x'; 73];
        assert_eq!(memchr_ic_ascii_letter(&buf, b'f', false), None);
        for pos in [0, 1, 7, 8, 15, 16, 17, 31, 32, 63, 72] {
            buf.fill(b'x');
            buf[pos] = if pos % 2 == 0 { b'f' } else { b'F' };
            assert_eq!(memchr_ic_ascii_letter(&buf, b'f', false), Some(pos));
        }
        let boundary = b"@`[{\x7f\x80\xff";
        for ch in b'a'..=b'z' {
            assert_eq!(memchr_ic_ascii_letter(boundary, ch, false), None);
        }
        let utf8_line = "pre \u{212A}elvin".as_bytes();
        assert_eq!(memchr_ic_ascii_letter(utf8_line, b'k', true), Some(4));
        assert_eq!(memchr_ic_ascii_letter(utf8_line, b'f', false), None);
        for pos in [0, 1, 7, 8, 15, 16, 17, 31, 32, 33, 47, 48, 63, 64, 72] {
            buf.fill(b'x');
            buf[pos] = if pos % 3 == 0 {
                b'k'
            } else if pos % 3 == 1 {
                b'K'
            } else {
                0xE2
            };
            assert_eq!(memchr_ic_ascii_letter(&buf, b'k', true), Some(pos));
        }
        buf.fill(b'x');
        assert_eq!(memchr_ic_ascii_letter(&buf, b'k', true), None);
    }

    #[test]
    fn search_fast_filter_ic_and_exact() {
        let tail = b"oobar";
        let f = SearchFastFilter::from_nfa_fields(
            crate::regex_cache::tests::program(),
            0,
            i32::from(b'f'),
            0,
            true,
            tail,
            true,
            [0u8; 64],
            0,
        )
        .expect("ic filter");
        assert!(f.line_may_match_slice(b"prefix FoObAr suffix", tail));
        assert!(!f.line_may_match_slice(b"prefix foobaz suffix", tail));
        assert!(!f.line_may_match_slice(b"no match at all", tail));

        // #8/20: non-alphabetic first byte ('_') with ic=true must keep ic=true for both
        // must_contain_literal() and line_may_match() (including Unicode fold bytes).
        let mut lit = [0u8; 64];
        lit[..8].copy_from_slice(b"_foo_bar");
        let f_nonalpha = SearchFastFilter::from_nfa_fields(
            crate::regex_cache::tests::program(),
            0,
            i32::from(b'_'),
            0,
            true,
            b"foo_bar",
            true,
            lit,
            8,
        )
        .expect("non-alpha ic filter");
        assert_eq!(
            f_nonalpha.must_contain_literal(),
            Some((&b"_foo_bar"[..], true))
        );
        assert!(f_nonalpha.line_may_match_slice(b"prefix _FOO_BAR99", b"foo_bar"));
        assert!(!f_nonalpha.line_may_match_slice(b"prefix _FOO_BAZ99", b"foo_bar"));
        let kelvin = "x _\u{212A}oo_bar".as_bytes();
        assert!(f_nonalpha.line_may_match_slice(kelvin, b"foo_bar"));
    }

    #[test]
    fn p0_16_single_byte_ascii_codepoint_excludes_u0080() {
        assert!(!super::is_single_byte_ascii_codepoint(-1));
        assert!(!super::is_single_byte_ascii_codepoint(0));
        assert!(super::is_single_byte_ascii_codepoint(1));
        assert!(super::is_single_byte_ascii_codepoint(0x7f));
        assert!(!super::is_single_byte_ascii_codepoint(0x80));
        assert!(!super::is_single_byte_ascii_codepoint(0x81));

        // U+0080 (UTF-8: C2 80) must not match continuation byte 0x80 in À (C3 80) or 가 (EA B0 80).
        assert_eq!(super::find_char_in_slice("À".as_bytes(), 0x80), None);
        assert_eq!(super::find_char_in_slice("가".as_bytes(), 0x80), None);
        assert_eq!(
            super::find_char_in_slice("\u{0080}".as_bytes(), 0x80),
            Some(0)
        );
        assert_eq!(
            super::find_char_in_slice("a\u{007f}b".as_bytes(), 0x7f),
            Some(1)
        );
    }
}

#[cfg(test)]
mod posix_char_class_tests {
    use super::parse_posix_char_class;

    #[test]
    fn parse_posix_char_class_matches_all_19_classes_and_rejects_invalid() {
        let cases: &[(&[u8], i32, usize)] = &[
            (b"[:alnum:]rest", 0, 9),
            (b"[:alpha:]", 1, 9),
            (b"[:blank:]", 2, 9),
            (b"[:cntrl:]", 3, 9),
            (b"[:digit:]", 4, 9),
            (b"[:graph:]", 5, 9),
            (b"[:lower:]", 6, 9),
            (b"[:print:]", 7, 9),
            (b"[:punct:]", 8, 9),
            (b"[:space:]", 9, 9),
            (b"[:upper:]", 10, 9),
            (b"[:xdigit:]", 11, 10),
            (b"[:tab:]", 12, 7),
            (b"[:return:]", 13, 10),
            (b"[:backspace:]", 14, 13),
            (b"[:escape:]", 15, 10),
            (b"[:ident:]", 16, 9),
            (b"[:keyword:]", 17, 11),
            (b"[:fname:]", 18, 9),
        ];
        for &(input, expected_id, expected_len) in cases {
            assert_eq!(
                parse_posix_char_class(input),
                Some((expected_id, expected_len))
            );
        }
        assert_eq!(parse_posix_char_class(b""), None);
        assert_eq!(parse_posix_char_class(b"[digit:]"), None);
        assert_eq!(parse_posix_char_class(b"[:unknown:]"), None);
        assert_eq!(parse_posix_char_class(b"[:digit]"), None);

        assert!(super::has_lookbehind_atom(b"foo\\@<=bar"));
        assert!(super::has_lookbehind_atom(b"@<!"));
        assert!(!super::has_lookbehind_atom(b"@<"));
        assert!(!super::has_lookbehind_atom(b"@>="));
        assert!(!super::has_lookbehind_atom(b""));
    }

    #[test]
    fn expand_regtilde_bytes_handles_magic_nomagic_escapes_and_empty_prev() {
        let ascii_cluster = |_: &[u8]| 1usize;
        // Zero-alloc fast path when no tilde token occurs.
        assert_eq!(
            super::expand_regtilde_bytes(b"hello", b"prev", true, ascii_cluster),
            Ok(None)
        );
        // Magic `~` expands; escaped `\~` is preserved.
        assert_eq!(
            super::expand_regtilde_bytes(b"a~b\\~c~", b"XY", true, ascii_cluster),
            Ok(Some(b"aXYb\\~cXY".to_vec()))
        );
        // Nomagic `\~` expands; bare `~` is preserved.
        assert_eq!(
            super::expand_regtilde_bytes(b"a~b\\~c", b"XY", false, ascii_cluster),
            Ok(Some(b"a~bXYc".to_vec()))
        );
        // Empty previous substitution deletes `~`.
        assert_eq!(
            super::expand_regtilde_bytes(b"~", b"", true, ascii_cluster),
            Ok(Some(Vec::new()))
        );
        assert_eq!(
            super::expand_regtilde_bytes(b"a~b", b"", true, ascii_cluster),
            Ok(Some(b"ab".to_vec()))
        );
    }

    #[test]
    fn classify_ascii_regex_class_matches_vim_chartab_rules() {
        let mut chartab = [0u64; 2];
        chartab[(b'a' >> 6) as usize] |= 1u64 << (b'a' & 63);
        chartab[(b'_' >> 6) as usize] |= 1u64 << (b'_' & 63);
        assert_eq!(super::classify_ascii_regex_class(0, &chartab), 0);
        assert_eq!(super::classify_ascii_regex_class(b' ', &chartab), 0);
        assert_eq!(super::classify_ascii_regex_class(b'\t', &chartab), 0);
        assert_eq!(super::classify_ascii_regex_class(b'a', &chartab), 2);
        assert_eq!(super::classify_ascii_regex_class(b'_', &chartab), 2);
        assert_eq!(super::classify_ascii_regex_class(b'-', &chartab), 1);
    }

    #[test]
    fn parse_regex_engine_directive_and_chartab_lookup() {
        assert_eq!(
            super::parse_regex_engine_directive(b"abc"),
            super::RegexEngineDirective::None
        );
        assert_eq!(
            super::parse_regex_engine_directive(b"\\%#=0foo"),
            super::RegexEngineDirective::Select {
                engine: 0,
                advance: 5
            }
        );
        assert_eq!(
            super::parse_regex_engine_directive(b"\\%#=1foo"),
            super::RegexEngineDirective::Select {
                engine: 1,
                advance: 5
            }
        );
        assert_eq!(
            super::parse_regex_engine_directive(b"\\%#=2foo"),
            super::RegexEngineDirective::Select {
                engine: 2,
                advance: 5
            }
        );
        assert_eq!(
            super::parse_regex_engine_directive(b"\\%#=3foo"),
            super::RegexEngineDirective::Invalid
        );
        assert_eq!(
            super::parse_regex_engine_directive(b"\\%#="),
            super::RegexEngineDirective::Invalid
        );

        let mut words = [0u64; 4];
        words[(0xe9u8 >> 6) as usize] |= 1u64 << (0xe9u8 & 63);
        assert!(super::is_keyword(&words, 0xe9));
        assert!(!super::is_keyword(&words, 0xe8));
    }

    #[test]
    fn class_tab_compile_time_flags_and_sub_nesting_guard() {
        // Octal digits 0..=7 have octal+digit+hex+ident bits (15); 8..=9 drop octal (11).
        assert_eq!(super::class_tab_at(b'0'), 15);
        assert_eq!(super::class_tab_at(b'7'), 15);
        assert_eq!(super::class_tab_at(b'8'), 11);
        assert_eq!(super::class_tab_at(b'9'), 11);
        // Hex lowercase/uppercase vs non-hex letters and underscore.
        assert_eq!(super::class_tab_at(b'a'), 122);
        assert_eq!(super::class_tab_at(b'g'), 120);
        assert_eq!(super::class_tab_at(b'A'), 186);
        assert_eq!(super::class_tab_at(b'G'), 184);
        assert_eq!(super::class_tab_at(b'_'), 24);
        // Space and tab carry the blank bit (256).
        assert!(super::class_tab_has(i32::from(b' '), 256));
        assert!(super::class_tab_has(i32::from(b'\t'), 256));
        assert!(!super::class_tab_has(i32::from(b'x'), 256));
        assert!(!super::class_tab_has(-1, 256));
        assert!(!super::class_tab_has(256, 256));

        // RAII SubNestingGuard increments on enter and restores on drop.
        let base = super::sub_nesting_get();
        {
            let _g1 = super::SubNestingGuard::enter();
            assert_eq!(super::sub_nesting_get(), base + 1);
            {
                let _g2 = super::SubNestingGuard::enter();
                assert_eq!(super::sub_nesting_get(), base + 2);
            }
            assert_eq!(super::sub_nesting_get(), base + 1);
        }
        assert_eq!(super::sub_nesting_get(), base);
    }

    #[test]
    fn previous_sub_and_line_copy_buffer_safe_lifecycle() {
        super::set_previous_sub(b"hello_utf8_\xc3\xa9");
        super::with_previous_sub(|prev| {
            assert_eq!(prev, Some(&b"hello_utf8_\xc3\xa9"[..]));
        });
        super::set_previous_sub(b"");
        super::with_previous_sub(|prev| assert_eq!(prev, None));
        super::clear_previous_sub();

        let mut lcb = super::LineCopyBuffer::new();
        assert!(!lcb.is_current_ptr(core::ptr::null()));
        let p = lcb.copy_nul_terminated(b"abc");
        assert!(lcb.is_current_ptr(p));
        assert_eq!(lcb.buf, b"abc\0");
        lcb.trim_if_large();
        assert!(lcb.is_current_ptr(p));
        let big = vec![b'x'; 450];
        let p2 = lcb.copy_nul_terminated(&big);
        assert!(lcb.is_current_ptr(p2));
        lcb.trim_if_large();
        assert!(lcb.buf.is_empty());
        lcb.clear();
        assert!(lcb.buf.is_empty());
    }

    #[test]
    fn parser_cursor_had_endbrace_and_complex_brace_slots() {
        let cursor = super::ParserCursor::new();
        cursor.reset();
        assert_eq!(cursor.curchr(), -1);
        assert_eq!(cursor.at_start(), 1);
        cursor.set_curchr(b'a' as i32);
        cursor.advance(2);
        assert_eq!(cursor.prevchr(), b'a' as i32);
        assert_eq!(cursor.at_start(), 0);
        assert_eq!(cursor.prev_at_start(), 1);
        let snap = cursor.snapshot(0, 3);
        assert_eq!(snap.groups, 3);
        assert_eq!(cursor.unget(), 2);
        assert_eq!(cursor.curchr(), b'a' as i32);
        assert_eq!(cursor.at_start(), 1);
        cursor.restore(&snap);
        assert_eq!(cursor.prevchr(), b'a' as i32);

        super::had_endbrace_clear();
        assert!(!super::had_endbrace_has(3));
        super::had_endbrace_set(3);
        assert!(super::had_endbrace_has(3));
        assert!(!super::had_endbrace_has(10));
        super::had_endbrace_clear();

        let braces = super::ComplexBraceSlots::new();
        braces.init(2, 1, 4);
        assert_eq!(braces.inc_and_bounds(2), (1, 1, 4));
        assert_eq!(braces.inc_and_bounds(2), (2, 1, 4));
        braces.dec(2);
        assert_eq!(braces.inc_and_bounds(2), (2, 1, 4));
    }

    #[test]
    fn backpos_stack_zsubmatches_and_behind_pos_safe_state() {
        let mut stack = super::BackposStack::new();
        assert_eq!(stack.len(), 0);
        let s1 = super::Saved {
            pos: super::Pos { line: 1, col: 2 },
            len: 0,
        };
        let s2 = super::Saved {
            pos: super::Pos { line: 3, col: 4 },
            len: 1,
        };
        let key1 = core::ptr::without_provenance_mut::<u8>(0x100);
        let key2 = core::ptr::without_provenance_mut::<u8>(0x200);
        assert!(stack.find_saved(key1).is_none());
        stack.set_or_push(None, key1, s1);
        stack.set_or_push(None, key2, s2);
        assert_eq!(stack.len(), 2);
        let (idx, found) = stack.find_saved(key1).expect("key1 present");
        assert_eq!(idx, 0);
        assert_eq!(found.len, 0);
        stack.set_or_push(Some(idx), key1, s2);
        assert_eq!(stack.find_saved(key1).expect("updated").1.len, 1);
        stack.truncate(1);
        assert_eq!(stack.len(), 1);
        assert!(stack.find_saved(key2).is_none());
        stack.reset();
        assert_eq!(stack.len(), 0);
        stack.clear();
        assert_eq!(stack.entries.capacity(), 0);

        let mut z = super::ZSubmatches::new();
        z.clear();
        assert_eq!(z.get_pos(false, 0).line, -1);
        assert_eq!(z.get_pos(true, 9).col, -1);
        let prev = z.swap_pos(false, 2, super::Pos { line: 5, col: 7 });
        assert_eq!(prev.line, -1);
        assert_eq!(z.get_pos(false, 2).line, 5);
        assert_eq!(z.get_pos(false, 2).col, 7);
        z.set_pos(false, 2, prev);
        assert_eq!(z.get_pos(false, 2).line, -1);
        super::behind_pos_set(s2);
        assert_eq!(super::behind_pos_get().len, 1);
        super::behind_pos_set(super::Saved::zeroed());

        super::bt_code_clear();
        super::regc(0xab);
        assert_eq!(super::bt_code_byte(0), 0xab);
        super::bt_code_clear();

        super::regparse_init(b"abcdef");
        assert_eq!(super::regparse_pos(), 0);
        super::regparse_advance(2);
        assert_eq!(super::regparse_pos(), 2);
        assert_eq!(super::regparse_peek(), b'c');
        super::regparse_init(b"");

        let mut rstack = super::RegStack::new();
        assert_eq!(rstack.len_bytes(), 0);
        assert!(rstack.top().is_none());
        assert!(!rstack.exceeds_maxmem(1));
        let star = super::Star {
            next: b'a' as i32,
            folded: b'A' as i32,
            count: 3,
            min: 1,
            max: 5,
        };
        assert!(rstack.push(super::RegItem::new(7, key1), 1024));
        assert!(rstack.push_star(super::RegItem::new(12, key2), star, 1024));
        assert!(rstack.len_bytes() > 2 * core::mem::size_of::<super::RegItem>());
        let star_item = rstack.top().expect("star item");
        assert_eq!((star_item.state, star_item.scan), (12, key2));
        assert_eq!(rstack.top_star().map(|star| star.count), Some(3));
        rstack.pop();
        assert!(rstack.top_star().is_none());
        let plain_item = rstack.top().expect("plain item");
        assert_eq!((plain_item.state, plain_item.scan), (7, key1));
        rstack.pop();
        assert_eq!(rstack.len_bytes(), 0);
        rstack.trim_if_over(0);
        assert_eq!(rstack.items.capacity(), 0);
    }

    #[test]
    fn guards_parse_state_and_nfa_defaults_safe() {
        let subs = super::Subs::default();
        assert_eq!((subs.normal.used, subs.normal.original_col), (0, 0));
        assert_eq!((subs.syntax.used, subs.syntax.original_col), (0, 0));

        let pim = super::Pim::default();
        assert_eq!(pim.result, 0);
        assert!(pim.state == super::StateId::NONE);

        let sl = super::StateList::default();
        assert!(sl.threads.is_empty());
        assert_eq!((sl.len, sl.id, sl.has_pim), (0, 0, 0));

        let sm_def = super::SubMatch::default();
        assert!(sm_def.single.is_null());
        assert_eq!((sm_def.first, sm_def.maxline, sm_def.linebreak), (0, 0, 0));

        // Nested SubMatchGuards restore the in-use flag on drop.
        assert!(!super::can_submatch_get());
        {
            let _outer = super::SubMatchGuard::enter();
            assert!(super::can_submatch_get());
            {
                let _inner = super::SubMatchGuard::enter();
                assert!(super::can_submatch_get());
            }
            assert!(super::can_submatch_get());
        }
        assert!(!super::can_submatch_get());

        // Safe Rust save_parse_state / restore_parse_state round-trip.
        super::regparse_init(b"abc");
        super::regparse_advance(1);
        super::regnpar_set(3);
        let saved = super::save_parse_state();
        super::regparse_set_pos(0);
        super::regnpar_set(9);
        super::restore_parse_state(&saved);
        assert_eq!(super::regparse_pos(), 1);
        assert_eq!(super::regnpar_get(), 3);
        super::regparse_init(b"");
        super::regnpar_set(0);
    }

    #[test]
    fn safe_slice_search_peekchr_and_tls_state_helpers() {
        assert_eq!(
            super::find_char_known_len_slice(b"hello world", false, b'w' as i32, false),
            Some(6)
        );
        assert_eq!(
            super::find_char_known_len_slice(b"hello WORLD", true, b'w' as i32, false),
            Some(6)
        );
        assert_eq!(
            super::find_char_known_len_slice(
                "pre \u{212A}elvin".as_bytes(),
                true,
                b'k' as i32,
                false
            ),
            Some(4)
        );
        assert_eq!(
            super::find_char_known_len_slice("a\u{00E9}b".as_bytes(), true, 0x00C9, false),
            Some(1)
        );

        assert_eq!(
            super::match_literal_tail_slice(b"foobar", b"foo", false),
            Some(3)
        );
        assert_eq!(
            super::match_literal_tail_slice(b"FoObAr", b"foo", true),
            Some(3)
        );
        assert_eq!(super::match_literal_tail_slice(b"fo", b"foo", false), None);
        assert_eq!(
            super::match_literal_tail_slice(b"f\xc1\xafo", b"foo", false),
            Some(4)
        );
        assert_eq!(
            super::match_literal_tail_slice(b"f\xc1\xaf", b"foo", false),
            None
        );
        assert_eq!(
            super::match_literal_tail_slice("\u{00E9}x".as_bytes(), "\u{00C9}".as_bytes(), true),
            Some(2)
        );

        super::PARSER_CURSOR.reset();
        super::reg_magic_set(3);
        assert_eq!(super::peekchr_in_slice(b".*", false), i32::from(b'.') - 256);
        super::PARSER_CURSOR.reset();
        super::reg_magic_set(2);
        assert_eq!(
            super::peekchr_in_slice(b"\\.*", false),
            i32::from(b'.') - 256
        );
        super::PARSER_CURSOR.reset();
        super::reg_magic_set(3);
        assert_eq!(
            super::peekchr_in_slice(b"$\\m", false),
            i32::from(b'$') - 256
        );
        super::PARSER_CURSOR.reset();
        super::reg_magic_set(0);

        assert_eq!(super::cluster_slice(b"", false), 0);
        assert_eq!(super::cluster_slice(b"abc", false), 1);
        assert_eq!(super::cluster_slice(b"\0abc", false), 0);

        let mut states = super::States::with_room_for(1);
        let id = states.push(0, super::StateId::NONE, super::StateId::NONE);
        states[id].last[0].set(7);
        let st = states.get(id).unwrap();
        let sl = super::StateList {
            threads: super::ThreadList::new(),
            len: 0,
            id: 7,
            has_pim: 0,
            at: -1,
            left_out: false,
            current: None,
        };
        let subs = super::Subs::default();
        let (mut start, mut end) = ([super::Pos::UNSET; 10], [super::Pos::UNSET; 10]);
        let mut col = 0;
        let mut rex = super::Rex::new(0, 0, false, &mut start, &mut end, &mut col);
        assert!(super::state_in_list(&rex, &sl, st, &subs));

        rex.clear_z = 1;
        super::cleanup_zsubexpr(&mut rex);
        assert_eq!(rex.clear_z, 0);
    }
}

#[cfg(test)]
mod ext_match_tests {
    use super::{ExtMatch, set_ext_in, set_ext_out, take_ext_out};
    use std::rc::Rc;

    #[test]
    fn groups_keep_bytes_up_to_nul_and_absent_groups_are_none() {
        let mut groups = ExtMatch::default();
        groups.set_group(1, b"EOF");
        groups.set_group(2, b"");
        groups.set_group(3, b"ab\0cd");
        assert_eq!(groups.group(0), None);
        assert_eq!(groups.group(1), Some(c"EOF"));
        assert_eq!(groups.group(2), Some(c""));
        assert_eq!(groups.group(3), Some(c"ab"));
        assert_eq!(groups.group(9), None);
    }

    #[test]
    fn ext_out_is_taken_once_and_ext_in_shares_the_groups() {
        let mut groups = ExtMatch::default();
        groups.set_group(1, b"x");
        set_ext_out(Some(Rc::new(groups)));
        let taken = take_ext_out().expect("groups set");
        assert!(take_ext_out().is_none());
        set_ext_in(Some(Rc::clone(&taken)));
        assert_eq!(Rc::strong_count(&taken), 2);
        assert_eq!(
            super::ext_in().as_deref().and_then(|g| g.group(1)),
            Some(c"x")
        );
        set_ext_in(None);
        assert_eq!(Rc::strong_count(&taken), 1);
    }
}
