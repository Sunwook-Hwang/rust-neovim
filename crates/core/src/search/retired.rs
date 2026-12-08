//! Retired `search.c` (REOVIM_RUST_CORE): its C entry points, file-scope pattern
//! state, `reovim_search_host`, `reovim_search_state_host`, `reovim_search_path_host`,
//! and static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::startup::globals_retired as globals;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as dn_check_cursor;
use crate::value::Value;
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::mbyte::Position;
use core::ffi::CStr;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU8, AtomicUsize};
use reovim_base::typed_refs::{LiveBuffer, buf, win};

const IOSIZE: usize = 1025;
pub(super) const UPD_SOME_VALID: i32 = 35;
pub(super) const UPD_INVERTED: i32 = 20;
const UPD_VALID: i32 = 10;
const FNAME_PATH_FLAGS: i32 = 26;
pub(super) const EQUAL_FILES: i32 = 1;
const HLF_D: i32 = 5;
const HLF_R: i32 = 18;
pub(super) const VV_SEARCHFORWARD: i32 = 56;

const EMPTY_PATTERN: Pattern = Pattern {
    pattern: ptr::null_mut(),
    len: 0,
    magic: true,
    no_scs: false,
    timestamp: 0,
    offset: Offset {
        dir: b'/',
        line: false,
        end: false,
        amount: 0,
    },
    additional: ptr::null_mut(),
};

pub(super) const ZERO_OFFSET: Offset = Offset {
    dir: 0,
    line: false,
    end: false,
    amount: 0,
};

const ZERO_PATTERN: Pattern = Pattern {
    pattern: ptr::null_mut(),
    len: 0,
    magic: false,
    no_scs: false,
    timestamp: 0,
    offset: ZERO_OFFSET,
    additional: ptr::null_mut(),
};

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

thread_local! {
    static spats: core::cell::RefCell<[Pattern; 2]> =
        const { core::cell::RefCell::new([EMPTY_PATTERN, EMPTY_PATTERN]) };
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

/// Owned Safe Rust snapshot of a `Pattern` for save/restore stacks.
pub(super) struct SavedPattern {
    pub(super) pattern: Option<Box<[u8]>>,
    pub(super) magic: bool,
    pub(super) no_scs: bool,
    pub(super) timestamp: u64,
    pub(super) offset: Offset,
    pub(super) additional: *mut c_void,
}

impl SavedPattern {
    pub(super) const EMPTY: Self = Self {
        pattern: None,
        magic: false,
        no_scs: false,
        timestamp: 0,
        offset: ZERO_OFFSET,
        additional: ptr::null_mut(),
    };

    pub(super) fn from_slot(slot: PatternSlot) -> Self {
        with_pattern_view(slot, |bytes, _, src| Self {
            pattern: (!src.pattern.is_null()).then(|| bytes.into()),
            magic: src.magic,
            no_scs: src.no_scs,
            timestamp: src.timestamp,
            offset: src.offset,
            additional: src.additional,
        })
    }

    pub(super) fn into_pattern(self) -> Pattern {
        let (pattern, len) = match self.pattern {
            Some(bytes) => {
                let len = bytes.len();
                (crate::value::duplicate_bytes(&bytes), len)
            }
            None => (ptr::null_mut(), 0),
        };
        Pattern {
            pattern,
            len,
            magic: self.magic,
            no_scs: self.no_scs,
            timestamp: self.timestamp,
            offset: self.offset,
            additional: self.additional,
        }
    }
}

thread_local! {
    static saved_spats: core::cell::RefCell<[SavedPattern; 2]> =
        const { core::cell::RefCell::new([SavedPattern::EMPTY, SavedPattern::EMPTY]) };
    static saved_mr_pattern: core::cell::RefCell<Option<Box<[u8]>>> =
        const { core::cell::RefCell::new(None) };
    static saved_last_search_spat: core::cell::RefCell<SavedPattern> =
        const { core::cell::RefCell::new(SavedPattern::EMPTY) };
}
static saved_spats_last_idx: AtomicI32 = AtomicI32::new(0);
static saved_spats_no_hlsearch: AtomicBool = AtomicBool::new(false);

static mr_pattern: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());
static mr_patternlen: AtomicUsize = AtomicUsize::new(0);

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
                changedtick: 0,
                pattern: ptr::null_mut(),
                pattern_len: 0,
                buffer: ptr::null_mut(),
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
    let not_default =
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_not_default() };
    not_default
        && crate::value::window::host::curbuf_live().is_some_and(|b| b.read(buf::INFERCASE) != 0)
}

pub(super) fn reovim_search_changedtick() -> i64 {
    crate::value::window::host::curbuf_live().map_or(0, LiveBuffer::changedtick)
}

pub(super) fn reovim_path_resolve(
    text: &CStr,
    len: usize,
    use_match: bool,
    parent: Option<&CStr>,
) -> *mut u8 {
    let text_ptr = text.as_ptr().cast_mut().cast();
    let parent_ptr = parent.map_or(ptr::null_mut(), |p| p.as_ptr().cast_mut().cast());
    // SAFETY: `text` and optional `parent` are valid NUL-terminated CStr references on the main thread.
    unsafe {
        if use_match {
            crate::paths::file_search::find_file_name_in_path(
                text_ptr,
                len,
                FNAME_PATH_FLAGS,
                1,
                parent_ptr,
            )
        } else {
            crate::paths::file_search::file_name_in_line(
                text_ptr,
                0,
                FNAME_PATH_FLAGS,
                1,
                parent_ptr,
                ptr::null_mut(),
            )
        }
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
    // SAFETY: Runs on the editor main thread; all string payloads in `PathUiEvent` are valid `&CStr`.
    unsafe {
        match event {
            PathUiEvent::MsgEnd => {
                let _ = crate::message::reovim_msg_end();
            }
            PathUiEvent::IncludedFilesHeader => {
                crate::message::reovim_msg_puts_title(c"--- Included files ".as_ptr().cast())
            }
            PathUiEvent::Indent => crate::message::reovim_msg_puts(c"  ".as_ptr().cast()),
            PathUiEvent::NotFoundInHeader => {
                crate::message::reovim_msg_puts_title(c"not found ".as_ptr().cast())
            }
            PathUiEvent::InPathHeader => {
                crate::message::reovim_msg_puts_title(c"in path ---\n".as_ptr().cast())
            }
            PathUiEvent::HomeReplace(text) => {
                crate::message::reovim_msg_home_replace(text.as_ptr().cast())
            }
            PathUiEvent::PreviouslyListedNote => crate::message::reovim_msg_puts(
                c" (includes previously listed match)".as_ptr().cast(),
            ),
            PathUiEvent::ArrowNewline => crate::message::reovim_msg_puts(c" -->\n".as_ptr().cast()),
            PathUiEvent::OutTrans(text) => {
                crate::message::reovim_msg_outtrans(text.as_ptr().cast(), HLF_D, false);
            }
            PathUiEvent::AlreadyListed => {
                crate::message::reovim_msg_puts(c"  (Already listed)".as_ptr().cast())
            }
            PathUiEvent::NotFound => {
                crate::message::reovim_msg_puts(c"  NOT FOUND".as_ptr().cast())
            }
            PathUiEvent::ScanningFile(text) => {
                reovim_base::editor_globals::set_msg_hist_off(true);
                let mut buf = [0u8; IOSIZE];
                crate::message::format_to_buf(
                    buf.as_mut_ptr(),
                    buf.len(),
                    c"Scanning included file: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text.as_ptr().cast())],
                );
                crate::message::reovim_msg_trunc(buf.as_mut_ptr(), true, HLF_R);
            }
            PathUiEvent::SearchingVerbose(text) => {
                crate::message::reovim_verbose_enter();
                crate::message::smsg_fmt(
                    0,
                    c"Searching included file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text.as_ptr().cast())],
                );
                crate::message::reovim_verbose_leave();
            }
            PathUiEvent::AllIncludedFound => {
                crate::message::reovim_msg(c"All included files were found".as_ptr().cast(), 0);
            }
            PathUiEvent::NoIncludedFiles => {
                crate::message::reovim_msg(c"No included files".as_ptr().cast(), 0);
            }
            PathUiEvent::ErrMatchOnCurrentLine
            | PathUiEvent::ErrNoDefinition
            | PathUiEvent::ErrNoPattern => unreachable!(),
        }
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
    // SAFETY: Dispatches main-thread tag-preview / cursor validation upcalls on live `curwin`.
    unsafe {
        match action {
            PathPrepareAction::TagPreview => {
                let _ = crate::upcalls_l4_eval::reovim_upcall_l4e_prepare_tagpreview(true);
            }
            PathPrepareAction::ClearScrollCursorBind => unreachable!(),
            PathPrepareAction::CheckCursor => {
                if let Some(cw) = crate::value::window::host::curwin_live() {
                    dn_check_cursor(cw.as_ptr() as _);
                }
            }
            PathPrepareAction::ValidateAndRedraw => {
                if let Some(cw) = crate::value::window::host::curwin_live() {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(cw.as_ptr());
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                        cw.as_ptr(),
                        UPD_VALID,
                    );
                }
            }
        }
    }
}

#[inline(always)]
pub(crate) fn include_option() -> *const *mut u8 {
    globals::p_inc.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn define_option() -> *const *mut u8 {
    globals::p_def.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn joinspaces() -> *const i32 {
    globals::p_js.get().cast_const().cast()
}
#[inline(always)]
pub(crate) fn io_buffer() -> *mut u8 {
    globals::IObuff.get().cast()
}
#[inline(always)]
fn read_global<T: Copy, const N: usize>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<N>>,
) -> T {
    const { assert!(size_of::<T>() <= N && align_of::<T>() <= 8) };
    // SAFETY: Retired editor globals are aligned to 8 bytes and exclusively accessed on the main thread.
    unsafe { *cell.get().cast::<T>() }
}

#[inline(always)]
fn write_global<T: Copy, const N: usize>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<N>>,
    val: T,
) {
    const { assert!(size_of::<T>() <= N && align_of::<T>() <= 8) };
    // SAFETY: Retired editor globals are aligned to 8 bytes and exclusively mutated on the main thread.
    unsafe {
        *cell.get().cast::<T>() = val;
    }
}

#[inline]
fn with_cstr_global<R>(
    cell: &reovim_base::SyncCell<reovim_base::globals_retired::Align8<8>>,
    f: impl FnOnce(&CStr) -> R,
) -> R {
    let ptr: *const u8 = read_global(cell);
    let cstr = if ptr.is_null() {
        c""
    } else {
        // SAFETY: String option pointers in `globals_retired` point to live NUL-terminated strings.
        unsafe { CStr::from_ptr(ptr.cast()) }
    };
    f(cstr)
}

#[inline(always)]
pub fn patterns() -> *mut Pattern {
    spats.with(|cell| cell.as_ptr().cast())
}
#[inline(always)]
fn with_spats<R>(f: impl FnOnce(&mut [Pattern; 2]) -> R) -> R {
    spats.with_borrow_mut(f)
}
#[inline(always)]
pub(super) fn pattern_slot(slot: PatternSlot) -> Pattern {
    with_spats(|slots| slots[slot as usize])
}
#[inline(always)]
pub(super) fn with_pattern_view<R>(
    slot: PatternSlot,
    f: impl FnOnce(&[u8], &CStr, &Pattern) -> R,
) -> R {
    let pat = pattern_slot(slot);
    if pat.pattern.is_null() {
        return f(&[], c"", &pat);
    }
    // SAFETY: Non-null `pat.pattern` is a NUL-terminated allocation of `pat.len + 1` bytes.
    let with_nul = unsafe { core::slice::from_raw_parts(pat.pattern, pat.len + 1) };
    let cstr = CStr::from_bytes_until_nul(with_nul).unwrap_or(c"");
    f(&with_nul[..pat.len], cstr, &pat)
}
#[inline(always)]
pub(super) fn write_pattern_slot(slot: PatternSlot, pat: Pattern) {
    with_spats(|slots| slots[slot as usize] = pat);
}
#[inline(always)]
pub(super) fn set_pattern_dir(slot: PatternSlot, dir: u8) {
    with_spats(|slots| slots[slot as usize].offset.dir = dir);
}
#[inline(always)]
pub(super) fn clear_pattern_slots() {
    with_spats(|slots| *slots = [ZERO_PATTERN, ZERO_PATTERN]);
}
#[inline(always)]
pub(super) fn set_saved_pattern_slot(slot: PatternSlot, pat: SavedPattern) {
    saved_spats.with(|cell| cell.borrow_mut()[slot as usize] = pat);
}
#[inline(always)]
pub(super) fn take_saved_pattern_slot(slot: PatternSlot) -> SavedPattern {
    saved_spats
        .with(|cell| core::mem::replace(&mut cell.borrow_mut()[slot as usize], SavedPattern::EMPTY))
}
#[inline(always)]
pub(super) fn set_saved_last_pattern(pat: SavedPattern) {
    saved_last_search_spat.with(|cell| *cell.borrow_mut() = pat);
}
#[inline(always)]
pub(super) fn take_saved_last_pattern() -> SavedPattern {
    saved_last_search_spat
        .with(|cell| core::mem::replace(&mut *cell.borrow_mut(), SavedPattern::EMPTY))
}
pub(super) fn save_mr_pattern() {
    let cur_pat = mr_pattern.load(core::sync::atomic::Ordering::Relaxed);
    let saved = if cur_pat.is_null() {
        None
    } else {
        let cur_len = mr_patternlen.load(core::sync::atomic::Ordering::Relaxed);
        // SAFETY: `mr_pattern` is readable for `mr_patternlen` bytes on the main thread.
        let bytes = unsafe { core::slice::from_raw_parts(cur_pat, cur_len) };
        Some(bytes.into())
    };
    saved_mr_pattern.with(|cell| *cell.borrow_mut() = saved);
}
#[inline(always)]
pub(super) fn take_saved_mr_pattern() -> Option<Box<[u8]>> {
    saved_mr_pattern.with(|cell| cell.borrow_mut().take())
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
pub fn highlight_option() -> *const i32 {
    globals::p_hls.get().cast_const().cast()
}
#[inline(always)]
pub fn pattern() -> &'static AtomicPtr<u8> {
    &mr_pattern
}
#[inline(always)]
pub fn pattern_len() -> &'static AtomicUsize {
    &mr_patternlen
}
#[inline(always)]
pub fn last_char() -> &'static AtomicU8 {
    &LASTC
}
#[inline(always)]
pub fn char_bytes() -> *mut u8 {
    lastc_bytes.with(|cell| cell.as_ptr().cast())
}
pub(super) fn set_last_char_bytes(bytes: &[u8]) {
    lastc_bytes.with_borrow_mut(|buf| {
        if bytes.is_empty() {
            buf.fill(0);
        } else {
            let n = bytes.len().min(buf.len());
            buf[..n].copy_from_slice(&bytes[..n]);
        }
    });
}
pub(super) fn clear_last_char_bytes() {
    lastc_bytes.with_borrow_mut(|buf| buf.fill(0));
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
pub fn current_buf() -> *const *mut c_void {
    globals::curbuf.get().cast_const().cast()
}
#[inline(always)]
pub fn current_win() -> *const *mut c_void {
    globals::curwin.get().cast_const().cast()
}
#[inline(always)]
pub fn cmd_flags() -> *const i32 {
    globals::cmdmod.get().cast_const().cast()
}
#[inline(always)]
pub fn ignorecase() -> *const i32 {
    globals::p_ic.get().cast_const().cast()
}
#[inline(always)]
pub fn smartcase() -> *const i32 {
    globals::p_scs.get().cast_const().cast()
}
#[inline(always)]
pub fn wrapscan() -> *const i32 {
    globals::p_ws.get().cast_const().cast()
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
pub fn cpo() -> *const *mut u8 {
    globals::p_cpo.get().cast_const().cast()
}
#[inline(always)]
pub fn reverse_insert() -> *const i32 {
    globals::p_ri.get().cast_const().cast()
}
#[inline(always)]
pub fn scrolloff() -> *mut i64 {
    globals::p_so.get().cast()
}
#[inline(always)]
pub fn sidescrolloff() -> *mut i64 {
    globals::p_siso.get().cast()
}
#[inline(always)]
pub fn matchtime() -> *const i64 {
    globals::p_mat.get().cast_const().cast()
}
#[inline(always)]
pub fn state() -> *mut i32 {
    globals::State.get().cast()
}
#[inline(always)]
pub fn fold_flags() -> *const u32 {
    globals::fdo_flags.get().cast_const().cast()
}
#[inline(always)]
pub fn key_typed() -> *const bool {
    globals::KeyTyped.get().cast_const().cast()
}
#[inline(always)]
pub fn max_search_count() -> *const i64 {
    globals::p_msc.get().cast_const().cast()
}
#[inline(always)]
pub fn stat_cache() -> *mut SearchStatCache {
    reovim_search_stat_cache.with(|cell| cell.as_ptr().cast())
}
pub(super) fn with_stat_cache<R>(f: impl FnOnce(&mut StatCacheEntry) -> R) -> R {
    reovim_search_stat_cache.with_borrow_mut(f)
}
#[inline(always)]
pub fn match_lines() -> *mut i32 {
    globals::search_match_lines.get().cast()
}
#[inline(always)]
pub fn match_endcol() -> *mut i32 {
    globals::search_match_endcol.get().cast()
}
#[inline(always)]
pub(super) fn set_match_span(lines: i32, endcol: i32) {
    write_global(&globals::search_match_lines, lines);
    write_global(&globals::search_match_endcol, endcol);
}
#[inline(always)]
pub(super) fn save_incremental_match() {
    saved_search_match_endcol.store(
        read_global(&globals::search_match_endcol),
        core::sync::atomic::Ordering::Relaxed,
    );
    saved_search_match_lines.store(
        read_global(&globals::search_match_lines),
        core::sync::atomic::Ordering::Relaxed,
    );
}
#[inline(always)]
pub(super) fn restore_incremental_match() {
    write_global(
        &globals::search_match_endcol,
        saved_search_match_endcol.load(core::sync::atomic::Ordering::Relaxed),
    );
    write_global(
        &globals::search_match_lines,
        saved_search_match_lines.load(core::sync::atomic::Ordering::Relaxed),
    );
}
#[inline(always)]
pub fn rows() -> *const i32 {
    globals::Rows.get().cast_const().cast()
}
#[inline(always)]
pub fn columns() -> *const i32 {
    globals::Columns.get().cast_const().cast()
}
#[inline(always)]
pub fn message_row() -> *const i32 {
    globals::msg_row.get().cast_const().cast()
}
#[inline(always)]
pub fn message_scrolled() -> *const i32 {
    globals::msg_scrolled.get().cast_const().cast()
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
    read_global::<i32, 4>(&globals::p_hls) != 0
}
#[inline(always)]
pub(super) fn ignorecase_val() -> i32 {
    read_global(&globals::p_ic)
}
#[inline(always)]
pub(super) fn is_ignorecase() -> bool {
    ignorecase_val() != 0
}
#[inline(always)]
pub(super) fn smartcase_val() -> i32 {
    read_global(&globals::p_scs)
}
#[inline(always)]
pub(super) fn is_smartcase() -> bool {
    smartcase_val() != 0
}
#[inline(always)]
pub(super) fn wrapscan_val() -> i32 {
    read_global(&globals::p_ws)
}
#[inline(always)]
pub(super) fn is_wrapscan() -> bool {
    wrapscan_val() != 0
}
#[inline(always)]
pub(super) fn set_wrapscan_val(val: i32) {
    write_global(&globals::p_ws, val);
}
#[inline(always)]
pub(super) fn cpo_contains(flag: u8) -> bool {
    with_cstr_global(&globals::p_cpo, |cstr| cstr.to_bytes().contains(&flag))
}
#[inline(always)]
pub(super) fn is_selection_exclusive() -> bool {
    with_cstr_global(&globals::p_sel, |cstr| {
        cstr.to_bytes().first() == Some(&b'e')
    })
}
#[inline(always)]
pub(super) fn reverse_insert_val() -> i32 {
    read_global(&globals::p_ri)
}
#[inline(always)]
pub(super) fn scrolloff_val() -> i64 {
    read_global(&globals::p_so)
}
#[inline(always)]
pub(super) fn set_scrolloff_val(val: i64) {
    write_global(&globals::p_so, val);
}
#[inline(always)]
pub(super) fn sidescrolloff_val() -> i64 {
    read_global(&globals::p_siso)
}
#[inline(always)]
pub(super) fn set_sidescrolloff_val(val: i64) {
    write_global(&globals::p_siso, val);
}
#[inline(always)]
pub(super) fn matchtime_val() -> i64 {
    read_global(&globals::p_mat)
}
#[inline(always)]
pub(super) fn editor_state() -> i32 {
    read_global(&globals::State)
}
#[inline(always)]
pub(super) fn set_editor_state(val: i32) {
    write_global(&globals::State, val);
}
#[inline(always)]
pub(super) fn fold_flags_val() -> u32 {
    read_global(&globals::fdo_flags)
}
#[inline(always)]
pub(super) fn is_key_typed() -> bool {
    read_global(&globals::KeyTyped)
}
#[inline(always)]
pub(super) fn max_search_count_val() -> i64 {
    read_global(&globals::p_msc)
}
#[inline(always)]
pub(super) fn maxmempattern_val() -> i64 {
    read_global(&globals::p_mmp)
}
#[inline(always)]
pub(super) fn cmd_flags_val() -> i32 {
    read_global(&globals::cmdmod)
}
#[inline(always)]
pub(super) fn rows_val() -> i32 {
    read_global(&globals::Rows)
}
#[inline(always)]
pub(super) fn columns_val() -> i32 {
    read_global(&globals::Columns)
}
#[inline(always)]
pub(super) fn message_row_val() -> i32 {
    read_global(&globals::msg_row)
}
#[inline(always)]
pub(super) fn message_scrolled_val() -> i32 {
    read_global(&globals::msg_scrolled)
}
#[inline(always)]
pub(super) fn is_interrupted() -> bool {
    read_global(&globals::got_int)
}

macro_rules! search_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `search.c` pointer and lifetime contract.
            unsafe { super::$target($($arg),*) }
        }
    };
}

macro_rules! state_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point caller upholds the retired `search.c` pointer and lifetime contract.
            unsafe { state::$target($($arg),*) }
        }
    };
}

macro_rules! state_entry_safe {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `search.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            state::$target($($arg),*)
        }
    };
}

search_entry!("search_regcomp", entry_search_regcomp, reovim_search_regcomp, (pat: *mut u8, patlen: usize, used_pat: *mut *mut u8, pat_save: i32, pat_use: i32, options: i32, regmatch: *mut crate::regex::MultiMatch) -> i32);
state_entry_safe!("get_search_pat", entry_get_search_pat, reovim_search_get_compiled, () -> *mut u8);
search_entry!("save_re_pat", entry_save_re_pat, reovim_save_re_pat, (idx: i32, pat: *mut u8, patlen: usize, magic: i32) -> ());
search_entry!("save_search_patterns", entry_save_search_patterns, reovim_save_search_patterns, () -> ());
search_entry!("restore_search_patterns", entry_restore_search_patterns, reovim_restore_search_patterns, () -> ());
state_entry_safe!("free_search_patterns", entry_free_search_patterns, reovim_search_free_patterns, () -> ());
search_entry!("save_last_search_pattern", entry_save_last_search_pattern, reovim_save_last_search_pattern, () -> ());
search_entry!("restore_last_search_pattern", entry_restore_last_search_pattern, reovim_restore_last_search_pattern, () -> ());
state_entry_safe!("last_search_pattern", entry_last_search_pattern, reovim_search_last_pattern, () -> *mut u8);
state_entry_safe!("last_search_pattern_len", entry_last_search_pattern_len, reovim_search_last_pattern_len, () -> usize);
state_entry!("ignorecase", entry_ignorecase, reovim_search_ignorecase, (pat: *mut u8) -> i32);
search_entry!("ignorecase_opt", entry_ignorecase_opt, reovim_ignorecase_opt, (pat: *mut u8, ic_in: i32, scs: i32) -> i32);
search_entry!("pat_has_uppercase", entry_pat_has_uppercase, reovim_pat_has_uppercase, (pat: *mut u8) -> bool);
state_entry_safe!("last_csearch", entry_last_csearch, reovim_search_last_character, () -> *const u8);
state_entry_safe!("last_csearch_forward", entry_last_csearch_forward, reovim_search_character_forward, () -> i32);
state_entry_safe!("last_csearch_until", entry_last_csearch_until, reovim_search_character_until, () -> i32);
search_entry!("set_last_csearch", entry_set_last_csearch, reovim_set_last_csearch, (c: i32, s: *mut u8, len: i32) -> ());
state_entry_safe!("set_csearch_direction", entry_set_csearch_direction, reovim_search_set_character_direction, (cdir: i32) -> ());
state_entry_safe!("set_csearch_until", entry_set_csearch_until, reovim_search_set_character_until, (t_cmd: i32) -> ());
state_entry_safe!("last_search_pat", entry_last_search_pat, reovim_search_last_used_pattern, () -> *mut u8);
state_entry_safe!("reset_search_dir", entry_reset_search_dir, reovim_search_reset_direction, () -> ());
search_entry!("set_last_search_pat", entry_set_last_search_pat, reovim_set_last_search_pat, (s: *const u8, idx: i32, magic: i32, setlast: bool) -> ());
search_entry!("last_pat_prog", entry_last_pat_prog, reovim_last_pat_prog, (regmatch: *mut crate::regex::MultiMatch) -> ());
search_entry!("searchit", entry_searchit, reovim_searchit, (win: *mut c_void, buf: *mut c_void, pos: *mut Position, end_pos: *mut Position, dir: i32, pat: *mut u8, patlen: usize, count: i32, options: i32, pat_use: i32, extra_arg: *mut SearchArgs) -> i32);
state_entry_safe!("set_search_direction", entry_set_search_direction, reovim_search_set_direction, (cdir: i32) -> ());
search_entry!("do_search", entry_do_search, reovim_do_search, (oap: *mut c_void, dirc: i32, search_delim: i32, pat: *mut u8, patlen: usize, count: i32, options: i32, sia: *mut SearchArgs) -> i32);
search_entry!("search_for_exact_line", entry_search_for_exact_line, reovim_search_for_exact_line, (buf: *mut c_void, pos: *mut Position, dir: i32, pat: *mut u8) -> i32);
search_entry!("searchc", entry_searchc, reovim_searchc, (cap: *mut c_void, t_cmd: bool) -> i32);
state_entry!("findmatch", entry_findmatch, reovim_search_find_match_default, (oap: *mut c_void, initc: i32) -> *mut Position);
search_entry!("findmatchlimit", entry_findmatchlimit, reovim_findmatchlimit, (oap: *mut c_void, initc: i32, flags: i32, maxtravel: i64) -> *mut Position);
search_entry!("check_linecomment", entry_check_linecomment, reovim_check_linecomment, (line: *const u8) -> i32);
search_entry!("showmatch", entry_showmatch, reovim_showmatch, (c: i32) -> ());
search_entry!("current_search", entry_current_search, reovim_current_search, (count: i32, forward: bool) -> i32);
state_entry_safe!("linewhite", entry_linewhite, reovim_search_line_white, (lnum: i32) -> bool);
state_entry!("get_search_pattern", entry_get_search_pattern, reovim_search_get_pattern, (pat: *mut Pattern) -> ());
state_entry!("get_substitute_pattern", entry_get_substitute_pattern, reovim_search_get_substitute, (pat: *mut Pattern) -> ());
state_entry_safe!("get_search_pattern_timestamp", entry_get_search_pattern_timestamp, reovim_search_pattern_timestamp, (substitute: bool) -> u64);
state_entry_safe!("search_pattern_cleared", entry_search_pattern_cleared, reovim_search_pattern_cleared, (substitute: bool) -> bool);
state_entry!("set_search_pattern", entry_set_search_pattern, reovim_search_set_pattern, (pat: Pattern) -> ());
state_entry!("set_substitute_pattern", entry_set_substitute_pattern, reovim_search_set_substitute, (pat: Pattern) -> ());
state_entry_safe!("set_last_used_pattern", entry_set_last_used_pattern, reovim_search_set_last_used, (is_substitute_pattern: bool) -> ());
state_entry_safe!("search_was_last_used", entry_search_was_last_used, reovim_search_used_last, () -> bool);

/// # Safety
/// Retains the C entry point of the retired `search.c`; same contract as the C function.
pub unsafe extern "C" fn f_searchcount(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: C entry point caller provides valid `argvars` and `rettv` Value pointers.
    unsafe { super::reovim_f_searchcount(argvars, rettv) }
}

/// # Safety
/// Retains the C entry point of the retired `search.c`; same contract as the C function.
pub use super::reovim_find_pattern_in_path as entry_find_pattern_in_path;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_char_utf8_encoding_and_slice_round_trip() {
        let saved: [u8; 33] = lastc_bytes.with_borrow(|buf| *buf);

        clear_last_char_bytes();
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
                changedtick: 0,
                pattern: ptr::null_mut(),
                pattern_len: 0,
                buffer: ptr::null_mut(),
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
    fn saved_pattern_slot_and_last_pattern_round_trip() {
        let prev_search = take_saved_pattern_slot(PatternSlot::Search);
        let prev_last = take_saved_last_pattern();

        let saved = SavedPattern {
            pattern: Some(b"needle".to_vec().into_boxed_slice()),
            magic: true,
            no_scs: true,
            timestamp: 42,
            offset: Offset {
                dir: b'?',
                line: true,
                end: false,
                amount: 3,
            },
            additional: ptr::null_mut(),
        };
        set_saved_pattern_slot(PatternSlot::Search, saved);
        let restored = take_saved_pattern_slot(PatternSlot::Search);
        assert_eq!(restored.pattern.as_deref(), Some(b"needle".as_slice()));
        assert!(restored.magic);
        assert!(restored.no_scs);
        assert_eq!(restored.timestamp, 42);
        assert_eq!(restored.offset.dir, b'?');
        assert_eq!(restored.offset.amount, 3);
        assert!(
            take_saved_pattern_slot(PatternSlot::Search)
                .pattern
                .is_none()
        );

        set_saved_last_pattern(SavedPattern {
            pattern: Some(b"last".to_vec().into_boxed_slice()),
            ..SavedPattern::EMPTY
        });
        let restored_last = take_saved_last_pattern();
        assert_eq!(restored_last.pattern.as_deref(), Some(b"last".as_slice()));
        assert!(take_saved_last_pattern().pattern.is_none());

        set_saved_pattern_slot(PatternSlot::Search, prev_search);
        set_saved_last_pattern(prev_last);
    }
}
