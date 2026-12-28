//! Retired `search.c` (REOVIM_RUST_CORE): its C entry points, file-scope pattern
//! state, `reovim_search_host`, `reovim_search_state_host`, `reovim_search_path_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::startup::globals_retired as globals;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as dn_check_cursor;
use crate::value::mbyte::Position;
use core::cell::RefCell;
use core::ffi::CStr;
use core::mem::ManuallyDrop;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU8};
use reovim_base::cstr_arg::CStrArg;
use reovim_base::typed_refs::{buf, win};
use std::ffi::CString;

const IOSIZE: usize = 1025;
pub(super) const UPD_SOME_VALID: i32 = 35;
pub(super) const UPD_INVERTED: i32 = 20;
const UPD_VALID: i32 = 10;
const FNAME_PATH_FLAGS: i32 = 26;
pub(super) const EQUAL_FILES: i32 = 1;
const HLF_D: i32 = 5;
const HLF_R: i32 = 18;
pub(super) const VV_SEARCHFORWARD: i32 = 56;

/// Typed index into Neovim's two canonical search pattern slots (`spats[0..2]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum PatternSlot {
    Search = 0,
    Substitute = 1,
}

impl PatternSlot {
    #[inline]
    pub(super) const fn from_is_substitute(is_substitute: bool) -> Self {
        if is_substitute {
            Self::Substitute
        } else {
            Self::Search
        }
    }

    #[inline]
    pub(super) const fn from_index(index: i32) -> Self {
        if index == 1 {
            Self::Substitute
        } else {
            Self::Search
        }
    }
}

/// What the main thread keeps until the process ends: other thread-locals that end before may
/// still ask for it, so it has no destructor.
type Kept<T> = ManuallyDrop<RefCell<T>>;

thread_local! {
    static spats: Kept<[Pattern; 2]> =
        const { ManuallyDrop::new(RefCell::new([Pattern::EMPTY, Pattern::EMPTY])) };
}
static last_idx: AtomicI32 = AtomicI32::new(0);
static LASTC: AtomicU8 = AtomicU8::new(0);
static lastcdir: AtomicI32 = AtomicI32::new(1);
static last_t_cmd: AtomicBool = AtomicBool::new(true);
thread_local! {
    static lastc_bytes: core::cell::RefCell<[u8; 33]> =
        const { core::cell::RefCell::new([0; 33]) };
}
static lastc_bytelen: AtomicI32 = AtomicI32::new(1);

thread_local! {
    static saved_spats: Kept<[Pattern; 2]> =
        const { ManuallyDrop::new(RefCell::new([Pattern::EMPTY, Pattern::EMPTY])) };
    /// The pattern compiled last (`mr_pattern`): reversed for 'rightleftcmd'.
    static compiled_pattern: Kept<Option<SharedText>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
    static saved_compiled_pattern: Kept<Option<SharedText>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
    static saved_last_search_spat: Kept<Pattern> =
        const { ManuallyDrop::new(RefCell::new(Pattern::EMPTY)) };
}
static saved_spats_last_idx: AtomicI32 = AtomicI32::new(0);
static saved_spats_no_hlsearch: AtomicBool = AtomicBool::new(false);

static SAVE_LEVEL: AtomicI32 = AtomicI32::new(0);
static did_save_last_search_spat: AtomicI32 = AtomicI32::new(0);
static saved_last_idx: AtomicI32 = AtomicI32::new(0);
static saved_no_hlsearch: AtomicBool = AtomicBool::new(false);
static saved_search_match_endcol: AtomicI32 = AtomicI32::new(0);
static saved_search_match_lines: AtomicI32 = AtomicI32::new(0);

#[repr(C)]
/// Safe Rust owner for `SearchStatCache` and its cached pattern bytes.
pub(super) struct StatCacheEntry {
    pub(super) cache: SearchStatCache,
    owned_pattern: Option<Box<[u8]>>,
}

impl StatCacheEntry {
    pub(super) fn pattern_matches(&self, pat: &[u8]) -> bool {
        self.owned_pattern
            .as_deref()
            .is_some_and(|cached| cached == pat)
    }

    pub(super) fn set_pattern(&mut self, pat: &[u8]) {
        self.owned_pattern = Some(pat.into());
        self.cache.pattern_len = pat.len();
    }
}

thread_local! {
    static reovim_search_stat_cache: core::cell::RefCell<StatCacheEntry> = const {
        core::cell::RefCell::new(StatCacheEntry {
            cache: SearchStatCache {
                last: Position {
                    line: 0,
                    col: 0,
                    extra: 0,
                },
                stat: SearchStat {
                    current: 0,
                    count: 0,
                    exact: false,
                    incomplete: 0,
                    last_maxcount: 0,
                },
                text: BufferText::NONE,
                pattern: ptr::null_mut(),
                pattern_len: 0,
            },
            owned_pattern: None,
        })
    };
}

thread_local! {
    static reovim_search_match_position: core::cell::RefCell<Position> = const {
        core::cell::RefCell::new(Position {
            line: 0,
            col: 0,
            extra: 0,
        })
    };
}

pub(super) fn reovim_search_infercase() -> bool {
    // SAFETY: Queries completion mode on the editor main thread; `curbuf_live` validates `curbuf`.
    let not_default = crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_not_default();
    not_default
        && crate::value::window::host::curbuf_live().is_some_and(|b| b.read(buf::INFERCASE) != 0)
}

pub(super) fn resolve_included(
    text: &CStr,
    len: usize,
    use_match: bool,
    parent: Option<&CStr>,
) -> Option<CString> {
    if use_match {
        let bytes = text.to_bytes();
        let slice = &bytes[..len.min(bytes.len())];
        crate::paths::file_search::find_file_name_in_path(slice, FNAME_PATH_FLAGS, parent)
    } else {
        crate::paths::file_search::file_name_in_line(text, FNAME_PATH_FLAGS, parent)
    }
}

/// Typed UI events emitted during `:ilist` / `:checkpath` / include-file path search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathUiEvent<'a> {
    IncludedFilesHeader,
    Indent,
    NotFoundInHeader,
    InPathHeader,
    HomeReplace(&'a CStr),
    PreviouslyListedNote,
    ArrowNewline,
    OutTrans(&'a CStr),
    AlreadyListed,
    NotFound,
    ScanningFile(&'a CStr),
    SearchingVerbose(&'a CStr),
    ErrMatchOnCurrentLine,
    AllIncludedFound,
    NoIncludedFiles,
    ErrNoDefinition,
    ErrNoPattern,
    MsgEnd,
}

/// Typed window/cursor preparation actions during include-file jump / preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathPrepareAction {
    TagPreview,
    ClearScrollCursorBind,
    CheckCursor,
    ValidateAndRedraw,
}

pub(super) fn emit_path_ui(event: PathUiEvent<'_>) {
    match event {
        PathUiEvent::ErrMatchOnCurrentLine => {
            let _ = crate::message::emsg_cstr(c"E387: Match is on current line");
            return;
        }
        PathUiEvent::ErrNoDefinition => {
            let _ = crate::message::emsg_cstr(c"E388: Couldn't find definition");
            return;
        }
        PathUiEvent::ErrNoPattern => {
            let _ = crate::message::emsg_cstr(c"E389: Couldn't find pattern");
            return;
        }
        _ => {}
    }
    match event {
        PathUiEvent::MsgEnd => {
            let _ = crate::message::reovim_msg_end();
        }
        PathUiEvent::IncludedFilesHeader => {
            crate::message::msg_puts_title_bytes(b"--- Included files ")
        }
        PathUiEvent::Indent => crate::message::msg_puts_bytes(b"  "),
        PathUiEvent::NotFoundInHeader => crate::message::msg_puts_title_bytes(b"not found "),
        PathUiEvent::InPathHeader => crate::message::msg_puts_title_bytes(b"in path ---\n"),
        PathUiEvent::HomeReplace(text) => crate::message::msg_home_replace_cstr(Some(text), 0),
        PathUiEvent::PreviouslyListedNote => {
            crate::message::msg_puts_bytes(b" (includes previously listed match)")
        }
        PathUiEvent::ArrowNewline => crate::message::msg_puts_bytes(b" -->\n"),
        PathUiEvent::OutTrans(text) => {
            crate::message::msg_outtrans_bytes(text.to_bytes(), HLF_D, false);
        }
        PathUiEvent::AlreadyListed => crate::message::msg_puts_bytes(b"  (Already listed)"),
        PathUiEvent::NotFound => crate::message::msg_puts_bytes(b"  NOT FOUND"),
        PathUiEvent::ScanningFile(text) => {
            reovim_base::editor_globals::set_msg_hist_off(true);
            let mut buf = [0u8; IOSIZE];
            crate::message::format_to_buf(
                &mut buf,
                c"Scanning included file: %s",
                &[crate::message::FormatArg::Str(text)],
            );
            crate::message::msg_trunc_buf(&mut buf, true, HLF_R);
        }
        PathUiEvent::SearchingVerbose(text) => {
            crate::message::reovim_verbose_enter();
            crate::message::smsg_fmt(
                0,
                c"Searching included file %s",
                &[crate::message::FormatArg::Str(text)],
            );
            crate::message::reovim_verbose_leave();
        }
        PathUiEvent::AllIncludedFound => {
            crate::message::msg_cstr(c"All included files were found", 0);
        }
        PathUiEvent::NoIncludedFiles => {
            crate::message::msg_cstr(c"No included files", 0);
        }
        PathUiEvent::ErrMatchOnCurrentLine
        | PathUiEvent::ErrNoDefinition
        | PathUiEvent::ErrNoPattern => unreachable!(),
    }
}

pub(super) fn prepare_path_window(action: PathPrepareAction) {
    if action == PathPrepareAction::ClearScrollCursorBind {
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::SCROLLBIND, 0);
            cw.write(win::CURSORBIND, 0);
        }
        return;
    }
    match action {
        PathPrepareAction::TagPreview => {
            let _ = crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
        }
        PathPrepareAction::ClearScrollCursorBind => unreachable!(),
        PathPrepareAction::CheckCursor => {
            if let Some(cw) = crate::value::window::host::curwin_live() {
                dn_check_cursor(cw);
            }
        }
        PathPrepareAction::ValidateAndRedraw => {
            if let Some(cw) = crate::value::window::host::curwin_live() {
                crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(cw);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(cw, UPD_VALID);
            }
        }
    }
}

/// The slot as it is now. It shares its text with the slot, so searching again meanwhile is fine.
#[inline]
pub(super) fn pattern_slot(slot: PatternSlot) -> Pattern {
    read_slot(slot, Pattern::clone)
}
/// Reads the slot; `f` may not search.
#[inline]
pub(super) fn read_slot<R>(slot: PatternSlot, f: impl FnOnce(&Pattern) -> R) -> R {
    spats.with(|slots| f(&slots.borrow()[slot as usize]))
}
/// Changes the slot; `f` may not search.
#[inline]
pub(super) fn update_slot<R>(slot: PatternSlot, f: impl FnOnce(&mut Pattern) -> R) -> R {
    spats.with(|slots| f(&mut slots.borrow_mut()[slot as usize]))
}
/// Hands `f` the text of the slot, whole and as C reads it.
#[inline]
pub(super) fn with_pattern_view<R>(
    slot: PatternSlot,
    f: impl FnOnce(&[u8], &CStr, &Pattern) -> R,
) -> R {
    let pat = pattern_slot(slot);
    f(pat.bytes(), pat.as_cstr(), &pat)
}
/// Forgets both patterns and the compiled one, at exit.
pub(super) fn clear_patterns() {
    for slot in [PatternSlot::Search, PatternSlot::Substitute] {
        update_slot(slot, |pat| *pat = Pattern::EMPTY);
    }
    compiled_pattern.with(|text| text.take());
}
/// Keeps both patterns and the compiled one for [`restore_patterns`].
pub(super) fn save_patterns() {
    let slots = spats.with(|slots| slots.borrow().clone());
    saved_spats.with(|saved| saved.replace(slots));
    saved_compiled_pattern.with(|saved| saved.replace(compiled()));
}
pub(super) fn restore_patterns() {
    let slots = saved_spats.with(|saved| saved.replace([Pattern::EMPTY, Pattern::EMPTY]));
    spats.with(|current| current.replace(slots));
    let text = saved_compiled_pattern.with(|saved| saved.take());
    compiled_pattern.with(|current| current.replace(text));
}
/// Changes what [`restore_patterns`] will put back into the slot.
pub(super) fn set_saved_pattern_slot(slot: PatternSlot, pat: Pattern) {
    saved_spats.with(|saved| saved.borrow_mut()[slot as usize] = pat);
}
pub(super) fn save_last_pattern() {
    saved_last_search_spat.with(|saved| saved.replace(pattern_slot(PatternSlot::Search)));
}
pub(super) fn restore_last_pattern() {
    let saved = saved_last_search_spat.with(|saved| saved.replace(Pattern::EMPTY));
    update_slot(PatternSlot::Search, |pat| *pat = saved);
}
/// The pattern compiled last.
pub(super) fn compiled() -> Option<SharedText> {
    compiled_pattern.with(|text| text.borrow().clone())
}
pub(super) fn set_compiled(text: SharedText) {
    compiled_pattern.with(|current| current.replace(Some(text)));
}
#[inline(always)]
pub fn last_index() -> &'static AtomicI32 {
    &last_idx
}
#[inline(always)]
pub fn saved_index() -> &'static AtomicI32 {
    &saved_spats_last_idx
}
#[inline(always)]
pub fn save_level() -> &'static AtomicI32 {
    &SAVE_LEVEL
}
#[inline(always)]
pub fn last_save_level() -> &'static AtomicI32 {
    &did_save_last_search_spat
}
#[inline(always)]
pub fn saved_last_index() -> &'static AtomicI32 {
    &saved_last_idx
}
#[inline(always)]
pub fn saved_highlight() -> &'static AtomicBool {
    &saved_spats_no_hlsearch
}
#[inline(always)]
pub fn saved_last_highlight() -> &'static AtomicBool {
    &saved_no_hlsearch
}
#[inline(always)]
pub fn last_char() -> &'static AtomicU8 {
    &LASTC
}
#[inline(always)]
pub fn char_bytes() -> *mut u8 {
    lastc_bytes.with(|cell| cell.as_ptr().cast())
}
/// Borrows the last character search string as a `&CStr` (always NUL-terminated).
pub(super) fn with_last_character_cstr<R>(f: impl FnOnce(&CStr) -> R) -> R {
    lastc_bytes.with_borrow(|buf| f(CStr::from_bytes_until_nul(buf).unwrap_or(c"")))
}
/// Keeps the bytes of one character and gives their number. The last byte of the buffer stays NUL;
/// what an earlier, longer character left behind the new one stays too, as in nvim.
pub(super) fn set_last_char_bytes(character: &[u8]) -> usize {
    lastc_bytes.with_borrow_mut(|buf| {
        if character.is_empty() {
            buf.fill(0);
        }
        let n = character.len().min(buf.len() - 1);
        buf[..n].copy_from_slice(&character[..n]);
        n
    })
}
pub(super) fn set_last_char_from_code(c: i32) -> i32 {
    lastc_bytes.with_borrow_mut(|buf| crate::unicode::char2bytes_slice(c, buf) as i32)
}
pub(super) fn with_last_char_bytes<R>(len: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    lastc_bytes.with_borrow(|buf| f(&buf[..len.min(buf.len())]))
}
#[inline(always)]
pub fn char_len() -> &'static AtomicI32 {
    &lastc_bytelen
}
#[inline(always)]
pub fn cmd_flags() -> *const i32 {
    globals::cmdmod.get().cast_const().cast()
}
#[inline(always)]
pub fn last_direction() -> &'static AtomicI32 {
    &lastcdir
}
#[inline(always)]
pub fn last_until() -> &'static AtomicBool {
    &last_t_cmd
}
#[inline(always)]
pub fn stat_cache() -> *mut SearchStatCache {
    reovim_search_stat_cache.with(|cell| cell.as_ptr().cast())
}
pub(super) fn with_stat_cache<R>(f: impl FnOnce(&mut StatCacheEntry) -> R) -> R {
    reovim_search_stat_cache.with_borrow_mut(f)
}
#[inline(always)]
pub(super) fn set_match_span(lines: i32, endcol: i32) {
    reovim_base::live_state::set_search_match_lines(lines);
    reovim_base::live_state::set_search_match_endcol(endcol);
}
#[inline(always)]
pub(super) fn save_incremental_match() {
    saved_search_match_endcol.store(
        reovim_base::live_state::search_match_endcol(),
        core::sync::atomic::Ordering::Relaxed,
    );
    saved_search_match_lines.store(
        reovim_base::live_state::search_match_lines(),
        core::sync::atomic::Ordering::Relaxed,
    );
}
#[inline(always)]
pub(super) fn restore_incremental_match() {
    reovim_base::live_state::set_search_match_endcol(
        saved_search_match_endcol.load(core::sync::atomic::Ordering::Relaxed),
    );
    reovim_base::live_state::set_search_match_lines(
        saved_search_match_lines.load(core::sync::atomic::Ordering::Relaxed),
    );
}
#[inline(always)]
pub fn match_position() -> *mut crate::value::mbyte::Position {
    reovim_search_match_position.with(|cell| cell.as_ptr())
}
#[inline(always)]
pub(super) fn set_match_position(pos: Position) -> *mut Position {
    reovim_search_match_position.with(|cell| {
        *cell.borrow_mut() = pos;
        cell.as_ptr()
    })
}
#[inline(always)]
pub(super) fn is_hlsearch() -> bool {
    reovim_base::option_values::HLSEARCH.get()
}
#[inline(always)]
pub(super) fn cpo_contains(flag: u8) -> bool {
    reovim_base::option_values::CPOPTIONS.has_flag(flag)
}
#[inline(always)]
pub(super) fn is_selection_exclusive() -> bool {
    reovim_base::option_values::SELECTION.first_byte() == b'e'
}
#[inline(always)]
pub(super) fn scrolloff_val() -> i64 {
    reovim_base::option_values::SCROLLOFF.get()
}
#[inline(always)]
pub(super) fn set_scrolloff_val(val: i64) {
    reovim_base::option_values::SCROLLOFF.set(val);
}
#[inline(always)]
pub(super) fn sidescrolloff_val() -> i64 {
    reovim_base::option_values::SIDESCROLLOFF.get()
}
#[inline(always)]
pub(super) fn set_sidescrolloff_val(val: i64) {
    reovim_base::option_values::SIDESCROLLOFF.set(val);
}
#[inline(always)]
pub(super) fn matchtime_val() -> i64 {
    reovim_base::option_values::MATCHTIME.get()
}
#[inline(always)]
pub(super) fn editor_state() -> i32 {
    reovim_base::live_state::mode_state()
}
#[inline(always)]
pub(super) fn set_editor_state(val: i32) {
    reovim_base::live_state::replace_mode_state(val);
}
#[inline(always)]
pub(super) fn fold_flags_val() -> u32 {
    reovim_base::editor_globals::FDO_FLAGS.get()
}
#[inline(always)]
pub(super) fn max_search_count_val() -> i64 {
    reovim_base::option_values::MAXSEARCHCOUNT.get()
}
#[inline(always)]
pub(super) fn maxmempattern_val() -> i64 {
    reovim_base::option_values::MAXMEMPATTERN.get()
}
#[inline(always)]
pub(super) fn cmd_flags_val() -> i32 {
    globals::cmdmod.int(0)
}
#[inline(always)]
pub(super) fn rows_val() -> i32 {
    reovim_base::live_state::screen_rows()
}
#[inline(always)]
pub(super) fn columns_val() -> i32 {
    reovim_base::live_state::screen_columns()
}
macro_rules! search_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            super::$target($($arg),*)
        }
    };
}

macro_rules! state_entry_safe {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            state::$target($($arg),*)
        }
    };
}

state_entry_safe!("get_search_pat", entry_get_search_pat, reovim_search_get_compiled, () -> *mut u8);
search_entry!("save_search_patterns", entry_save_search_patterns, reovim_save_search_patterns, () -> ());
search_entry!("restore_search_patterns", entry_restore_search_patterns, reovim_restore_search_patterns, () -> ());
state_entry_safe!("free_search_patterns", entry_free_search_patterns, reovim_search_free_patterns, () -> ());
search_entry!("save_last_search_pattern", entry_save_last_search_pattern, reovim_save_last_search_pattern, () -> ());
search_entry!("restore_last_search_pattern", entry_restore_last_search_pattern, reovim_restore_last_search_pattern, () -> ());
state_entry_safe!("last_search_pattern", entry_last_search_pattern, reovim_search_last_pattern, () -> *mut u8);
state_entry_safe!("last_search_pattern_len", entry_last_search_pattern_len, reovim_search_last_pattern_len, () -> usize);
state_entry_safe!("last_csearch", entry_last_csearch, reovim_search_last_character, () -> *const u8);
state_entry_safe!("last_csearch_forward", entry_last_csearch_forward, reovim_search_character_forward, () -> i32);
state_entry_safe!("last_csearch_until", entry_last_csearch_until, reovim_search_character_until, () -> i32);
state_entry_safe!("set_csearch_direction", entry_set_csearch_direction, reovim_search_set_character_direction, (cdir: i32) -> ());
state_entry_safe!("set_csearch_until", entry_set_csearch_until, reovim_search_set_character_until, (t_cmd: i32) -> ());
state_entry_safe!("last_search_pat", entry_last_search_pat, reovim_search_last_used_pattern, () -> *mut u8);
state_entry_safe!("reset_search_dir", entry_reset_search_dir, reovim_search_reset_direction, () -> ());
state_entry_safe!("set_search_direction", entry_set_search_direction, reovim_search_set_direction, (cdir: i32) -> ());
search_entry!("showmatch", entry_showmatch, reovim_showmatch, (c: i32) -> ());
search_entry!("current_search", entry_current_search, reovim_current_search, (count: i32, forward: bool) -> i32);
state_entry_safe!("linewhite", entry_linewhite, reovim_search_line_white, (lnum: i32) -> bool);
state_entry_safe!("get_search_pattern_timestamp", entry_get_search_pattern_timestamp, reovim_search_pattern_timestamp, (substitute: bool) -> u64);
state_entry_safe!("search_pattern_cleared", entry_search_pattern_cleared, reovim_search_pattern_cleared, (substitute: bool) -> bool);
state_entry_safe!("set_last_used_pattern", entry_set_last_used_pattern, reovim_search_set_last_used, (is_substitute_pattern: bool) -> ());
state_entry_safe!("search_was_last_used", entry_search_was_last_used, reovim_search_used_last, () -> bool);

// The entries that take a text or an address of the C caller: they turn it into what the search code
// works on. A pointer that C may leave NULL is an `Option`.

#[unsafe(export_name = "search_regcomp")]
pub extern "C" fn entry_search_regcomp(
    pat: Option<CStrArg<'_>>,
    patlen: usize,
    used_pat: Option<&mut *mut u8>,
    pat_save: i32,
    pat_use: i32,
    options: i32,
    regmatch: &mut crate::regex::MultiMatch,
) -> i32 {
    let bytes = CStrArg::text_or_empty(pat).to_bytes();
    let pattern = super::PatternText {
        bytes,
        saved_len: patlen,
    };
    let Some(text) = super::search_regcomp(pattern, pat_save, pat_use, options, regmatch) else {
        return 0;
    };
    if let Some(used) = used_pat {
        *used = match pat {
            Some(pat) if !bytes.is_empty() => pat.as_ptr().cast_mut().cast(),
            _ => text.as_c_ptr(),
        };
    }
    1
}
#[unsafe(export_name = "save_re_pat")]
pub extern "C" fn entry_save_re_pat(idx: i32, pat: Option<CStrArg<'_>>, patlen: usize, magic: i32) {
    let pattern = CStrArg::text_or_empty(pat).to_bytes();
    let given = pattern.get(..patlen).unwrap_or(pattern);
    super::save_given_pattern(idx, given, magic != 0);
}
#[unsafe(export_name = "ignorecase")]
pub extern "C" fn entry_ignorecase(pat: Option<CStrArg<'_>>) -> i32 {
    state::ignorecase(CStrArg::text_or_empty(pat))
}
#[unsafe(export_name = "pat_has_uppercase")]
pub extern "C" fn entry_pat_has_uppercase(pat: Option<CStrArg<'_>>) -> bool {
    super::pat_has_uppercase(CStrArg::text_or_empty(pat))
}
#[unsafe(export_name = "set_last_csearch")]
pub extern "C" fn entry_set_last_csearch(c: i32, s: Option<CStrArg<'_>>, len: i32) {
    let character = CStrArg::text_or_empty(s).to_bytes();
    let len = (len as usize).min(super::SEARCHHOST_CHAR_CAPACITY);
    let character = character.get(..len).unwrap_or(character);
    super::set_last_csearch_bytes(c, character);
}
#[unsafe(export_name = "set_last_search_pat")]
pub extern "C" fn entry_set_last_search_pat(
    s: Option<CStrArg<'_>>,
    idx: i32,
    magic: i32,
    setlast: bool,
) {
    let pattern = CStrArg::text_or_empty(s).to_bytes();
    super::set_last_search_pat(pattern, idx, magic != 0, setlast);
}
#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "searchit")]
pub extern "C" fn entry_searchit(
    win: *mut c_void,
    buf: *mut c_void,
    pos: &mut Position,
    end_pos: Option<&mut Position>,
    dir: i32,
    pat: Option<CStrArg<'_>>,
    patlen: usize,
    count: i32,
    options: i32,
    pat_use: i32,
    extra_arg: Option<&mut SearchArgs>,
) -> i32 {
    let pattern = CStrArg::text_or_empty(pat).to_bytes();
    let query = super::SearchQuery {
        win: reovim_base::typed_refs::LiveWindow::find(win),
        buf: reovim_base::typed_refs::LiveBuffer::find(buf),
        dir,
        pat: pattern,
        saved_len: patlen,
        count,
        options,
        pat_use,
    };
    super::searchit(query, pos, end_pos, extra_arg)
}
#[allow(clippy::too_many_arguments)]
#[unsafe(export_name = "do_search")]
pub extern "C" fn entry_do_search(
    oap: Option<&mut OperatorArguments>,
    dirc: i32,
    search_delim: i32,
    pat: Option<CStrArg<'_>>,
    _patlen: usize,
    count: i32,
    options: i32,
    sia: Option<&mut SearchArgs>,
) -> i32 {
    let pattern = CStrArg::text_or_empty(pat);
    super::do_search(oap, dirc, search_delim, pattern, count, options, sia)
}
#[unsafe(export_name = "searchc")]
pub extern "C" fn entry_searchc(cap: &mut CommandArguments, t_cmd: bool) -> i32 {
    i32::from(super::search_char(cap, t_cmd))
}
#[unsafe(export_name = "findmatch")]
pub extern "C" fn entry_findmatch(
    oap: Option<&mut OperatorArguments>,
    initc: i32,
) -> *mut Position {
    entry_findmatchlimit(oap, initc, 0, 0)
}
#[unsafe(export_name = "findmatchlimit")]
pub extern "C" fn entry_findmatchlimit(
    oap: Option<&mut OperatorArguments>,
    initc: i32,
    flags: i32,
    maxtravel: i64,
) -> *mut Position {
    super::find_match_limit(oap, initc, flags, maxtravel)
        .map_or(ptr::null_mut(), set_match_position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_char_utf8_encoding_and_slice_round_trip() {
        let saved: [u8; 33] = lastc_bytes.with_borrow(|buf| *buf);

        assert_eq!(set_last_char_bytes(b""), 0);
        with_last_char_bytes(4, |bytes| assert_eq!(bytes, &[0, 0, 0, 0]));

        let ascii_len = set_last_char_from_code(i32::from(b'a'));
        assert_eq!(ascii_len, 1);
        with_last_char_bytes(1, |bytes| assert_eq!(bytes, b"a"));

        let utf_len = set_last_char_from_code('한' as i32);
        assert_eq!(utf_len, 3);
        with_last_char_bytes(utf_len as usize, |bytes| {
            assert_eq!(bytes, "한".as_bytes());
        });

        let emoji_len = set_last_char_from_code('🦀' as i32);
        assert_eq!(emoji_len, 4);
        with_last_char_bytes(emoji_len as usize, |bytes| {
            assert_eq!(bytes, "🦀".as_bytes());
        });

        set_last_char_bytes(b"xy");
        with_last_char_bytes(2, |bytes| assert_eq!(bytes, b"xy"));
        set_last_char_bytes(b"");
        with_last_char_bytes(2, |bytes| assert_eq!(bytes, &[0, 0]));
        assert_eq!(set_last_char_bytes(&[b'z'; 40]), 32);
        with_last_char_bytes(33, |bytes| assert_eq!(bytes[31..], [b'z', 0]));

        lastc_bytes.with_borrow_mut(|buf| *buf = saved);
    }

    #[test]
    fn stat_cache_entry_pattern_matching_and_update() {
        let mut entry = StatCacheEntry {
            cache: SearchStatCache {
                last: Position {
                    line: 0,
                    col: 0,
                    extra: 0,
                },
                stat: SearchStat::default(),
                text: BufferText::NONE,
                pattern: ptr::null_mut(),
                pattern_len: 0,
            },
            owned_pattern: None,
        };
        assert!(!entry.pattern_matches(b"foo"));
        assert!(!entry.pattern_matches(b""));

        entry.set_pattern(b"foo.*bar");
        assert_eq!(entry.cache.pattern_len, 8);
        assert!(entry.pattern_matches(b"foo.*bar"));
        assert!(!entry.pattern_matches(b"foo"));
    }

    #[test]
    fn saved_patterns_are_put_back_and_then_gone() {
        let needle = Pattern {
            text: Some(SharedText::new(b"needle")),
            timestamp: 42,
            offset: Offset {
                dir: b'?',
                line: true,
                end: false,
                amount: 3,
            },
            ..Pattern::EMPTY
        };
        update_slot(PatternSlot::Search, |pat| *pat = needle);
        set_compiled(SharedText::new(b"compiled"));
        save_patterns();
        save_last_pattern();

        update_slot(PatternSlot::Search, |pat| {
            pat.text = Some(SharedText::new(b"other"));
            pat.offset.amount = 0;
        });
        set_compiled(SharedText::new(b"other"));
        restore_patterns();
        let restored = pattern_slot(PatternSlot::Search);
        assert_eq!(restored.bytes(), b"needle");
        assert_eq!((restored.timestamp, restored.offset.amount), (42, 3));
        assert_eq!(restored.offset.dir, b'?');
        assert_eq!(compiled().unwrap().bytes(), b"compiled");

        update_slot(PatternSlot::Search, |pat| pat.text = None);
        restore_last_pattern();
        assert_eq!(pattern_slot(PatternSlot::Search).bytes(), b"needle");
        clear_patterns();
        assert!(pattern_slot(PatternSlot::Search).text.is_none() && compiled().is_none());
    }
}
