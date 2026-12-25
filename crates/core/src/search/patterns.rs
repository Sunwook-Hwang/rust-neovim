//! Searching, and what it remembers of the last patterns.
use core::{ffi::c_void, ptr};
#[path = "path.rs"]
pub(crate) mod path;
#[path = "remembered.rs"]
pub mod remembered;
#[path = "retired.rs"]
pub mod retired;
#[path = "state.rs"]
pub mod state;
use crate::value::abi_types::{CommandArguments, OperatorArguments};
pub use crate::value::abi_types::{SearchOffset as Offset, SearchPattern};
pub use path::reovim_find_pattern_in_path;
pub use remembered::{ExtraKeys, Pattern, SharedText};
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SearchStat {
    pub current: i32,
    pub count: i32,
    pub exact: bool,
    pub incomplete: i32,
    pub last_maxcount: i32,
}
#[repr(C)]
pub struct SearchStatCache {
    pub last: crate::value::mbyte::Position,
    pub stat: SearchStat,
    pub text: BufferText,
    pub pattern: *mut u8,
    pub pattern_len: usize,
}

/// Which text a search result was computed on: the buffer's number, which is never
/// reused (a wiped buffer's `buf_T` allocation is, with its changedtick restarting, #503),
/// and its changedtick.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BufferText {
    pub handle: i32,
    pub changedtick: i64,
}

impl BufferText {
    /// No buffer: handle 0 is never a buffer number.
    pub const NONE: Self = Self {
        handle: 0,
        changedtick: 0,
    };

    /// The current buffer's text identity, or [`Self::NONE`].
    pub fn current() -> Self {
        crate::value::window::host::curbuf_live().map_or(Self::NONE, |b| Self {
            handle: b.number(),
            changedtick: b.changedtick(),
        })
    }
}
#[repr(C)]
pub struct SearchArgs {
    pub stop_line: i32,
    pub time: *mut u64,
    pub timed_out: i32,
    pub wrapped: i32,
}
const SEARCHHOST_CHAR_CAPACITY: usize = 33;

/// `FDO_SEARCH`.
pub(crate) const FOLD_SEARCH: u32 = 64;

macro_rules! export {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Arguments and C-owned pattern slots satisfy the pinned operation's contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this exported search kernel.
            unsafe { $kernel($($arg),*) }
        }
    };
}
macro_rules! export_safe_abi {
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Called on the editor main thread with initialized search pattern state.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
}
#[inline]
fn curbuf_ptr() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr())
}
#[inline]
fn curwin_ptr() -> *mut c_void {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
}
#[inline]
fn read_cursor() -> crate::value::mbyte::Position {
    crate::value::window::host::curwin_live()
        .expect("live curwin")
        .read(reovim_base::typed_refs::win::CURSOR)
}
#[inline]
fn write_cursor(pos: crate::value::mbyte::Position) {
    crate::value::window::host::curwin_live_mut()
        .expect("live curwin")
        .write(reovim_base::typed_refs::win::CURSOR, pos);
}
/// Remembers `text` in the slot. Returns whether matches shown on the screen are now stale.
fn store_re_pat(
    slot: retired::PatternSlot,
    text: &SharedText,
    magic: bool,
    timestamp: u64,
) -> bool {
    retired::update_slot(slot, |pat| {
        *pat = Pattern {
            text: Some(text.clone()),
            magic,
            no_scs: reovim_base::editor_globals::no_smartcase(),
            unclosed: false,
            timestamp,
            offset: pat.offset,
            extra: None,
        };
    });
    retired::last_index().store(slot as i32, core::sync::atomic::Ordering::Relaxed);
    retired::is_hlsearch()
}
/// `save_re_pat()`: remembers a pattern that was given, not one that the slot already holds.
fn save_re_pat(slot: retired::PatternSlot, text: &SharedText, magic: bool) {
    if store_re_pat(slot, text, magic, time()) {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(self::retired::UPD_SOME_VALID);
    }
    crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);
}
/// # Safety
/// `pat` must be readable for `len` bytes on the editor main thread.
pub unsafe fn reovim_save_re_pat(index: i32, pat: *mut u8, len: usize, magic: i32) {
    let slot = retired::PatternSlot::from_index(index);
    if retired::read_slot(slot, |slot| slot.as_c_layout().pattern) == pat {
        return;
    }
    // SAFETY: Caller passes `pat` readable for `len` bytes; it is copied before anything else.
    let text = SharedText::new(unsafe { core::slice::from_raw_parts(pat, len) });
    save_re_pat(slot, &text, magic != 0);
}
fn save_search_patterns() {
    let old = retired::save_level().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    if old != 0 {
        return;
    }
    retired::save_patterns();
    retired::saved_index().store(
        retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        core::sync::atomic::Ordering::Relaxed,
    );
    retired::saved_highlight().store(
        reovim_base::editor_globals::no_hlsearch(),
        core::sync::atomic::Ordering::Relaxed,
    );
}
export_safe_abi!(reovim_save_search_patterns,save_search_patterns,() -> ());
fn restore_search_patterns() {
    let remaining = retired::save_level().fetch_sub(1, core::sync::atomic::Ordering::Relaxed) - 1;
    if remaining != 0 {
        return;
    }
    retired::restore_patterns();
    state::reovim_search_set_forward();
    retired::last_index().store(
        retired::saved_index().load(core::sync::atomic::Ordering::Relaxed),
        core::sync::atomic::Ordering::Relaxed,
    );
    crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(
        retired::saved_highlight().load(core::sync::atomic::Ordering::Relaxed),
    );
}
export_safe_abi!(reovim_restore_search_patterns,restore_search_patterns,() -> ());
fn save_last_search_pattern() {
    let level = retired::last_save_level().fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
    if level != 1 {
        return;
    }
    retired::save_last_pattern();
    retired::saved_last_index().store(
        retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        core::sync::atomic::Ordering::Relaxed,
    );
    retired::saved_last_highlight().store(
        reovim_base::editor_globals::no_hlsearch(),
        core::sync::atomic::Ordering::Relaxed,
    );
}
export_safe_abi!(reovim_save_last_search_pattern,save_last_search_pattern,() -> ());
fn restore_last_search_pattern() {
    let level = retired::last_save_level().fetch_sub(1, core::sync::atomic::Ordering::Relaxed) - 1;
    if level > 0 {
        return;
    }
    if level != 0 {
        crate::message::iemsg_cstr(
            c"restore_last_search_pattern() called more often than save_last_search_pattern()",
        );
        return;
    }
    retired::restore_last_pattern();
    state::reovim_search_set_forward();
    retired::last_index().store(
        retired::saved_last_index().load(core::sync::atomic::Ordering::Relaxed),
        core::sync::atomic::Ordering::Relaxed,
    );
    crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(
        retired::saved_last_highlight().load(core::sync::atomic::Ordering::Relaxed),
    );
}
export_safe_abi!(reovim_restore_last_search_pattern,restore_last_search_pattern,() -> ());
fn set_last_csearch_bytes(c: i32, bytes: &[u8], len: i32) {
    retired::last_char().store(c as u8, core::sync::atomic::Ordering::Relaxed);
    retired::char_len().store(len, core::sync::atomic::Ordering::Relaxed);
    if len != 0 {
        retired::set_last_char_bytes(bytes);
    } else {
        retired::clear_last_char_bytes();
    }
}
/// # Safety
/// `s` must be readable for `len` bytes when `len != 0` on the editor main thread.
pub unsafe fn reovim_set_last_csearch(c: i32, s: *mut u8, len: i32) {
    let bytes = if len != 0 {
        // SAFETY: Caller passes `s` readable for `len` bytes on the main thread.
        unsafe { core::slice::from_raw_parts(s, (len as usize).min(SEARCHHOST_CHAR_CAPACITY)) }
    } else {
        &[]
    };
    set_last_csearch_bytes(c, bytes, len);
}
fn apply_last_search_pat(
    pat_bytes: &[u8],
    index: i32,
    magic: bool,
    setlast: bool,
    timestamp: u64,
) -> bool {
    let slot = retired::PatternSlot::from_index(index);
    let text = (!pat_bytes.is_empty()).then(|| SharedText::new(pat_bytes));
    retired::update_slot(slot, |pat| {
        *pat = Pattern {
            text: text.clone(),
            magic,
            timestamp,
            ..Pattern::EMPTY
        };
    });
    state::reovim_search_set_forward();
    if setlast {
        retired::last_index().store(index, core::sync::atomic::Ordering::Relaxed);
    }
    if retired::save_level().load(core::sync::atomic::Ordering::Relaxed) != 0 {
        // Preserve the original source slot, including its offset and metadata.
        let saved = retired::pattern_slot(retired::PatternSlot::Search);
        retired::set_saved_pattern_slot(slot, Pattern { text, ..saved });
        retired::saved_index().store(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
    }
    retired::is_hlsearch()
        && index == retired::last_index().load(core::sync::atomic::Ordering::Relaxed)
        && !reovim_base::editor_globals::no_hlsearch()
}
unsafe fn set_last_search_pat(s: *const u8, index: i32, magic: i32, setlast: bool) {
    // SAFETY: `index` is 0 or 1 and `s` is null or a valid NUL-terminated pattern string.
    unsafe {
        let pat_bytes = if s.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(s.cast()).to_bytes()
        };
        if apply_last_search_pat(pat_bytes, index, magic != 0, setlast, time()) {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                self::retired::UPD_SOME_VALID,
            );
        }
    }
}
export!(reovim_set_last_search_pat,set_last_search_pat,(s:*const u8,index:i32,magic:i32,setlast:bool) -> ());
fn pat_has_uppercase_bytes(
    pat: &[u8],
    magic: i32,
    mut utf_len: impl FnMut(&[u8]) -> usize,
    mut utf_char: impl FnMut(&[u8]) -> i32,
    mut is_upper: impl FnMut(i32) -> bool,
) -> bool {
    let mut i = 0;
    while i < pat.len() {
        let cur = pat[i];
        let next = pat.get(i + 1).copied().unwrap_or(0);
        let len = if cur < 0x80 && next < 0x80 {
            1
        } else {
            utf_len(&pat[i..]).max(1)
        };
        if len > 1 {
            if is_upper(utf_char(&pat[i..])) {
                return true;
            }
            i = i.saturating_add(len);
        } else if cur == b'\\' && magic <= 3 {
            if matches!(next, b'_' | b'%') && pat.get(i + 2).copied().unwrap_or(0) != 0 {
                i += 3;
            } else if next != 0 {
                i += 2;
            } else {
                i += 1;
            }
        } else if matches!(cur, b'%' | b'_') && magic == 4 {
            i += if next != 0 { 2 } else { 1 };
        } else if is_upper(i32::from(cur)) {
            return true;
        } else {
            i += 1;
        }
    }
    false
}

const fn empty_multi_match() -> crate::regex::MultiMatch {
    const ZERO_POS: crate::regex::Pos = crate::regex::Pos { line: 0, col: 0 };
    crate::regex::MultiMatch {
        prog: ptr::null_mut(),
        start: [ZERO_POS; 10],
        end: [ZERO_POS; 10],
        col: 0,
        ic: 0,
        maxcol: 0,
    }
}

fn first_submatch_ref(rp: &crate::regex::MultiMatch) -> i32 {
    rp.start
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, pos)| (pos.line >= 0).then_some(i as i32))
        .unwrap_or(0)
}

fn prev_col_matches(
    line: &[u8],
    col: i32,
    ch: i32,
    head_off: impl FnOnce(usize) -> i32,
) -> (i32, bool) {
    let mut prev_col = col - 1;
    if prev_col > 0 && (prev_col as usize) < line.len() {
        prev_col -= head_off(prev_col as usize);
    }
    let matches = prev_col >= 0
        && (prev_col as usize) < line.len()
        && i32::from(line[prev_col as usize]) == ch;
    (prev_col, matches)
}

fn rawstring_delim(line: &[u8], start_col: usize) -> &[u8] {
    let begin = start_col.saturating_add(1).min(line.len());
    let rest = &line[begin..];
    match rest.iter().position(|&b| b == b'(') {
        Some(pos) => &rest[..pos],
        None => rest,
    }
}

fn line_has_rawstring_close(
    line: &[u8],
    start_col: usize,
    end_col: Option<usize>,
    delim: &[u8],
) -> bool {
    let begin = start_col.min(line.len());
    let limit = end_col.map_or(line.len(), |e| e.min(line.len()));
    if begin >= limit {
        return false;
    }
    for i in begin..limit {
        if line[i] == b')' {
            let after = &line[i + 1..];
            if after.starts_with(delim) && after.get(delim.len()) == Some(&b'"') {
                return true;
            }
        }
    }
    false
}

#[inline]
fn decode_utf8_char(bytes: &[u8]) -> i32 {
    crate::utf8::decode_with_length_slice(bytes).1
}

#[inline]
fn cluster_len(bytes: &[u8]) -> usize {
    crate::grapheme::cluster_len_slice::<false>(
        bytes,
        crate::value::mbyte::arabic_shaping(),
        |c1, c2, st| reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(st)),
    )
}

fn pat_has_uppercase(pat: &core::ffi::CStr) -> bool {
    let m = magic(pat);
    let bytes = pat.to_bytes();
    pat_has_uppercase_bytes(bytes, m, cluster_len, decode_utf8_char, |c| upper(c))
}
/// # Safety
/// `pat` must be a valid NUL-terminated regex pattern string.
pub unsafe fn reovim_pat_has_uppercase(pat: *mut u8) -> bool {
    // SAFETY: Caller guarantees `pat` is a valid NUL-terminated C string.
    pat_has_uppercase(unsafe { core::ffi::CStr::from_ptr(pat.cast()) })
}
fn ignorecase_opt(pat: &core::ffi::CStr, ic_in: i32, scs: i32) -> i32 {
    let mut ic = ic_in;
    if ic != 0
        && !reovim_base::editor_globals::no_smartcase()
        && scs != 0
        && !self::retired::reovim_search_infercase()
    {
        ic = i32::from(!pat_has_uppercase(pat));
    }
    reovim_base::editor_globals::set_no_smartcase(false);
    ic
}
/// # Safety
/// `pat` must be a valid NUL-terminated regex pattern string.
pub unsafe fn reovim_ignorecase_opt(pat: *mut u8, ic_in: i32, scs: i32) -> i32 {
    // SAFETY: Caller guarantees `pat` is a valid NUL-terminated C string.
    ignorecase_opt(unsafe { core::ffi::CStr::from_ptr(pat.cast()) }, ic_in, scs)
}
fn check_prevcol(bytes: &[u8], col: i32, ch: i32, prev: Option<&mut i32>) -> bool {
    let (prev_col, matched) = prev_col_matches(bytes, col, ch, |idx| {
        crate::value::mbyte::utf_head_off_slice(bytes, idx) as i32
    });
    if let Some(prev_out) = prev {
        *prev_out = prev_col;
    }
    matched
}
fn find_rawstring_end(
    line: &[u8],
    start: &crate::value::mbyte::Position,
    end: &crate::value::mbyte::Position,
) -> bool {
    let delim = rawstring_delim(line, start.col.max(0) as usize).to_vec();
    let Some(buf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    for n in start.line..=end.line {
        let start_col = if n == start.line {
            start.col.max(0) as usize + 1
        } else {
            0
        };
        let end_col = if n == end.line {
            Some(end.col.max(0) as usize)
        } else {
            None
        };
        if crate::storage::memline::native::with_buf_line(buf, n, |s_bytes| {
            line_has_rawstring_close(s_bytes, start_col, end_col, &delim)
        }) {
            return true;
        }
    }
    false
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MpsMatch {
    init: i32,
    find: i32,
    backwards: bool,
}

fn find_mps_in_slice(
    pairs_bytes: &[u8],
    init: i32,
    switchit: bool,
    decode_char: impl Fn(&[u8]) -> i32,
    cluster_len: impl Fn(&[u8]) -> usize,
) -> Option<MpsMatch> {
    let mut pos = 0usize;
    while pos < pairs_bytes.len() {
        let first = decode_char(&pairs_bytes[pos..]);
        let first_len = cluster_len(&pairs_bytes[pos..]).clamp(1, pairs_bytes.len() - pos);
        let second_pos = pos + first_len + 1;
        if second_pos >= pairs_bytes.len() {
            break;
        }
        let other = decode_char(&pairs_bytes[second_pos..]);
        if first == init {
            return Some(if switchit {
                MpsMatch {
                    init: other,
                    find: init,
                    backwards: true,
                }
            } else {
                MpsMatch {
                    init,
                    find: other,
                    backwards: false,
                }
            });
        }
        if other == init {
            return Some(if switchit {
                MpsMatch {
                    init: first,
                    find: init,
                    backwards: false,
                }
            } else {
                MpsMatch {
                    init,
                    find: first,
                    backwards: true,
                }
            });
        }
        let second_len =
            cluster_len(&pairs_bytes[second_pos..]).clamp(1, pairs_bytes.len() - second_pos);
        pos = second_pos + second_len;
        if pairs_bytes.get(pos) == Some(&b',') {
            pos += 1;
        }
    }
    None
}

fn is_showmatch_char_in_pairs(
    pairs_bytes: &[u8],
    ch: i32,
    reverse: bool,
    decode_char: impl Fn(&[u8]) -> i32,
    cluster_len_fn: impl Fn(&[u8]) -> usize,
) -> bool {
    let mut pos = 0usize;
    while pos < pairs_bytes.len() {
        if reverse && decode_char(&pairs_bytes[pos..]) == ch {
            return true;
        }
        let first_len = cluster_len_fn(&pairs_bytes[pos..]).clamp(1, pairs_bytes.len() - pos);
        let second_pos = pos + first_len + 1;
        if second_pos >= pairs_bytes.len() {
            return false;
        }
        if !reverse && decode_char(&pairs_bytes[second_pos..]) == ch {
            return true;
        }
        let second_len =
            cluster_len_fn(&pairs_bytes[second_pos..]).clamp(1, pairs_bytes.len() - second_pos);
        pos = second_pos + second_len;
        if pos >= pairs_bytes.len() {
            return false;
        }
        pos += 1;
    }
    false
}

fn find_mps_values(init: &mut i32, find: &mut i32, backwards: &mut bool, switchit: bool) {
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let pairs_bytes = curbuf.read_cstr_bytes(reovim_base::typed_refs::buf::MATCHPAIRS);
    if let Some(m) = find_mps_in_slice(pairs_bytes, *init, switchit, decode_utf8_char, cluster_len)
    {
        *init = m.init;
        *find = m.find;
        *backwards = m.backwards;
    }
}

/// A pattern to compile and what to remember of it.
struct PatternText<'a> {
    bytes: &'a [u8],
    /// How much of `bytes` is remembered as the last pattern.
    saved_len: usize,
}

impl<'a> PatternText<'a> {
    fn whole(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            saved_len: bytes.len(),
        }
    }
}

/// Whether a search back for the start of a comment (or of a raw string) can end on `line`. Asked
/// once a line: 'cindent' looks back to line 1 for every line and most lines cannot match.
fn may_open_comment(line: &[u8], raw: bool) -> bool {
    line.contains(if raw { &b'"' } else { &b'*' })
}

/// The remembered pattern that an empty pattern stands for: the one `which` names, 2 for the last.
fn named_slot(which: i32) -> retired::PatternSlot {
    retired::PatternSlot::from_index(if which == 2 {
        retired::last_index().load(core::sync::atomic::Ordering::Relaxed)
    } else {
        which
    })
}

/// Compiles `pattern`, or for an empty one the remembered pattern that `which` names, into
/// `matched`, and remembers it as `save` says. Returns the pattern that was compiled, `None` after
/// reporting why there is no program.
fn search_regcomp(
    pattern: PatternText<'_>,
    save: i32,
    which: i32,
    options: i32,
    matched: &mut crate::regex::MultiMatch,
) -> Option<SharedText> {
    use retired::PatternSlot;
    crate::regex::rc_did_emsg_set(false);
    let (text, saved, magic, source) = if pattern.bytes.is_empty() {
        let source = named_slot(which);
        let last = retired::pattern_slot(source);
        let Some(text) = last.text else {
            missing_pattern(which == 1);
            crate::regex::rc_did_emsg_set(true);
            return None;
        };
        reovim_base::editor_globals::set_no_smartcase(last.no_scs);
        (text.clone(), text, last.magic, Some(source))
    } else {
        let text = SharedText::new(pattern.bytes);
        if options & 0x20 != 0 {
            history(text.as_cstr(), pattern.saved_len);
        }
        let saved = if pattern.saved_len < pattern.bytes.len() {
            SharedText::new(&pattern.bytes[..pattern.saved_len])
        } else {
            text.clone()
        };
        (text, saved, magic_set(), None)
    };
    let reversed = crate::value::window::host::curwin_live().is_some_and(|w| {
        w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0
            && w.read_cstr_bytes(reovim_base::typed_refs::win::RLCMD)
                .first()
                == Some(&b's')
    });
    retired::set_compiled(if reversed {
        let reversed = reverse_bytes(text.as_cstr().to_bytes());
        SharedText::new(&reversed[..reversed.len().saturating_sub(1)])
    } else {
        saved.clone()
    });
    if options & 0x400 == 0 && retired::cmd_flags_val() & 0x1000 == 0 {
        if (save == 0 || save == 2) && source != Some(PatternSlot::Search) {
            save_re_pat(PatternSlot::Search, &saved, magic);
        }
        if (save == 1 || save == 2) && source != Some(PatternSlot::Substitute) {
            save_re_pat(PatternSlot::Substitute, &saved, magic);
        }
    }
    matched.ic = ignorecase_opt(
        text.as_cstr(),
        i32::from(reovim_base::option_values::IGNORECASE.get()),
        i32::from(reovim_base::option_values::SMARTCASE.get()),
    );
    matched.maxcol = 0;
    // SAFETY: `text` is NUL-terminated and only read.
    matched.prog = unsafe { crate::regex::reovim_vim_regcomp(text.as_c_ptr(), i32::from(magic)) };
    (!matched.prog.is_null()).then_some(text)
}
/// Compiles the pattern of a command on lines, as [`search_regcomp`] does.
pub fn compile_line_pattern(
    pattern: &core::ffi::CStr,
    save: i32,
    which: i32,
    options: i32,
    matched: &mut crate::regex::MultiMatch,
) -> Option<SharedText> {
    let pattern = PatternText::whole(pattern.to_bytes());
    search_regcomp(pattern, save, which, options, matched)
}
/// The pattern compiled last as messages show it: from its end when the window displays
/// right-to-left and 'rightleftcmd' says so.
pub fn displayed_pattern() -> Vec<u8> {
    retired::compiled().map_or_else(Vec::new, |text| text.as_cstr().to_bytes().to_vec())
}
/// # Safety
/// Arguments and C-owned pattern slots satisfy the pinned search compilation contract.
pub unsafe fn reovim_search_regcomp(
    pat: *mut u8,
    len: usize,
    used: *mut *mut u8,
    save: i32,
    which: i32,
    options: i32,
    matched: *mut crate::regex::MultiMatch,
) -> i32 {
    // SAFETY: Caller passes a null or NUL-terminated pattern and a valid `MultiMatch`.
    let (bytes, matched) = unsafe {
        let bytes = if pat.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(pat.cast()).to_bytes()
        };
        (bytes, &mut *matched)
    };
    let pattern = PatternText {
        bytes,
        saved_len: len,
    };
    let Some(text) = search_regcomp(pattern, save, which, options, matched) else {
        return 0;
    };
    if !used.is_null() {
        let used_pat = if bytes.is_empty() {
            text.as_c_ptr()
        } else {
            pat
        };
        // SAFETY: Caller passes a null or writable `used`; a remembered pattern stays in its slot.
        unsafe { *used = used_pat };
    }
    1
}
fn last_pat_prog(matched: &mut crate::regex::MultiMatch) {
    let last_idx = retired::last_index().load(core::sync::atomic::Ordering::Relaxed);
    if retired::read_slot(retired::PatternSlot::from_index(last_idx), |pat| {
        pat.text.is_none()
    }) {
        matched.prog = ptr::null_mut();
        return;
    }
    reovim_base::editor_globals::add_emsg_off(1);
    search_regcomp(PatternText::whole(&[]), 0, last_idx, 0x400, matched);
    reovim_base::editor_globals::add_emsg_off(-1);
}
/// # Safety
/// `matched` must be a valid writable `MultiMatch` pointer on the editor main thread.
pub unsafe fn reovim_last_pat_prog(matched: *mut crate::regex::MultiMatch) {
    // SAFETY: Caller passes a valid `MultiMatch` pointer on the main thread.
    let matched_ref = unsafe { &mut *matched };
    last_pat_prog(matched_ref);
}
fn find_linecomment_offset(line: &[u8], lisp: bool, is_in_string: impl Fn(i32) -> bool) -> i32 {
    let mut in_string = false;
    for (i, &b) in line.iter().enumerate() {
        let offset = i as i32;
        if lisp {
            if b == b'"' {
                if in_string {
                    if line.get(i.wrapping_sub(1)) != Some(&b'\\') {
                        in_string = false;
                    }
                } else if i == 0 || (i >= 2 && line[i - 1] != b'\\' && line[i - 2] != b'#') {
                    in_string = true;
                }
            } else if b == b';'
                && !in_string
                && (i < 2 || (line[i - 1] != b'\\' && line[i - 2] != b'#'))
                && !is_in_string(offset)
            {
                return offset;
            }
        } else if b == b'/'
            && line.get(i + 1) == Some(&b'/')
            && (i == 0 || line[i - 1] != b'*' || line.get(i + 2) != Some(&b'*'))
            && !is_in_string(offset)
        {
            return offset;
        }
    }
    i32::MAX
}

unsafe fn check_linecomment(line: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated `line` on the main thread.
    unsafe {
        let lisp = crate::value::window::host::curbuf_live()
            .is_some_and(|b| b.read(reovim_base::typed_refs::buf::LISP) != 0);
        let bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
        find_linecomment_offset(bytes, lisp, |offset| {
            crate::upcalls_l5_edit::reovim_upcall_l5e_ci_is_pos_in_string(line, offset) != 0
        })
    }
}
export!(reovim_check_linecomment,check_linecomment,(line:*const u8) -> i32);

struct CharSearchQuery<'a> {
    start_col: i32,
    dir: i32,
    count: i32,
    stop: bool,
    until: bool,
    target: CharTarget<'a>,
}

/// What `f`/`F`/`t`/`T` look for: one byte (`char_len` <= 1) or a multibyte cluster.
#[derive(Clone, Copy)]
enum CharTarget<'a> {
    Byte(i32),
    Cluster(&'a [u8]),
}

impl CharTarget<'_> {
    /// Byte length of the target (C `char_len`; a single byte is 1, never 0).
    fn len(self) -> i32 {
        match self {
            Self::Byte(_) => 1,
            Self::Cluster(cluster) => cluster.len() as i32,
        }
    }

    fn matches_at(self, line: &[u8], pos: usize) -> bool {
        match self {
            Self::Byte(byte) => line.get(pos).is_some_and(|&b| i32::from(b) == byte),
            Self::Cluster(cluster) => line
                .get(pos..)
                .is_some_and(|rest| rest.starts_with(cluster)),
        }
    }
}

/// Pure Safe Rust character-search kernel for `f`/`F`/`t`/`T` motions on a UTF-8 line slice.
fn find_char_in_line(line: &[u8], query: CharSearchQuery<'_>) -> Option<i32> {
    let mut col = query.start_col;
    let mut count = query.count;
    let mut stop = query.stop;
    let dir = query.dir;
    let len = line.len() as i32;
    let char_len = query.target.len();
    while count != 0 {
        count -= 1;
        loop {
            if dir > 0 {
                let cur = col.max(0) as usize;
                let step = cluster_len(&line[cur.min(line.len())..]) as i32;
                col += step.max(1);
                if col >= len {
                    return None;
                }
            } else {
                if col <= 0 {
                    return None;
                }
                let prev = (col - 1) as usize;
                col -= crate::value::mbyte::utf_head_off_slice(line, prev) as i32 + 1;
            }
            let pos = col as usize;
            let matched = query.target.matches_at(line, pos);
            if matched && stop {
                break;
            }
            stop = true;
        }
    }
    if query.until {
        col -= dir;
        if dir < 0 {
            col += char_len - 1;
        } else if col >= 0 && (col as usize) < line.len() {
            col -= crate::value::mbyte::utf_head_off_slice(line, col as usize) as i32;
        }
    }
    Some(col)
}
/// Pure Safe Rust line matcher for `search_for_exact_line`: returns the column after leading
/// ASCII blanks along with whether the line matches `pat` (full-line or prefix).
fn match_exact_line_bytes(
    line_bytes: &[u8],
    pat: &[u8],
    ignorecase: bool,
    adding_not_sol: bool,
    prefix_len: usize,
) -> (i32, bool) {
    let col = skip_ascii_blanks(line_bytes, 0);
    let rest = &line_bytes[col..];
    let matched = if adding_not_sol {
        compare(ignorecase, rest, pat) == 0
    } else {
        !rest.is_empty() && compare_prefix(ignorecase, rest, pat, prefix_len) == 0
    };
    (col as i32, matched)
}

fn find_exact_line_in_buf(
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    pos: &mut crate::value::mbyte::Position,
    dir: i32,
    pat_bytes: &[u8],
    compl_len: i32,
    adding_not_sol: bool,
) -> bool {
    let mut start = 0;
    let line_count = live_buf.read(reovim_base::typed_refs::buf::LINES);
    if line_count == 0 {
        return false;
    }
    debug_assert!(adding_not_sol || compl_len >= 0);
    let prefix_len = compl_len.max(0) as usize;
    let ignorecase = reovim_base::option_values::IGNORECASE.get();
    loop {
        pos.line += dir;
        if pos.line < 1 {
            if reovim_base::option_values::WRAPSCAN.get() {
                pos.line = line_count;
                wrap_warning(true);
            } else {
                pos.line = 1;
                break;
            }
        } else if pos.line > line_count {
            if reovim_base::option_values::WRAPSCAN.get() {
                pos.line = 1;
                wrap_warning(false);
            } else {
                pos.line = 1;
                break;
            }
        }
        if pos.line == start {
            break;
        }
        if start == 0 {
            start = pos.line;
        }
        let (col, matched) =
            crate::storage::memline::native::with_buf_line(live_buf, pos.line, |line_bytes| {
                match_exact_line_bytes(
                    line_bytes,
                    pat_bytes,
                    ignorecase,
                    adding_not_sol,
                    prefix_len,
                )
            });
        pos.col = col;
        if matched {
            return true;
        }
    }
    false
}

/// # Safety
/// `buf`, `pos`, and NUL-terminated `pat` must be valid on the editor main thread.
pub unsafe fn reovim_search_for_exact_line(
    buf: *mut c_void,
    pos: *mut crate::value::mbyte::Position,
    dir: i32,
    pat: *mut u8,
) -> i32 {
    // SAFETY: Caller passes valid `buf`, `pos`, and NUL-terminated `pat` on the main thread.
    let (live_buf, pat_bytes, pos_ref, compl_len, adding_not_sol) = unsafe {
        let Some(live_buf) = reovim_base::typed_refs::LiveBuffer::from_raw(buf) else {
            return 0;
        };
        let pat_bytes = core::ffi::CStr::from_ptr(pat.cast()).to_bytes();
        let len = crate::upcalls_l5_input::reovim_upcall_l5i_compl_len();
        let adding_not_sol = crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_adding()
            && !crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol();
        (live_buf, pat_bytes, &mut *pos, len, adding_not_sol)
    };
    i32::from(find_exact_line_in_buf(
        live_buf,
        pos_ref,
        dir,
        pat_bytes,
        compl_len,
        adding_not_sol,
    ))
}
fn run_char_search(
    mut c: i32,
    composing: &[u8],
    composing_len: i32,
    mut dir: i32,
    count: i32,
    mut until: bool,
    op: &mut OperatorArguments,
) -> bool {
    let mut stop = true;
    if c != 0 {
        if !reovim_base::editor_globals::key_stuffed() {
            retired::last_char().store(c as u8, core::sync::atomic::Ordering::Relaxed);
            retired::last_direction().store(dir, core::sync::atomic::Ordering::Relaxed);
            retired::last_until().store(until, core::sync::atomic::Ordering::Relaxed);
            if composing_len != 0 {
                retired::char_len().store(composing_len, core::sync::atomic::Ordering::Relaxed);
                retired::set_last_char_bytes(composing);
            } else {
                retired::char_len().store(
                    retired::set_last_char_from_code(c),
                    core::sync::atomic::Ordering::Relaxed,
                );
            }
        }
    } else {
        let last_c = retired::last_char().load(core::sync::atomic::Ordering::Relaxed);
        if last_c == 0 && retired::char_len().load(core::sync::atomic::Ordering::Relaxed) <= 1 {
            return false;
        }
        let prev_dir = retired::last_direction().load(core::sync::atomic::Ordering::Relaxed);
        dir = if dir != 0 { -prev_dir } else { prev_dir };
        until = retired::last_until().load(core::sync::atomic::Ordering::Relaxed);
        c = i32::from(last_c);
        if count == 1 && until && !retired::cpo_contains(b';') {
            stop = false;
        }
    }
    op.inclusive = dir != -1;
    let mut pos = read_cursor();
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    let char_len = retired::char_len().load(core::sync::atomic::Ordering::Relaxed);
    let cluster_len_bytes = if char_len > 1 {
        (char_len as usize).min(SEARCHHOST_CHAR_CAPACITY)
    } else {
        0
    };
    let Some(new_col) =
        crate::storage::memline::native::with_buf_line(curbuf, pos.line, |line_slice| {
            retired::with_last_char_bytes(cluster_len_bytes, |target_cluster| {
                find_char_in_line(
                    line_slice,
                    CharSearchQuery {
                        start_col: pos.col,
                        dir,
                        count,
                        stop,
                        until,
                        target: if target_cluster.is_empty() {
                            CharTarget::Byte(c)
                        } else {
                            CharTarget::Cluster(target_cluster)
                        },
                    },
                )
            })
        })
    else {
        return false;
    };
    pos.col = new_col;
    write_cursor(pos);
    true
}
/// `f`, `F`, `t` and `T`, and with `next` NUL the repeats `;` and `,`: move the cursor to the
/// character that `command` names.
pub fn search_char(command: &mut CommandArguments, until: bool) -> bool {
    let len = usize::try_from(command.composing_length).unwrap_or(0);
    let composing = &command.composing[..len.min(command.composing.len())];
    run_char_search(
        command.next,
        composing,
        command.composing_length,
        command.argument,
        command.count_one,
        until,
        &mut command.operator,
    )
}
/// # Safety
/// `cap` must point to a valid `CommandArguments` that nothing else uses during the call.
pub unsafe fn reovim_searchc(cap: *mut c_void, until: bool) -> i32 {
    // SAFETY: Caller passes a valid, unshared `CommandArguments`.
    i32::from(search_char(unsafe { &mut *cap.cast() }, until))
}
fn is_zero_width(
    pattern_opt: Option<&[u8]>,
    move_to: bool,
    cur: &crate::value::mbyte::Position,
    direction: i32,
) -> i32 {
    let mut result = -1;
    let errors = reovim_base::editor_globals::called_emsg();
    let last;
    let pat_bytes = match pattern_opt {
        Some(pat) => pat,
        None => {
            let slot = retired::PatternSlot::from_index(
                retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            );
            last = retired::pattern_slot(slot);
            last.bytes()
        }
    };
    let mut matched = empty_multi_match();
    if search_regcomp(PatternText::whole(pat_bytes), 0, 0, 0x400, &mut matched).is_none() {
        return -1;
    }
    matched.start[0].col = -1;
    let mut pos = if move_to {
        crate::value::mbyte::Position {
            line: 0,
            col: 0,
            extra: 0,
        }
    } else {
        *cur
    };
    let live_win = crate::value::window::host::curwin_live();
    let live_buf = crate::value::window::host::curbuf_live();
    let found = searchit(
        SearchQuery {
            win: live_win,
            buf: live_buf,
            dir: direction,
            pat: pat_bytes,
            saved_len: pat_bytes.len(),
            count: 1,
            options: 0x400 + if move_to { 0 } else { 0x100 },
            pat_use: 0,
        },
        &mut pos,
        None,
        None,
    ) != 0;
    // SAFETY: Called on the main thread with valid buffer, window, and compiled `matched`.
    unsafe {
        if found {
            let nmatched;
            loop {
                matched.start[0].col += 1;
                let count = crate::regex::reovim_vim_regexec_multi(
                    &mut matched,
                    curwin_ptr(),
                    curbuf_ptr(),
                    pos.line,
                    matched.start[0].col,
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                if count != 0
                    || matched.prog.is_null()
                    || !(if direction == 1 {
                        matched.start[0].col < pos.col
                    } else {
                        matched.start[0].col > pos.col
                    })
                {
                    nmatched = count;
                    break;
                }
            }
            if reovim_base::editor_globals::called_emsg() == errors {
                result = i32::from(
                    nmatched != 0
                        && matched.start[0].line == matched.end[0].line
                        && matched.start[0].col == matched.end[0].col,
                );
            }
        }
        crate::regex::entry_vim_regfree(matched.prog);
    }
    result
}
fn showmatch(c: i32) {
    use crate::value::window::host as win_host;
    use reovim_base::typed_refs::{buf, win};
    let w = win_host::curwin_live().expect("live curwin in showmatch");
    let win_so = w.read(win::SCROLLOFF);
    let win_siso = w.read(win::SIDESCROLLOFF);
    let pairs_bytes = win_host::curbuf_live()
        .expect("live curbuf in showmatch")
        .read_cstr_bytes(buf::MATCHPAIRS);
    let reverse =
        (w.read(win::RIGHTLEFT) ^ i32::from(reovim_base::option_values::REVINS.get())) != 0;
    if !is_showmatch_char_in_pairs(pairs_bytes, c, reverse, decode_utf8_char, cluster_len) {
        return;
    }
    let Some(mut matched) = find_match_pos() else {
        beep_match();
        return;
    };
    let w = win_host::curwin_live().expect("live curwin in showmatch");
    if matched.line < w.read(win::TOPLINE) || matched.line >= w.read(win::BOTLINE) {
        return;
    }
    if w.read(win::WRAP) == 0 {
        let col = match_col(&mut matched);
        let w = win_host::curwin_live().expect("live curwin in showmatch");
        let left = w.read(win::LEFTCOL);
        let width = w.read(win::VIEW_WIDTH);
        if col < left || col >= left + width {
            return;
        }
    }
    let saved = read_cursor();
    let saved_so = if win_so >= 0 {
        win_so
    } else {
        retired::scrolloff_val()
    };
    let saved_siso = if win_siso >= 0 {
        win_siso
    } else {
        retired::sidescrolloff_val()
    };
    let mut w_mut = win_host::curwin_live_mut().expect("live curwin in showmatch");
    let virtcol = w_mut.read(win::VIRTUAL_COLUMN);
    if reovim_base::editor_globals::dollar_vcol() >= 0
        && reovim_base::editor_globals::dollar_vcol() <= virtcol
    {
        reovim_base::editor_globals::set_dollar_vcol(-1);
    }
    w_mut.write(win::VIRTUAL_COLUMN, virtcol + 1);
    let dollar = reovim_base::editor_globals::dollar_vcol();
    let state = retired::editor_state();
    retired::set_editor_state(0x6010);
    w_mut.write(win::CURSOR, matched);
    if win_so >= 0 {
        w_mut.write(win::SCROLLOFF, 0);
    } else {
        retired::set_scrolloff_val(0);
    }
    if win_siso >= 0 {
        w_mut.write(win::SIDESCROLLOFF, 0);
    } else {
        retired::set_sidescrolloff_val(0);
    }
    // SAFETY: Called on the editor main thread with valid UI/screen, cursor, and timer state.
    unsafe {
        cursor_shape();
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(false);
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        flush();
        reovim_base::editor_globals::set_dollar_vcol(dollar);
        if retired::cpo_contains(b'm') {
            delay(
                (retired::matchtime_val() as u64)
                    .wrapping_mul(100)
                    .wrapping_add(8),
                true,
            );
        } else if !char_available() {
            delay(
                (retired::matchtime_val() as u64)
                    .wrapping_mul(100)
                    .wrapping_add(9),
                false,
            );
        }
        write_cursor(saved);
        if win_so >= 0 {
            win_host::curwin_live_mut()
                .expect("live curwin in showmatch")
                .write(win::SCROLLOFF, saved_so);
        } else {
            retired::set_scrolloff_val(saved_so);
        }
        if win_siso >= 0 {
            win_host::curwin_live_mut()
                .expect("live curwin in showmatch")
                .write(win::SIDESCROLLOFF, saved_siso);
        } else {
            retired::set_sidescrolloff_val(saved_siso);
        }
        retired::set_editor_state(state);
        cursor_shape();
    }
}
export_safe_abi!(reovim_showmatch,showmatch,(c:i32) -> ());
fn current_search(count: i32, forward: bool) -> i32 {
    use crate::value::mbyte::Position;
    let saved_wrap = reovim_base::option_values::WRAPSCAN.get();
    let less = |a: Position, b: Position| (a.line, a.col) < (b.line, b.col);
    {
        let visual = &reovim_base::editor_globals::VISUAL;
        let visual_active = reovim_base::editor_globals::visual_active();
        let saved_visual = visual.get();
        let cur_slot = retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        );
        let sel_exclusive = retired::is_selection_exclusive();
        if visual_active && sel_exclusive && less(visual.get(), read_cursor()) {
            let mut cur = read_cursor();
            move_position(&mut cur, false, false);
            write_cursor(cur);
        }
        let skip = forward && visual_active && less(read_cursor(), visual.get());
        let mut pos = read_cursor();
        let original = pos;
        if visual_active {
            move_position(&mut pos, forward, true);
        }
        let cur_cursor = read_cursor();
        let zero = retired::with_pattern_view(cur_slot, |pat_bytes, _, pat| {
            let pat_opt = pat.text.is_some().then_some(pat_bytes);
            is_zero_width(pat_opt, true, &cur_cursor, 1)
        });
        if zero == -1 {
            return 0;
        }
        let mut end = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        for round in 0..2 {
            let dir = if forward {
                if round == 0 && skip {
                    continue;
                }
                round != 0
            } else {
                round == 0
            };
            let flags = if !dir && zero == 0 { 0x40 } else { 0 };
            end = pos;
            if round == 0 {
                reovim_base::option_values::WRAPSCAN.set(false);
            }
            let last = retired::pattern_slot(cur_slot);
            let result = searchit(
                SearchQuery {
                    win: crate::value::window::host::curwin_live(),
                    buf: crate::value::window::host::curbuf_live(),
                    dir: if dir { 1 } else { -1 },
                    pat: last.bytes(),
                    saved_len: last.bytes().len(),
                    count: if round == 0 { 1 } else { count },
                    options: 0x400 | flags,
                    pat_use: 0,
                },
                &mut pos,
                Some(&mut end),
                None,
            );
            reovim_base::option_values::WRAPSCAN.set(saved_wrap);
            if round == 1 && result == 0 {
                write_cursor(original);
                if visual_active {
                    visual.set(saved_visual);
                }
                return 0;
            } else if round == 0 && result == 0 {
                if forward {
                    pos = Position {
                        line: 0,
                        col: 0,
                        extra: 0,
                    };
                } else if let Some(buf) =
                    crate::value::window::host::curwin_live().and_then(|w| w.buffer())
                {
                    pos.line = buf.read(reovim_base::typed_refs::buf::LINES);
                    pos.col = crate::storage::memline::native::with_buf_line(buf, pos.line, |s| {
                        s.len() as i32
                    });
                } else {
                    pos.line = 0;
                    pos.col = 0;
                }
            }
        }
        if !visual_active {
            visual.set(pos);
        }
        write_cursor(end);
        if less(visual.get(), end) && forward {
            if skip {
                write_cursor(pos);
            } else {
                let mut cur = read_cursor();
                move_position(&mut cur, false, false);
                write_cursor(cur);
            }
        } else if visual_active && less(read_cursor(), visual.get()) && forward {
            write_cursor(pos);
        }
        reovim_base::editor_globals::set_visual_active(true);
        reovim_base::editor_globals::set_visual_mode(118);
        if sel_exclusive {
            if forward && !less(read_cursor(), visual.get()) {
                let mut cur = read_cursor();
                move_position(&mut cur, true, false);
                write_cursor(cur);
            } else if !forward && !less(visual.get(), read_cursor()) {
                visual.update(|v| {
                    move_position(v, true, false);
                });
            }
        }
        if retired::fold_flags_val() & FOLD_SEARCH != 0 && reovim_base::editor_globals::key_typed()
        {
            fold_open();
        }
        start_select();
        setmouse();
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(
            self::retired::UPD_INVERTED,
        );
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
        1
    }
}
export_safe_abi!(reovim_current_search,current_search,(count:i32,forward:bool) -> i32);
fn format_search_stat_label(
    stat: &SearchStat,
    maxcount: i32,
    reversed: bool,
    wrapped: bool,
) -> Vec<u8> {
    let base = if stat.incomplete == 1 {
        String::from("[?/??]")
    } else if stat.count > maxcount && stat.current > maxcount {
        format!("[>{maxcount}/>{maxcount}]")
    } else if stat.count > maxcount {
        if reversed {
            format!("[>{maxcount}/{}]", stat.current)
        } else {
            format!("[{}/>{maxcount}]", stat.current)
        }
    } else if reversed {
        format!("[{}/{}]", stat.count, stat.current)
    } else {
        format!("[{}/{}]", stat.current, stat.count)
    };
    let mut out = base.into_bytes();
    out.truncate(15);
    if wrapped && out.len() + 2 < 16 {
        let mut prefixed = Vec::with_capacity(out.len() + 2);
        prefixed.extend_from_slice(b"W ");
        prefixed.extend_from_slice(&out);
        out = prefixed;
    }
    out
}

fn write_search_stat_right_aligned(message: &mut [u8], label: &[u8]) {
    let take = label.len().min(message.len());
    let start = message.len() - take;
    message[start..].copy_from_slice(&label[..take]);
}

#[allow(clippy::too_many_arguments)]
fn cmdline_search_stat(
    dir: i32,
    pos: &mut crate::value::mbyte::Position,
    cursor: &mut crate::value::mbyte::Position,
    wrapped: bool,
    message: &mut [u8],
    recompute: bool,
    maxcount: i32,
    timeout: i32,
) {
    let mut stat = SearchStat::default();
    update_search_stat(dir, pos, cursor, &mut stat, recompute, maxcount, timeout);
    if stat.current <= 0 {
        return;
    }
    let reversed = crate::value::window::host::curwin_live().is_some_and(|w| {
        w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0
            && w.read_cstr_bytes(reovim_base::typed_refs::win::RLCMD)
                .first()
                == Some(&b's')
    });
    let label = format_search_stat_label(&stat, maxcount, reversed, wrapped);
    let capacity = message.len().saturating_sub(1);
    write_search_stat_right_aligned(&mut message[..capacity], &label);
    if let Ok(cstr) = core::ffi::CStr::from_bytes_until_nul(message) {
        show_count(cstr);
    }
}
fn parse_searchcount_scalar_opts(
    dict: crate::value::DictRef<'_>,
    maxcount: &mut i32,
    timeout: &mut i32,
    recompute: &mut bool,
    pattern: &mut Option<Vec<u8>>,
) -> bool {
    for (key, target) in [
        (b"timeout".as_slice(), 0),
        (b"maxcount".as_slice(), 1),
        (b"recompute".as_slice(), 2),
    ] {
        if let Some(val) = dict.find_value(key) {
            let Some(number) = val.number_checked() else {
                return false;
            };
            match target {
                0 => *timeout = number as i32,
                1 => *maxcount = number as i32,
                _ => *recompute = number != 0,
            }
        }
    }
    if let Some(val) = dict.find_value(b"pattern") {
        let mut numbuf = [0u8; 65];
        let Some(pat_bytes) = val.str_bytes(&mut numbuf) else {
            return false;
        };
        *pattern = Some(pat_bytes.to_vec());
    }
    true
}

fn searchcount_stat_entries(stat: &SearchStat) -> [(&'static [u8], i64); 5] {
    [
        (b"current", i64::from(stat.current)),
        (b"total", i64::from(stat.count)),
        (b"exact_match", i64::from(stat.exact)),
        (b"incomplete", i64::from(stat.incomplete)),
        (b"maxcount", i64::from(stat.last_maxcount)),
    ]
}

unsafe fn f_searchcount(args: *mut crate::value::Value, ret: *mut crate::value::Value) {
    use crate::value::{EvalArgs, ValueMut, reovim_tv_get_number_chk};
    // SAFETY: Caller passes valid `typval_T` `argvars` and `rettv` pointers on the main thread.
    unsafe {
        let mut pos = read_cursor();
        let mut pattern: Option<Vec<u8>> = None;
        let mut maxcount = retired::max_search_count_val() as i32;
        let mut timeout = 40;
        let mut recompute = true;
        let eval_args = EvalArgs::from_raw(args);
        let mut ret_val = ValueMut::from_raw(ret);
        let Some(mut ret_dict) = ret_val.alloc_dict() else {
            return;
        };
        if !eval_args.is_empty() {
            let Some(dict) = eval_args.check_dict(0) else {
                return;
            };
            if !parse_searchcount_scalar_opts(
                dict,
                &mut maxcount,
                &mut timeout,
                &mut recompute,
                &mut pattern,
            ) {
                return;
            }
            if let Some(val) = dict.find_value(b"pos") {
                if val.kind() != 4 {
                    invalid_count_pos(c"pos");
                    return;
                }
                let list = (*val.as_ptr()).list_ptr();
                if list.is_null() || (*list).len() != 3 {
                    invalid_count_pos(c"List format should be [lnum, col, off]");
                    return;
                }
                let mut error = false;
                for index in 0..3 {
                    if let Some(value) = (*list).find(index) {
                        let number = reovim_tv_get_number_chk(value, &mut error) as i32;
                        if error {
                            return;
                        }
                        match index {
                            0 => pos.line = number,
                            1 => pos.col = number.wrapping_sub(1),
                            _ => pos.extra = number,
                        }
                    }
                }
            }
        }
        save_last_search_pattern();
        state::reovim_search_save_incremental();
        let pat_slot_kind = retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        );
        let should_count = pattern.as_ref().is_none_or(|p| !p.is_empty());
        if should_count {
            if let Some(pat_bytes) = pattern.as_deref() {
                let text = SharedText::new(pat_bytes);
                retired::update_slot(pat_slot_kind, |pat| {
                    pat.text = Some(text);
                    pat.unclosed = false;
                });
            }
            let has_pattern = retired::read_slot(pat_slot_kind, |pat| !pat.bytes().is_empty());
            if has_pattern {
                let mut stat = SearchStat::default();
                let pos_copy = pos;
                update_search_stat(
                    0, &pos_copy, &pos_copy, &mut stat, recompute, maxcount, timeout,
                );
                for (key, number) in searchcount_stat_entries(&stat) {
                    ret_dict.add_number(key, number);
                }
            }
        }
        restore_last_search_pattern();
        state::reovim_search_restore_incremental();
    }
}
export!(reovim_f_searchcount,f_searchcount,(args:*mut crate::value::Value,ret:*mut crate::value::Value)->());

use std::cell::RefCell;

/// Everything besides the pattern bytes that decides where a pattern matches: the buffer
/// text and the inputs `search_regcomp` hands to the regex compiler (effective ignore-case
/// after 'smartcase', effective magic).
#[derive(Clone, Copy, PartialEq, Eq)]
struct IndexKey {
    text: BufferText,
    /// on_bytes sees changed text before changedtick moves (#116).
    splice_epoch: u64,
    ic: i32,
    magic: bool,
    /// The options every compile reads; `is_indexable_pattern` excludes other editor state.
    compile_options: reovim_base::globals_retired::RegexCompileKey,
    /// A warm index must not hide a reduced regex execution limit.
    maxmem: i64,
    /// `'cpoptions'` contains `c` (forward search resumes at the end of a match).
    cpo_c: bool,
}

struct MatchIndex {
    key: IndexKey,
    pattern: Box<[u8]>,
    /// Sorted single-line match spans `(start, end)`, in the order searchit finds them.
    positions: Vec<(crate::value::mbyte::Position, crate::value::mbyte::Position)>,
}

impl MatchIndex {
    fn matches_key(&self, key: IndexKey, pattern: &[u8]) -> bool {
        self.key == key && self.pattern.as_ref() == pattern
    }
}

fn index_key(text: BufferText, ic: i32, magic: bool) -> IndexKey {
    IndexKey {
        text,
        splice_epoch: crate::storage::updates::SPLICE_EPOCH
            .load(std::sync::atomic::Ordering::Relaxed),
        ic,
        magic,
        compile_options: crate::regex::compile_options_key(),
        maxmem: retired::maxmempattern_val(),
        cpo_c: retired::cpo_contains(b'c'),
    }
}

/// `ignorecase_opt` without its `no_smartcase` reset: the ignore-case value
/// `search_regcomp(NULL, RE_LAST)` would compile the last pattern with.
fn last_pattern_ic(pat: &core::ffi::CStr, no_scs: bool) -> i32 {
    let ic = i32::from(reovim_base::option_values::IGNORECASE.get());
    if ic != 0
        && !no_scs
        && reovim_base::option_values::SMARTCASE.get()
        && !retired::reovim_search_infercase()
    {
        i32::from(!pat_has_uppercase(pat))
    } else {
        ic
    }
}

thread_local! {
    static MATCH_INDEX: RefCell<Option<MatchIndex>> = const { RefCell::new(None) };
}

fn stat_from_match_index(
    key: IndexKey,
    pat_bytes: &[u8],
    pos: crate::value::mbyte::Position,
    maxcount: i32,
) -> Option<(i32, i32, bool, i32)> {
    let order = |p: crate::value::mbyte::Position| (p.line, p.col, p.extra);
    MATCH_INDEX.with_borrow(|slot| {
        let idx = slot.as_ref()?;
        if !idx.matches_key(key, pat_bytes) {
            return None;
        }
        let total = idx.positions.len() as i32;
        let pos_idx = idx
            .positions
            .partition_point(|&(s, _)| order(s) <= order(pos));
        let (count, incomplete) = if maxcount > 0 && total > maxcount {
            (maxcount + 1, 2)
        } else {
            (total, 0)
        };
        // The scan includes the match that exceeds maxcount, but no later matches.
        let current = pos_idx.min(count as usize);
        let exact = idx.positions[..current]
            .iter()
            .any(|&(_, e)| order(pos) < order(e));
        Some((current as i32, count, exact, incomplete))
    })
}

#[derive(Clone, Copy)]
enum IndexLookup {
    Miss,
    NotFound,
    Found {
        start: crate::value::mbyte::Position,
        end: crate::value::mbyte::Position,
        wrapped: bool,
    },
}

fn lookup_match_index(
    key: IndexKey,
    pat_bytes: &[u8],
    start_pos: crate::value::mbyte::Position,
    dir: i32,
    count: i32,
    include_start: bool,
    wrap: bool,
) -> IndexLookup {
    let order = |p: crate::value::mbyte::Position| (p.line, p.col, p.extra);
    MATCH_INDEX.with_borrow(|slot| {
        let Some(idx) = slot.as_ref() else {
            return IndexLookup::Miss;
        };
        if !idx.matches_key(key, pat_bytes) {
            return IndexLookup::Miss;
        }
        let n = idx.positions.len();
        if n == 0 {
            return IndexLookup::Miss;
        }
        let mut cur = start_pos;
        let mut wrapped = false;
        let mut found_idx: usize = 0;
        for _ in 0..count.max(1) {
            if dir == 1 {
                let i = if include_start {
                    idx.positions
                        .partition_point(|&(s, _)| order(s) < order(cur))
                } else {
                    idx.positions
                        .partition_point(|&(s, _)| order(s) <= order(cur))
                };
                if i < n {
                    found_idx = i;
                } else if wrap {
                    found_idx = 0;
                    wrapped = true;
                } else {
                    return IndexLookup::NotFound;
                }
            } else {
                let i = if include_start {
                    idx.positions
                        .partition_point(|&(s, _)| order(s) <= order(cur))
                } else {
                    idx.positions
                        .partition_point(|&(s, _)| order(s) < order(cur))
                };
                if i > 0 {
                    found_idx = i - 1;
                } else if wrap {
                    found_idx = n - 1;
                    wrapped = true;
                } else {
                    return IndexLookup::NotFound;
                }
            }
            cur = idx.positions[found_idx].0;
        }
        let (start, end) = idx.positions[found_idx];
        IndexLookup::Found {
            start,
            end,
            wrapped,
        }
    })
}

/// Returns `true` if every match of `pat` is fixed by the buffer text, the key
/// options and nothing else: no anchors, lookaround, `\zs`, multi-line atoms,
/// cursor/window/line atoms (`\%`), capture groups (submatch return), back references, `~` (last substitute),
/// very-magic mode, or `'iskeyword'`/`'isident'`/`'isfname'`/`'isprint'` classes.
fn is_indexable_pattern(pat: &[u8]) -> bool {
    if pat.is_empty() || pat.windows(2).any(|w| w == b"[:") {
        return false;
    }
    let mut i = 0usize;
    while i < pat.len() {
        match pat[i] {
            b'^' | b'$' | b'~' => return false,
            b'\\' => {
                let Some(&next) = pat.get(i + 1) else {
                    return false;
                };
                if matches!(
                    next,
                    b'%' | b'n'
                        | b'_'
                        | b'z'
                        | b'='
                        | b'@'
                        | b'v'
                        | b'~'
                        | b'<'
                        | b'>'
                        | b'k'
                        | b'K'
                        | b'i'
                        | b'I'
                        | b'f'
                        | b'F'
                        | b'p'
                        | b'P'
                        | b'('
                        | b'1'..=b'9'
                ) {
                    return false;
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    true
}

/// Look up the next hlsearch match on 1-based line `lnum` starting at or after
/// `min_col` in the shared `MatchIndex`.
///
/// Returns:
/// - `None` if no valid complete index exists for the active search pattern/buffer.
/// - `Some(Some((start_col, end_col)))` if a match exists on `lnum` at/after `min_col`.
/// - `Some(None)` if `lnum` has no matches at/after `min_col`.
///
/// # Safety
/// Must be called on the editor main thread with a valid buffer pointer.
pub fn lookup_hl_match(
    buf: *mut c_void,
    lnum: i32,
    min_col: i32,
    ic: i32,
) -> Option<Option<(i32, i32)>> {
    if crate::value::window::host::curbuf_live().is_none_or(|b| b.as_ptr() != buf) {
        return None;
    }
    let pat_slot_kind = retired::PatternSlot::from_index(
        retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
    );
    retired::with_pattern_view(pat_slot_kind, |pat_bytes, _, pat_slot| {
        if pat_bytes.is_empty() {
            return None;
        }
        let magic = pat_slot.magic;
        MATCH_INDEX.with_borrow(|slot| {
            let idx = slot.as_ref()?;
            let key = index_key(BufferText::current(), ic, magic);
            if !idx.matches_key(key, pat_bytes) {
                return None;
            }
            let pos = idx
                .positions
                .partition_point(|&(s, _)| (s.line, s.col) < (lnum, min_col));
            if let Some(&(s, e)) = idx.positions.get(pos)
                && s.line == lnum
            {
                return Some(Some((s.col, e.col)));
            }
            Some(None)
        })
    })
}

#[allow(clippy::too_many_arguments)]
fn update_search_stat(
    dir: i32,
    pos: &crate::value::mbyte::Position,
    cursor: &crate::value::mbyte::Position,
    stat: &mut SearchStat,
    recompute: bool,
    maxcount: i32,
    timeout: i32,
) {
    use crate::value::mbyte::Position;
    let order = |p: Position| (p.line, p.col, p.extra);
    let saved_wrap = reovim_base::option_values::WRAPSCAN.get();
    let p = *pos;
    *stat = SearchStat::default();
    retired::with_stat_cache(|entry| {
        if dir == 0 && !recompute && order(entry.cache.last) != (0, 0, 0) {
            *stat = entry.cache.stat;
            return;
        }
        entry.cache.stat.last_maxcount = maxcount;
        let wrapped = (dir == 63 && order(entry.cache.last) < order(p))
            || (dir == 47 && order(p) < order(entry.cache.last));
        let pat_slot_kind = retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        );
        let cur_text = BufferText::current();
        retired::with_pattern_view(pat_slot_kind, |pat_bytes, pat_cstr, pattern| {
            let cur_key = index_key(
                cur_text,
                if pat_bytes.is_empty() {
                    0
                } else {
                    last_pattern_ic(pat_cstr, pattern.no_scs)
                },
                pattern.magic,
            );

            let cache_pat_matches = entry.pattern_matches(pat_bytes);
            if !(entry.cache.text == cur_text
                && cache_pat_matches
                && order(entry.cache.last) == order(*cursor))
                || wrapped
                || entry.cache.stat.current < 0
                || (maxcount > 0 && entry.cache.stat.current > maxcount)
                || recompute
            {
                entry.cache.stat.current = 0;
                entry.cache.stat.count = 0;
                entry.cache.stat.exact = false;
                entry.cache.stat.incomplete = 0;
                entry.cache.last = Position {
                    line: 0,
                    col: 0,
                    extra: 0,
                };
                entry.cache.text = cur_text;
            }
            if order(entry.cache.last) == order(*cursor)
                && !wrapped
                && (if dir == 0 || dir == 47 {
                    entry.cache.stat.current < entry.cache.stat.count
                } else {
                    entry.cache.stat.current > 1
                })
            {
                entry.cache.stat.current += if dir == 0 {
                    0
                } else if dir == 47 {
                    1
                } else {
                    -1
                };
            } else if order(entry.cache.last) == (0, 0, 0)
                && let Some((current, count, exact, incomplete)) =
                    stat_from_match_index(cur_key, pat_bytes, p, maxcount)
            {
                // A count from the first match on: the shared MatchIndex has it in O(log M).
                entry.cache.stat.current = current;
                entry.cache.stat.count = count;
                entry.cache.stat.exact = exact;
                entry.cache.stat.incomplete = incomplete;
                entry.set_pattern(pat_bytes);
                entry.cache.text = cur_text;
                entry.cache.last = p;
            } else {
                let mut done = false;
                let mut end = Position {
                    line: 0,
                    col: 0,
                    extra: 0,
                };
                reovim_base::option_values::WRAPSCAN.set(false);
                let start = if timeout > 0 {
                    time_limit(i64::from(timeout))
                } else {
                    0
                };
                let mut reusable = empty_multi_match();
                let mut indexable =
                    is_indexable_pattern(pat_bytes) && order(entry.cache.last) == (0, 0, 0);
                let mut collected: Vec<(Position, Position)> = Vec::new();
                let cur_win = crate::value::window::host::curwin_live();
                let cur_live_buf = crate::value::window::host::curbuf_live();
                // SAFETY: Called on the main thread with live buffer, window, and search pattern state.
                unsafe {
                    while !reovim_base::editor_globals::got_int()
                        && searchit_impl::<true>(
                            SearchQuery {
                                win: cur_win,
                                buf: cur_live_buf,
                                dir: 1,
                                pat: &[],
                                saved_len: 0,
                                count: 1,
                                options: 0x400,
                                pat_use: 2,
                            },
                            &mut entry.cache.last,
                            Some(&mut end),
                            None,
                            Some(&mut reusable),
                        ) != 0
                    {
                        done = true;
                        if timeout > 0
                            && crate::upcalls_l4_eval::reovim_upcall_l4e_profile_passed_limit(start)
                        {
                            entry.cache.stat.incomplete = 1;
                            break;
                        }
                        if indexable {
                            let s = entry.cache.last;
                            if s.line == end.line && s.col < end.col {
                                collected.push((s, end));
                            } else {
                                indexable = false;
                                collected.clear();
                            }
                        }
                        entry.cache.stat.count += 1;
                        if order(entry.cache.last) <= order(p) {
                            entry.cache.stat.current = entry.cache.stat.count;
                            if order(p) < order(end) {
                                entry.cache.stat.exact = true;
                            }
                        }
                        fast_breakcheck();
                        if maxcount > 0 && entry.cache.stat.count > maxcount {
                            entry.cache.stat.incomplete = 2;
                            break;
                        }
                    }
                    crate::regex::entry_vim_regfree(reusable.prog);
                }
                if reovim_base::editor_globals::got_int() {
                    entry.cache.stat.current = -1;
                }
                if indexable
                    && !collected.is_empty()
                    && !reovim_base::editor_globals::got_int()
                    && entry.cache.stat.incomplete == 0
                {
                    // Key on the ignore-case value the count loop actually compiled with.
                    let key = IndexKey {
                        ic: reusable.ic,
                        ..cur_key
                    };
                    MATCH_INDEX.with_borrow_mut(|slot| {
                        *slot = Some(MatchIndex {
                            key,
                            pattern: pat_bytes.into(),
                            positions: collected,
                        });
                    });
                }
                if done {
                    retired::with_pattern_view(pat_slot_kind, |latest_bytes, _, _| {
                        entry.set_pattern(latest_bytes);
                    });
                    entry.cache.text = BufferText::current();
                    entry.cache.last = p;
                }
            }
            *stat = entry.cache.stat;
            reovim_base::option_values::WRAPSCAN.set(saved_wrap);
        });
    });
}

fn trim_path_line_crlf(buf: &mut [u8], mut len: usize) -> usize {
    len = len.min(buf.len().saturating_sub(1));
    if len > 0 && buf[len - 1] == b'\n' {
        len -= 1;
    }
    if len > 0 && buf[len - 1] == b'\r' {
        len -= 1;
    }
    if len < buf.len() {
        buf[len] = 0;
    }
    len
}

#[inline]
fn ends_with_backslash(bytes: &[u8]) -> bool {
    bytes.last() == Some(&b'\\')
}

#[allow(clippy::too_many_arguments)]
fn show_pat_in_path(
    text: &mut [u8],
    kind: i32,
    shown: bool,
    action: i32,
    mut file: Option<&mut PathReader>,
    line_number: &mut i32,
    count: i32,
) {
    let mut line_buf = LineBuf::new();
    let mut use_line_buf = false;
    if shown {
        message_char(10);
    } else if reovim_base::editor_globals::msg_silent() == 0 {
        goto_cmdline(true);
    }
    if reovim_base::editor_globals::got_int() {
        return;
    }
    loop {
        let line_cstr = if file.is_some() {
            let len = core::ffi::CStr::from_bytes_until_nul(text)
                .map_or(text.len(), |s| s.to_bytes().len());
            trim_path_line_crlf(text, len);
            core::ffi::CStr::from_bytes_until_nul(text).unwrap_or(c"")
        } else if use_line_buf {
            line_buf.cstr()
        } else {
            core::ffi::CStr::from_bytes_until_nul(text).unwrap_or(c"")
        };
        if action == 4 {
            path_numbers(count, *line_number);
        }
        print_line(line_cstr);
        if reovim_base::editor_globals::got_int()
            || kind != 2
            || !ends_with_backslash(line_cstr.to_bytes())
        {
            break;
        }
        if let Some(reader) = file.as_deref_mut() {
            if reader.read_line(text) {
                break;
            }
            *line_number += 1;
        } else {
            *line_number += 1;
            let Some(buf) = crate::value::window::host::curbuf_live() else {
                break;
            };
            if *line_number > buf.read(reovim_base::typed_refs::buf::LINES) {
                break;
            }
            line_buf.load(buf, *line_number);
            use_line_buf = true;
        }
        message_char(10);
    }
}

#[inline]
fn clone_multi_match(src: &crate::regex::MultiMatch) -> crate::regex::MultiMatch {
    crate::regex::MultiMatch {
        prog: src.prog,
        start: src.start,
        end: src.end,
        col: src.col,
        ic: src.ic,
        maxcol: src.maxcol,
    }
}

struct SearchQuery<'a> {
    win: Option<reovim_base::typed_refs::LiveWindow<'a>>,
    buf: Option<reovim_base::typed_refs::LiveBuffer<'a>>,
    dir: i32,
    pat: &'a [u8],
    /// How much of `pat` is remembered as the last pattern; the search itself uses all of it.
    saved_len: usize,
    count: i32,
    options: i32,
    pat_use: i32,
}

fn searchit(
    query: SearchQuery<'_>,
    pos: &mut crate::value::mbyte::Position,
    end_pos: Option<&mut crate::value::mbyte::Position>,
    extra: Option<&mut SearchArgs>,
) -> i32 {
    searchit_impl::<false>(query, pos, end_pos, extra, None)
}
static SEARCH_REGEXEC_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump `searchit` regex execution count if `RVI_SEARCH_INDEX_STATS_PATH` is set.
pub fn dump_search_index_stats() {
    if let Ok(path) = std::env::var("RVI_SEARCH_INDEX_STATS_PATH")
        && !path.is_empty()
    {
        let count = SEARCH_REGEXEC_COUNT.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"search_execs\":{count}}}\n"));
    }
}

#[inline]
fn next_cluster_col(line: &[u8], col: i32) -> i32 {
    let idx = col.max(0) as usize;
    if idx < line.len() {
        col + cluster_len(&line[idx..]).max(1) as i32
    } else {
        col
    }
}

#[inline]
fn buf_col_is_end(
    buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    lnum: i32,
    line_count: i32,
    col: i32,
) -> bool {
    if lnum < 1 || lnum > line_count {
        return true;
    }
    let Some(live_buf) = buf else {
        return true;
    };
    crate::storage::memline::native::with_buf_line(live_buf, lnum, |line| {
        (col.max(0) as usize) >= line.len()
    })
}

#[inline]
fn advance_buf_cluster_col(
    buf: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    lnum: i32,
    line_count: i32,
    col: i32,
) -> i32 {
    if lnum < 1 || lnum > line_count {
        return col;
    }
    let Some(live_buf) = buf else {
        return col;
    };
    crate::storage::memline::native::with_buf_line(live_buf, lnum, |line| {
        next_cluster_col(line, col)
    })
}

fn searchit_impl<const COUNT_ONLY: bool>(
    query: SearchQuery<'_>,
    pos: &mut crate::value::mbyte::Position,
    mut end_pos: Option<&mut crate::value::mbyte::Position>,
    mut extra: Option<&mut SearchArgs>,
    mut reusable: Option<&mut crate::regex::MultiMatch>,
) -> i32 {
    use crate::regex::reovim_vim_regexec_multi;
    let SearchQuery {
        win: live_win,
        buf: live_buf,
        dir,
        pat,
        saved_len,
        count,
        options,
        pat_use,
    } = query;
    // Counting always walks forward once without wrapping, messages or offsets.
    // Specialize the same search logic so these branches disappear at compile time.
    let dir = if COUNT_ONLY { 1 } else { dir };
    let mut count = if COUNT_ONLY { 1 } else { count };
    let options = if COUNT_ONLY { 0x400 } else { options };
    if COUNT_ONLY {
        extra = None;
    }
    let win = live_win.map_or(ptr::null_mut(), |w| w.as_ptr());
    let buf = live_buf.map_or(ptr::null_mut(), |b| b.as_ptr());
    let lines = || live_buf.map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES));
    let errors = reovim_base::editor_globals::called_emsg();
    let mut local = empty_multi_match();
    let is_reusable = reusable.is_some();
    let use_caller_slot = COUNT_ONLY && is_reusable;
    let matched = if use_caller_slot {
        // The internal count loop owns this private stack slot;no caller snapshot is needed.
        reusable.as_deref_mut().expect("checked is_some")
    } else {
        if let Some(r) = reusable.as_deref() {
            // Native compiled callers publish their match state only at transaction return.
            local = clone_multi_match(r);
        }
        &mut local
    };
    let (stop, tm, has_extra, mut timed_out_val) = match extra.as_deref() {
        None => (0, ptr::null_mut(), false, 0),
        Some(e) => (e.stop_line, e.time, true, e.timed_out),
    };
    let timed_out: *mut i32 = if has_extra {
        &raw mut timed_out_val
    } else {
        ptr::null_mut()
    };
    let mut wrapped_hit = false;
    // SAFETY: Caller / FFI boundary provides valid window/buffer handles, `tm` pointer, and pattern state on the main thread.
    unsafe {
        // `n` and `\/` pass an empty pattern: a remembered one, as `search_regcomp` reads it.
        let remembered = || {
            pat.is_empty()
                .then(|| retired::pattern_slot(named_slot(pat_use)))
        };

        if matched.prog.is_null()
            && search_regcomp(
                PatternText {
                    saved_len,
                    ..PatternText::whole(pat)
                },
                0,
                pat_use,
                options & (0x20 | 0x400),
                matched,
            )
            .is_none()
        {
            if options & 0x0c != 0 && !crate::regex::rc_did_emsg() {
                search_error(SearchErrorKind::InvalidString(compiled_cstr(
                    &retired::compiled(),
                )));
            }
            if !COUNT_ONLY && let Some(r) = reusable {
                *r = clone_multi_match(&local);
            }
            return 0;
        }
        // Fast path (RS-167): serve `n`/`N`/search directly from the shared MatchIndex
        // in O(log M) with 0 regex executions when the index covers this buffer & pattern.
        if !COUNT_ONLY
            && crate::value::window::host::curbuf_live().is_some_and(|b| b.as_ptr() == buf)
            && stop == 0
            && !is_reusable
            && (options & (0x40 | 0x20 | 0x1000)) == 0
            && (pat_use == 0 || pat_use == 2)
            && pos.line >= 1
        {
            // Same magic `search_regcomp` used above; `matched.ic` is its ignore-case result.
            let last = remembered();
            let pat_bytes = last.as_ref().map_or(pat, Pattern::bytes);
            let magic = last.as_ref().map_or_else(|| magic_set(), |last| last.magic);
            let wrap = reovim_base::option_values::WRAPSCAN.get();
            let include_start = (options & 0x100) != 0;
            let key = index_key(BufferText::current(), matched.ic, magic);

            match lookup_match_index(key, pat_bytes, *pos, dir, count, include_start, wrap) {
                IndexLookup::Miss => {}
                IndexLookup::NotFound => {
                    if options & 0x0c == 0x0c {
                        search_error(SearchErrorKind::for_not_found(
                            wrap,
                            dir == -1,
                            compiled_cstr(&retired::compiled()),
                        ));
                    }
                    crate::regex::entry_vim_regfree(matched.prog);
                    return 0;
                }
                IndexLookup::Found {
                    start: ms,
                    end: me,
                    wrapped,
                } => {
                    if wrapped {
                        if !short_message(b's') && short_message(b'S') && options & 0x0c != 0 {
                            wrap_warning(dir == -1);
                        }
                        if let Some(e) = extra {
                            e.wrapped = 1;
                        }
                    }
                    *pos = ms;
                    pos.extra = 0;
                    if let Some(ep) = end_pos.as_deref_mut() {
                        *ep = me;
                        ep.extra = 0;
                    }
                    retired::set_match_span(0, me.col);
                    crate::regex::entry_vim_regfree(matched.prog);
                    return 1;
                }
            }
        }

        let from_end = retired::cpo_contains(b'c');
        let aborted = |timed_out_flag: i32| {
            reovim_base::editor_globals::got_int()
                || reovim_base::editor_globals::called_emsg() > errors
                || timed_out_flag != 0
        };
        let mut submatch = 0;
        let mut first_match = true;
        let mut break_loop = false;
        let mut found;
        let mut line_number;
        let mut fast_filter = crate::regex::SearchFastFilter::from_multi_match(matched);
        let mut skipped_fast: u32 = 0;
        // Lines tried one by one before block scans start: setting one up costs more than a few
        // lines, and a caller that steps through every match finds the next one right here.
        let mut near_lines: u32 = 8;
        let parallel_last;
        let mut parallel_pat = if !COUNT_ONLY
            && (tm.is_null() || *tm.cast::<u64>() == 0)
            && !matched.prog.is_null()
            && (pat_use == 0 || pat_use == 2)
            && crate::regex::entry_re_multiline(matched.prog) == 0
        {
            parallel_last = remembered();
            let raw_bytes = parallel_last.as_ref().map_or(pat, Pattern::bytes);
            crate::storage::parallel_search::parse_simple_pattern(raw_bytes, matched.ic != 0)
        } else {
            None
        };
        loop {
            let char_len = if pos.col == i32::MAX {
                0
            } else if pos.line >= 1
                && pos.line <= lines()
                && pos.col < i32::MAX - 2
                && let Some(b) = live_buf
            {
                crate::storage::memline::native::with_buf_line(b, pos.line, |line| {
                    let col = pos.col.max(0) as usize;
                    if col >= line.len() {
                        1
                    } else {
                        cluster_len(&line[col..]).max(1) as i32
                    }
                })
            } else {
                1
            };
            let extra_col = if dir == 1 {
                if options & 0x100 != 0 { 0 } else { char_len }
            } else if options & 0x100 != 0 {
                char_len
            } else {
                0
            };
            let start = *pos;
            found = false;
            let mut first_line = true;
            if pos.line == 0 {
                pos.line = 1;
                pos.col = 0;
                first_line = false;
            }
            line_number = if dir == -1 && start.col == 0 && options & 0x100 == 0 {
                first_line = false;
                pos.line - 1
            } else {
                pos.line
            };
            let mut allow_filter_parallel = true;
            for round in 0..=1 {
                'lines: while line_number > 0 && line_number <= lines() {
                    macro_rules! next_line {
                        () => {{
                            line_number += dir;
                            first_line = false;
                            continue 'lines;
                        }};
                    }
                    if stop != 0
                        && (if dir == 1 {
                            line_number > stop
                        } else {
                            line_number < stop
                        })
                    {
                        break;
                    }
                    if !tm.is_null()
                        && crate::upcalls_l4_eval::reovim_upcall_l4e_profile_passed_limit(*tm)
                    {
                        break;
                    }
                    let col = if first_line && options & 0x1000 != 0 {
                        pos.col
                    } else {
                        0
                    };
                    let effective_parallel_pat = parallel_pat.or_else(|| {
                        if !allow_filter_parallel {
                            return None;
                        }
                        fast_filter.as_ref().and_then(|f| {
                            if !f.matches_prog(matched.prog) {
                                return None;
                            }
                            let (needle, ignore_case) = f.must_contain_literal()?;
                            Some(crate::storage::parallel_search::SimplePattern {
                                kind: crate::storage::parallel_search::SimplePatKind::Contains,
                                needle,
                                ignore_case,
                            })
                        })
                    });
                    if near_lines > 0 {
                        near_lines -= 1;
                    } else if !first_line && let Some(sp) = effective_parallel_pat {
                        let (r_lo, r_hi) = if dir == 1 {
                            let hi = if stop != 0 {
                                stop.min(lines())
                            } else {
                                lines()
                            };
                            (line_number, hi)
                        } else {
                            let lo = if stop != 0 { stop.max(1) } else { 1 };
                            (lo, line_number)
                        };
                        if r_hi.saturating_sub(r_lo) >= 1024 {
                            let deadline = if !tm.is_null() && *tm != 0 {
                                let now_ns = crate::os_time::reovim_os_hrtime();
                                let limit_ns = *tm;
                                if limit_ns <= now_ns {
                                    break 'lines;
                                }
                                Some(
                                    std::time::Instant::now()
                                        + std::time::Duration::from_nanos(limit_ns - now_ns),
                                )
                            } else {
                                None
                            };
                            let Some(mut live) =
                                reovim_base::typed_refs::LiveBufferMut::from_raw(buf)
                            else {
                                break 'lines;
                            };
                            match crate::storage::parallel_search::find_first_matching_line(
                                &mut live, r_lo, r_hi, dir, sp, deadline,
                            ) {
                                crate::storage::parallel_search::ScanOutcome::Done(Some(hit)) => {
                                    line_number = hit;
                                }
                                crate::storage::parallel_search::ScanOutcome::Done(None) => {
                                    line_number = if dir < 0 { 0 } else { lines() + 1 };
                                    break 'lines;
                                }
                                crate::storage::parallel_search::ScanOutcome::Interrupted => {
                                    break 'lines;
                                }
                                crate::storage::parallel_search::ScanOutcome::Fallback => {
                                    parallel_pat = None;
                                    allow_filter_parallel = false;
                                }
                            }
                        }
                    }
                    if let Some(ref filter) = fast_filter {
                        if filter.matches_prog(matched.prog) {
                            let raw_line =
                                crate::storage::memline::native::ml_get_buf(buf, line_number);
                            let raw_len =
                                crate::regex::reovim_regex_line_len(buf, line_number) as usize;
                            if !filter.line_may_match(raw_line, raw_len, col.max(0) as usize) {
                                skipped_fast = skipped_fast.wrapping_add(1);
                                if skipped_fast & 0xfff == 0 {
                                    crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
                                    if reovim_base::editor_globals::got_int() {
                                        break;
                                    }
                                }
                                next_line!();
                            }
                        } else {
                            fast_filter = crate::regex::SearchFastFilter::from_multi_match(matched);
                        }
                    }
                    SEARCH_REGEXEC_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let mut nmatched = reovim_vim_regexec_multi(
                        matched,
                        win,
                        buf,
                        line_number,
                        col,
                        tm,
                        timed_out,
                    );
                    if matched.prog.is_null()
                        || reovim_base::editor_globals::called_emsg() > errors
                        || (!timed_out.is_null() && *timed_out != 0)
                    {
                        break;
                    }
                    if nmatched > 0 {
                        let mut matchpos = matched.start[0];
                        let mut end = matched.end[0];
                        let line_count = lines();
                        if dir == 1 && first_line {
                            let mut ok = true;
                            while matchpos.line == 0
                                && (if options & 0x40 != 0 && first_match {
                                    nmatched == 1 && end.col - 1 < start.col + extra_col
                                } else {
                                    matchpos.col
                                        - i32::from(buf_col_is_end(
                                            live_buf,
                                            line_number,
                                            line_count,
                                            matchpos.col,
                                        ))
                                        < start.col + extra_col
                                })
                            {
                                let col = if from_end {
                                    if nmatched > 1 {
                                        ok = false;
                                        break;
                                    }
                                    if end.col == matchpos.col {
                                        advance_buf_cluster_col(
                                            live_buf,
                                            line_number,
                                            line_count,
                                            end.col,
                                        )
                                    } else {
                                        end.col
                                    }
                                } else {
                                    advance_buf_cluster_col(
                                        live_buf,
                                        line_number,
                                        line_count,
                                        matched.col,
                                    )
                                };
                                if col == 0 && options & 0x100 != 0 {
                                    break;
                                }
                                if buf_col_is_end(live_buf, line_number, line_count, col) {
                                    ok = false;
                                    break;
                                }
                                nmatched = reovim_vim_regexec_multi(
                                    matched,
                                    win,
                                    buf,
                                    line_number,
                                    col,
                                    tm,
                                    timed_out,
                                );
                                if nmatched == 0 {
                                    ok = false;
                                    break;
                                }
                                if matched.prog.is_null() {
                                    break;
                                }
                                matchpos = matched.start[0];
                                end = matched.end[0];
                                if matchpos.line != 0 {
                                    break;
                                }
                            }
                            if !ok {
                                next_line!();
                            }
                        }
                        // Forward retries discard intermediate matches;backward search
                        // records the submatch only when its candidate passes the edge test.
                        if dir == 1 {
                            submatch = first_submatch_ref(matched);
                        }
                        if dir == -1 {
                            let mut ok = false;
                            loop {
                                let edge = if options & 0x40 != 0 {
                                    matched.end[0]
                                } else {
                                    matched.start[0]
                                };
                                if round != 0
                                    || line_number + edge.line < start.line
                                    || (line_number + edge.line == start.line
                                        && edge.col - i32::from(options & 0x40 != 0)
                                            < start.col + extra_col)
                                {
                                    ok = true;
                                    matchpos = matched.start[0];
                                    end = matched.end[0];
                                    submatch = first_submatch_ref(matched);
                                } else {
                                    break;
                                }
                                let match_lnum = line_number + matchpos.line;
                                let col = if from_end {
                                    if nmatched > 1 {
                                        break;
                                    }
                                    if end.col == matchpos.col {
                                        advance_buf_cluster_col(
                                            live_buf, match_lnum, line_count, end.col,
                                        )
                                    } else {
                                        end.col
                                    }
                                } else {
                                    if matchpos.line > 0 {
                                        break;
                                    }
                                    advance_buf_cluster_col(
                                        live_buf,
                                        match_lnum,
                                        line_count,
                                        matchpos.col,
                                    )
                                };
                                let ended = buf_col_is_end(live_buf, match_lnum, line_count, col);
                                if !ended {
                                    nmatched = reovim_vim_regexec_multi(
                                        matched, win, buf, match_lnum, col, tm, timed_out,
                                    );
                                }
                                if ended || nmatched == 0 {
                                    if !tm.is_null()
                                        && crate::upcalls_l4_eval::reovim_upcall_l4e_profile_passed_limit(*tm)
                                    {
                                        ok = false;
                                    }
                                    break;
                                }
                                if matched.prog.is_null() {
                                    break;
                                }
                            }
                            if !ok {
                                next_line!();
                            }
                        }
                        if options & 0x40 != 0
                            && options & 0x80 == 0
                            && !(matchpos.line == end.line && matchpos.col == end.col)
                        {
                            pos.line = line_number + end.line;
                            pos.col = end.col;
                            if end.col == 0 {
                                if pos.line > 1
                                    && let Some(b) = live_buf
                                {
                                    pos.line -= 1;
                                    pos.col = crate::storage::memline::native::with_buf_line(
                                        b,
                                        pos.line,
                                        |line| line.len() as i32,
                                    );
                                }
                            } else {
                                pos.col -= 1;
                                if pos.line <= line_count
                                    && let Some(b) = live_buf
                                {
                                    pos.col -= crate::storage::memline::native::with_buf_line(
                                        b,
                                        pos.line,
                                        |line| {
                                            crate::value::mbyte::utf_head_off_slice(
                                                line,
                                                pos.col.max(0) as usize,
                                            ) as i32
                                        },
                                    );
                                }
                            }
                            if let Some(ep) = end_pos.as_deref_mut() {
                                ep.line = line_number + matchpos.line;
                                ep.col = matchpos.col;
                            }
                        } else {
                            pos.line = line_number + matchpos.line;
                            pos.col = matchpos.col;
                            if let Some(ep) = end_pos.as_deref_mut() {
                                ep.line = line_number + end.line;
                                ep.col = end.col;
                            }
                        }
                        pos.extra = 0;
                        if let Some(ep) = end_pos.as_deref_mut() {
                            ep.extra = 0;
                        }
                        found = true;
                        first_match = false;
                        retired::set_match_span(end.line - matchpos.line, end.col);
                        break;
                    }
                    line_breakcheck();
                    if reovim_base::editor_globals::got_int() {
                        break;
                    }
                    if options & 0x800 != 0
                        && ((line_number - pos.line) & 0x3f) == 0
                        && char_available()
                    {
                        break_loop = true;
                        break;
                    }
                    if round != 0 && line_number == start.line {
                        break;
                    }
                    line_number += dir;
                    first_line = false;
                }
                first_line = false;
                let timed_out_now = !timed_out.is_null() && *timed_out != 0;
                if matched.prog.is_null()
                    || !reovim_base::option_values::WRAPSCAN.get()
                    || stop != 0
                    || aborted(i32::from(timed_out_now))
                    || break_loop
                    || found
                    || round != 0
                {
                    break;
                }
                line_number = if dir == -1 { lines() } else { 1 };
                if !short_message(b's') && short_message(b'S') && options & 0x0c != 0 {
                    wrap_warning(dir == -1);
                }
                wrapped_hit = true;
            }
            let timed_out_now = !timed_out.is_null() && *timed_out != 0;
            if aborted(i32::from(timed_out_now)) || break_loop {
                break;
            }
            count -= 1;
            if count <= 0 || !found {
                break;
            }
        }
        if let Some(e) = extra {
            e.timed_out = timed_out_val;
            if wrapped_hit {
                e.wrapped = 1;
            }
        }
        if !is_reusable {
            crate::regex::entry_vim_regfree(matched.prog);
        } else if !COUNT_ONLY && let Some(r) = reusable {
            *r = clone_multi_match(&local);
        }
        if !found {
            if reovim_base::editor_globals::got_int() {
                search_error(SearchErrorKind::Interrupted);
            } else if options & 0x0c == 0x0c {
                search_error(SearchErrorKind::for_not_found(
                    reovim_base::option_values::WRAPSCAN.get(),
                    line_number == 0,
                    compiled_cstr(&retired::compiled()),
                ));
            }
            return 0;
        }
        if pos.line > lines() {
            pos.line = lines();
            pos.col = live_buf.map_or(0, |b| {
                crate::storage::memline::native::with_buf_line(b, pos.line, |line| {
                    line.len() as i32
                })
            });
            if pos.col > 0 {
                pos.col -= 1;
            }
        }
        submatch + 1
    }
}
/// # Safety
/// Caller passes valid window, buffer, position, pattern, and optional `end_pos` / `SearchArgs` pointers on the main thread.
#[allow(clippy::too_many_arguments)]
pub unsafe fn reovim_searchit(
    win: *mut c_void,
    buf: *mut c_void,
    pos: *mut crate::value::mbyte::Position,
    end_pos: *mut crate::value::mbyte::Position,
    dir: i32,
    pat: *mut u8,
    patlen: usize,
    count: i32,
    options: i32,
    pat_use: i32,
    extra: *mut SearchArgs,
) -> i32 {
    // SAFETY: Caller passes valid `win`, `buf`, `pos`, `pat`, and optional `end_pos` / `extra` on the main thread.
    let (live_win, live_buf, pos_ref, end_ref, pat_bytes, extra_ref) = unsafe {
        let pat_bytes = if pat.is_null() || *pat == 0 {
            &[]
        } else if patlen > 0 {
            core::slice::from_raw_parts(pat, patlen)
        } else {
            core::ffi::CStr::from_ptr(pat.cast()).to_bytes()
        };
        (
            reovim_base::typed_refs::LiveWindow::from_raw(win),
            reovim_base::typed_refs::LiveBuffer::from_raw(buf),
            &mut *pos,
            (!end_pos.is_null()).then(|| &mut *end_pos),
            pat_bytes,
            (!extra.is_null()).then(|| &mut *extra),
        )
    };
    searchit(
        SearchQuery {
            win: live_win,
            buf: live_buf,
            dir,
            pat: pat_bytes,
            saved_len: pat_bytes.len(),
            count,
            options,
            pat_use,
        },
        pos_ref,
        end_ref,
        extra_ref,
    )
}

fn parse_search_offset(bytes: &[u8], allow_esb: bool) -> (bool, bool, i64, usize) {
    let mut i = 0usize;
    let mut line = false;
    let mut end = false;
    let mut amount = 0i64;
    if bytes
        .get(i)
        .is_some_and(|&b| matches!(b, b'+' | b'-') || b.is_ascii_digit())
    {
        line = true;
    } else if allow_esb
        && bytes
            .get(i)
            .is_some_and(|&b| matches!(b, b'e' | b's' | b'b'))
    {
        if bytes[i] == b'e' {
            end = true;
        }
        i += 1;
    }
    if bytes
        .get(i)
        .is_some_and(|&b| b.is_ascii_digit() || matches!(b, b'+' | b'-'))
    {
        let neg = bytes[i] == b'-';
        let has_digits =
            bytes[i].is_ascii_digit() || bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        if has_digits {
            let (number, consumed, _) = reovim_base::text::try_getdigits_bytes(&bytes[i..]);
            amount = number;
            i += consumed;
        } else {
            amount = if neg { -1 } else { 1 };
            i += 1;
        }
    }
    (line, end, amount, i)
}

fn build_search_message_buf(
    size: usize,
    dir: u8,
    pat_bytes: &[u8],
    offset_bytes: &[u8],
    compose_first: bool,
    silent: bool,
) -> Vec<u8> {
    let size = size.max(1);
    let mut msg = vec![b' '; size];
    msg[size - 1] = 0;
    if !silent {
        msg[0] = dir;
        let pat_start = if compose_first {
            if msg.len() > 1 {
                msg[1] = b' ';
            }
            2
        } else {
            1
        };
        let pat_take = pat_bytes.len().min((size - 1).saturating_sub(pat_start));
        msg[pat_start..pat_start + pat_take].copy_from_slice(&pat_bytes[..pat_take]);
        if !offset_bytes.is_empty() {
            let off_start = (pat_bytes.len() + 1).min(size - 1);
            let off_take = offset_bytes.len().min((size - 1).saturating_sub(off_start));
            msg[off_start..off_start + off_take].copy_from_slice(&offset_bytes[..off_take]);
        }
    }
    msg
}

fn rotate_leading_spaces_to_end(buf: &mut [u8]) {
    let leading = buf.iter().take_while(|&&b| b == b' ').count();
    if leading > 0 && leading < buf.len() {
        buf.rotate_left(leading);
    }
}

fn format_search_offset_display(dir: u8, offset: &Offset, dst: &mut [u8]) -> usize {
    if (!offset.line && !offset.end && offset.amount == 0) || dst.len() < 2 {
        return 0;
    }
    dst[0] = dir;
    let mut len = 1;
    if offset.end {
        dst[1] = b'e';
        len = 2;
    } else if !offset.line {
        dst[1] = b's';
        len = 2;
    }
    if offset.amount != 0 || offset.line {
        len += format_signed_offset(&mut dst[len..], offset.amount);
    }
    len
}

fn step_position_by_offset(
    pos: &mut crate::value::mbyte::Position,
    amount: i64,
    forward_on_positive: bool,
) -> i64 {
    let mut remaining = amount;
    while remaining != 0 {
        let forward = if forward_on_positive {
            remaining > 0
        } else {
            remaining < 0
        };
        if walk_position(pos, forward) == -1 {
            break;
        }
        remaining += if remaining > 0 { -1 } else { 1 };
    }
    remaining
}

#[allow(clippy::too_many_arguments)]
unsafe fn do_search(
    oap: *mut c_void,
    mut dir: i32,
    mut delimiter: i32,
    pat: *mut u8,
    mut patlen: usize,
    count: i32,
    options: i32,
    extra: *mut SearchArgs,
) -> i32 {
    // SAFETY: Called on the main thread with valid `oap`, `pat[..patlen]`, and optional `SearchArgs`.
    unsafe {
        reovim_base::editor_globals::set_searchcmdlen(0);
        let old_offset = retired::update_slot(retired::PatternSlot::Search, |slot| {
            if slot.offset.line && retired::cpo_contains(b'o') {
                slot.offset.line = false;
                slot.offset.amount = 0;
            }
            slot.offset
        });
        let lines = || {
            crate::value::window::host::curbuf_live()
                .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
        };
        let mut pos = read_cursor();
        if dir == 0 {
            dir = i32::from(old_offset.dir);
        } else {
            retired::update_slot(retired::PatternSlot::Search, |slot| {
                slot.offset.dir = dir as u8;
            });
            state::reovim_search_set_forward();
        }
        if options & 1 != 0 {
            dir = if dir == 47 { 63 } else { 47 };
        }
        let fold = crate::upcalls_features::reovim_upcall_feat_fold_has_folding;
        let win_ptr = curwin_ptr();
        if dir == 47 {
            if fold(win_ptr, pos.line, ptr::null_mut(), &mut pos.line) {
                pos.col = i32::MAX - 2;
            }
        } else if fold(win_ptr, pos.line, &mut pos.line, ptr::null_mut()) {
            pos.col = 0;
        }
        if reovim_base::editor_globals::no_hlsearch() && options & 0x400 == 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                self::retired::UPD_SOME_VALID,
            );
            crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);
        }
        let mut copied = ptr::null_mut();
        let mut remaining: &[u8] = if pat.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(pat.cast()).to_bytes_with_nul()
        };
        let mut message = Vec::<u8>::new();
        let mut has_offset = false;
        let mut after_semicolon = false;
        let result = 'command: loop {
            let mut search_fallback: Option<SharedText> = None;
            let mut empty_or_delim = false;
            let first_byte = remaining.first().copied().unwrap_or(0);
            if first_byte == 0 || i32::from(first_byte) == delimiter {
                empty_or_delim = true;
                if retired::read_slot(retired::PatternSlot::Search, |slot| slot.text.is_none()) {
                    search_fallback = retired::pattern_slot(retired::PatternSlot::Substitute).text;
                    if search_fallback.is_none() {
                        missing_pattern(false);
                        break 'command 0;
                    }
                }
            }
            let mut search_from_pat: &[u8] = &[];
            let mut unclosed = None;
            if first_byte != 0 {
                let previous = copied;
                let pat_cstr = core::ffi::CStr::from_bytes_until_nul(remaining).unwrap_or(c"");
                let p = skip_regexp_ex(pat_cstr, delimiter, magic_set(), Some(&mut copied), None);
                let base_ptr: *const u8 = if copied != previous {
                    let copied_with_nul =
                        core::ffi::CStr::from_ptr(copied.cast()).to_bytes_with_nul();
                    let new_len = copied_with_nul.len().saturating_sub(1);
                    reovim_base::editor_globals::set_searchcmdlen(
                        reovim_base::editor_globals::searchcmdlen()
                            + patlen.wrapping_sub(new_len) as i32,
                    );
                    remaining = copied_with_nul;
                    patlen = new_len;
                    copied.cast_const()
                } else {
                    pat_cstr.as_ptr().cast()
                };
                let max_off = remaining.len().saturating_sub(1);
                let p_off = (p.offset_from(base_ptr) as usize).min(max_off);
                let rest_start = if i32::from(remaining[p_off]) == delimiter {
                    search_from_pat = &remaining[..p_off];
                    (p_off + 1).min(max_off)
                } else {
                    search_from_pat = &remaining[..p_off];
                    if after_semicolon && copied == previous && !empty_or_delim {
                        unclosed = core::ffi::CStr::from_bytes_until_nul(remaining).ok();
                    }
                    p_off
                };
                let rest = &remaining[rest_start..max_off];
                let (off_line, off_end, off_amount, off_consumed) =
                    parse_search_offset(rest, options & 0x10 != 0);
                retired::update_slot(retired::PatternSlot::Search, |slot| {
                    slot.offset = Offset {
                        dir: slot.offset.dir,
                        line: off_line,
                        end: off_end,
                        amount: off_amount,
                    };
                });
                let consumed = (rest_start + off_consumed).min(max_off);
                reovim_base::editor_globals::set_searchcmdlen(
                    reovim_base::editor_globals::searchcmdlen() + consumed as i32,
                );
                patlen = patlen.wrapping_sub(consumed);
                remaining = &remaining[consumed..];
            }
            let search_slice: &[u8] = if empty_or_delim {
                search_fallback.as_ref().map_or(&[], SharedText::bytes)
            } else {
                search_from_pat
            };
            // As in nvim, "//" after a cleared search pattern looks for the ":s" pattern but
            // remembers only what stands before the delimiter: nothing. A bare "/" keeps it all.
            let saved_len = if first_byte == 0 {
                search_slice.len()
            } else {
                search_from_pat.len()
            };
            let cur_slot = retired::pattern_slot(retired::PatternSlot::Search);
            let mut show_stats = false;
            if options & 2 != 0
                && messaging()
                && reovim_base::editor_globals::msg_silent() == 0
                && (!reovim_base::editor_globals::cmd_silent() || !short_message(b'S'))
            {
                let mut offset = [0u8; 40];
                command_ui(SearchCmdUiStep::Start);
                let offset_len = if !reovim_base::editor_globals::cmd_silent() {
                    format_search_offset_display(dir as u8, &cur_slot.offset, &mut offset)
                } else {
                    0
                };
                let silent = reovim_base::editor_globals::cmd_silent();
                let build_msg = |pat_slice: &[u8]| {
                    let len = pat_slice.len();
                    let size = if !short_message(b'S') || silent {
                        let available = if external_messages() {
                            0
                        } else if reovim_base::editor_globals::msg_scrolled() != 0 && !silent {
                            ((retired::rows_val() - reovim_base::editor_globals::msg_row())
                                * retired::columns_val()
                                - 1) as usize
                        } else {
                            ((retired::rows_val() - reovim_base::editor_globals::msg_row() - 1)
                                * retired::columns_val()
                                + reovim_base::editor_globals::sc_col()
                                - 1) as usize
                        };
                        available.max(len + offset_len + 16 + 3)
                    } else {
                        len + offset_len + 3
                    };
                    let compose = !silent && composing_first(decode_utf8_char(pat_slice));
                    build_search_message_buf(
                        size,
                        dir as u8,
                        pat_slice,
                        &offset[..offset_len],
                        compose,
                        silent,
                    )
                };
                message = if search_slice.is_empty() {
                    retired::with_pattern_view(retired::PatternSlot::Search, |bytes, text, slot| {
                        build_msg(if slot.unclosed {
                            text.to_bytes_with_nul()
                        } else {
                            bytes
                        })
                    })
                } else if let Some(text) = unclosed {
                    build_msg(text.to_bytes_with_nul())
                } else {
                    build_msg(&search_slice[..saved_len])
                };
                if !silent {
                    command_ui(SearchCmdUiStep::BusyStart);
                    if let Some(truncated_bytes) = truncate_message(
                        core::ffi::CStr::from_bytes_until_nul(&message).unwrap_or(c""),
                    ) {
                        message = truncated_bytes;
                    }
                    if crate::value::window::host::curwin_live().is_some_and(|w| {
                        w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0
                            && w.read_cstr_bytes(reovim_base::typed_refs::win::RLCMD)
                                .first()
                                == Some(&b's')
                    }) {
                        let text_len = core::ffi::CStr::from_bytes_until_nul(&message)
                            .map_or(0, |text| text.to_bytes().len());
                        message = reverse_bytes(&message[..text_len]);
                        rotate_leading_spaces_to_end(&mut message[..text_len]);
                    }
                    command_ui(SearchCmdUiStep::DisplayAndFinish(
                        core::ffi::CStr::from_bytes_until_nul(&message).unwrap_or(c""),
                    ));
                }
                show_stats = !short_message(b'S');
            }
            let offset = cur_slot.offset;
            if !offset.line && offset.amount != 0 && pos.col < i32::MAX - 2 {
                let remaining_steps = step_position_by_offset(&mut pos, offset.amount, false);
                if remaining_steps != 0 {
                    if offset.amount > 0 {
                        pos.line = 0;
                        pos.col = i32::MAX;
                    } else {
                        pos.line = lines() + 1;
                        pos.col = 0;
                    }
                }
            }
            let chained = remaining.first() == Some(&b';');
            let flags = i32::from(cur_slot.offset.end) * 0x40
                + (options
                    & (0x400 | 0x800 | 0x20 | 0x0c | 0x100 | if chained { 0 } else { 0x80 }));
            let extra_ref = (!extra.is_null()).then(|| &mut *extra);
            let matched = searchit(
                SearchQuery {
                    win: crate::value::window::host::curwin_live(),
                    buf: crate::value::window::host::curbuf_live(),
                    dir: if dir == 47 { 1 } else { -1 },
                    pat: search_slice,
                    saved_len,
                    count,
                    options: flags,
                    pat_use: 2,
                },
                &mut pos,
                None,
                extra_ref,
            );
            if unclosed.is_some() && options & 0x400 == 0 && retired::cmd_flags_val() & 0x1000 == 0
            {
                retired::update_slot(retired::PatternSlot::Search, |slot| slot.unclosed = true);
            }
            let wrapped = !short_message(b's') && !extra.is_null() && (*extra).wrapped != 0;
            if matched == 0 {
                break 'command 0;
            }
            if cur_slot.offset.end && !oap.is_null() {
                (*oap.cast::<crate::value::abi_types::OperatorArguments>()).inclusive = true;
            }
            let mut result = 1;
            if !extra.is_null() && (*extra).wrapped != 0 {
                wrapped_autocmd();
            }
            if options & 0x80 == 0 || chained {
                let original = pos;
                let offset = cur_slot.offset;
                if offset.line {
                    pos.line = (i64::from(pos.line).wrapping_add(offset.amount))
                        .clamp(1, i64::from(lines())) as i32;
                    pos.col = 0;
                    result = 2;
                } else if pos.col < i32::MAX - 2 {
                    step_position_by_offset(&mut pos, offset.amount, true);
                }
                if (pos.line, pos.col, pos.extra) != (original.line, original.col, original.extra) {
                    has_offset = true;
                }
            }
            if show_stats {
                let mut cur = read_cursor();
                let recompute = count != 1
                    || has_offset
                    || (retired::fold_flags_val() & FOLD_SEARCH == 0
                        && fold(curwin_ptr(), cur.line, ptr::null_mut(), ptr::null_mut()));
                cmdline_search_stat(
                    dir,
                    &mut pos,
                    &mut cur,
                    wrapped,
                    &mut message,
                    recompute,
                    retired::max_search_count_val() as i32,
                    40,
                );
            }
            if options & 0x10 == 0 || !chained {
                if options & 0x200 != 0 {
                    previous_mark();
                }
                write_cursor(pos);
                crate::value::window::host::curwin_live_mut()
                    .expect("live curwin")
                    .write(reovim_base::typed_refs::win::SET_CURSWANT, 1);
                break 'command result;
            }
            dir = i32::from(remaining.get(1).copied().unwrap_or(0));
            delimiter = dir;
            if dir != 63 && dir != 47 {
                search_error(SearchErrorKind::ExpectedSlashOrQuestion);
                break 'command 0;
            }
            remaining = &remaining[2..];
            patlen = patlen.saturating_sub(2);
            after_semicolon = true;
        };
        if options & 0x400 != 0 || retired::cmd_flags_val() & 0x1000 != 0 {
            retired::update_slot(retired::PatternSlot::Search, |slot| {
                slot.offset = old_offset;
            });
        }
        crate::allocation::xfree(copied.cast());
        result
    }
}
export!(reovim_do_search,do_search,(oap:*mut c_void,dir:i32,delimiter:i32,pat:*mut u8,patlen:usize,count:i32,options:i32,extra:*mut SearchArgs)->i32);

#[inline]
fn skip_ascii_blanks(line: &[u8], mut i: usize) -> usize {
    while line.get(i).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        i += 1;
    }
    i
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreprocDirective {
    If,
    ElseOrElif,
    Endif,
}

fn parse_preproc_directive(line: &[u8]) -> Option<(usize, Option<PreprocDirective>)> {
    let hash_col = skip_ascii_blanks(line, 0);
    if line.get(hash_col) != Some(&b'#') {
        return None;
    }
    let rest = &line[skip_ascii_blanks(line, hash_col + 1)..];
    let kind = if rest.starts_with(b"if") {
        Some(PreprocDirective::If)
    } else if rest.starts_with(b"endif") {
        Some(PreprocDirective::Endif)
    } else if rest.starts_with(b"el") {
        Some(PreprocDirective::ElseOrElif)
    } else {
        None
    };
    Some((hash_col, kind))
}

fn detect_comment_marker_at(line: &[u8], col: usize) -> Option<(i32, bool, i32)> {
    match line.get(col).copied() {
        Some(b'/') => {
            if line.get(col + 1) == Some(&b'*') {
                Some((1, false, 1))
            } else if col > 0 && line.get(col - 1) == Some(&b'*') {
                Some((-1, true, -1))
            } else {
                None
            }
        }
        Some(b'*') => {
            if line.get(col + 1) == Some(&b'/') {
                Some((-1, true, 0))
            } else if col > 0 && line.get(col - 1) == Some(&b'/') {
                Some((1, false, 0))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn scan_line_quotes(line: &[u8], target_col: usize) -> (i32, i32) {
    if !line.contains(&b'"') {
        // An even number of quotes: nobody asks whether the start is in a string.
        return (1, 1);
    }
    let mut quotes = -1i32;
    let mut at_start = quotes;
    let mut i = 0usize;
    while i < line.len() {
        if i == target_col {
            at_start = quotes & 1;
        }
        if line[i] == b'"' && (i == 0 || line[i - 1] != b'\'' || line.get(i + 1) != Some(&b'\'')) {
            quotes += 1;
        }
        if line[i] == b'\\' && i + 1 < line.len() {
            i += 1;
        }
        i += 1;
    }
    (quotes & 1, at_start)
}

#[inline]
fn has_even_trailing_backslashes(prefix: &[u8]) -> bool {
    let backslashes = prefix.iter().rev().take_while(|&&b| b == b'\\').count();
    backslashes & 1 == 0
}

fn char_literal_skip(line: &[u8], col: usize, backward: bool) -> Option<i32> {
    if backward {
        if col > 1 {
            if line.get(col - 2) == Some(&b'\'') {
                return Some(-2);
            }
            if line.get(col - 2) == Some(&b'\\') && col > 2 && line.get(col - 3) == Some(&b'\'') {
                return Some(-3);
            }
        }
    } else if col + 1 < line.len() {
        if line.get(col + 1) == Some(&b'\\')
            && col + 2 < line.len()
            && line.get(col + 3) == Some(&b'\'')
        {
            return Some(3);
        }
        if line.get(col + 2) == Some(&b'\'') {
            return Some(2);
        }
    }
    None
}

/// The bytes a search for a bracket has to look at: the bracket, its partner and quotes. It passes
/// over everything else, so a search that goes on to the end of the buffer reads a line without them
/// once and does not step through its characters.
#[derive(Clone, Copy)]
struct BracketBytes {
    init: u8,
    find: u8,
}

/// What the search has to know of a line that it passes over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PassedLine {
    /// A string that is open goes on behind this line.
    KeepsString,
    EndsString,
}

impl BracketBytes {
    /// None when one of the two is no ASCII character ('matchpairs').
    fn new(init: i32, find: i32) -> Option<Self> {
        let ascii = |c: i32| u8::try_from(c).ok().filter(|b| (1..128).contains(b));
        Some(Self {
            init: ascii(init)?,
            find: ascii(find)?,
        })
    }

    #[inline]
    fn stop_at(self, byte: u8) -> bool {
        byte == self.init || byte == self.find || byte == b'"' || byte == b'\''
    }

    /// The last byte in `line` to look at, or its start.
    fn last(self, line: &[u8]) -> usize {
        line.iter().rposition(|&b| self.stop_at(b)).unwrap_or(0)
    }

    /// The first byte in `line` to look at, or its end.
    fn first(self, line: &[u8]) -> usize {
        line.iter()
            .position(|&b| self.stop_at(b))
            .unwrap_or(line.len())
    }

    /// Whether the search passes over `line`. With `block_stop` a brace in column 0 ends the search.
    fn passes_over(self, line: &[u8], lisp: bool, block_stop: bool) -> Option<PassedLine> {
        if line.iter().any(|&b| self.stop_at(b))
            || (block_stop && matches!(line.first(), Some(b'{' | b'}')))
        {
            return None;
        }
        // The end of the line ends a string, but a search in lisp code does not get there when the
        // line has a comment. There is no quote, so nothing of the line is in a string.
        let to_the_end = !lisp || find_linecomment_offset(line, true, |_| false) == i32::MAX;
        Some(if to_the_end && line.last() != Some(&b'\\') {
            PassedLine::EndsString
        } else {
            PassedLine::KeepsString
        })
    }
}

struct LineBuf(Vec<u8>);

impl LineBuf {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn load(&mut self, buf: reovim_base::typed_refs::LiveBuffer<'_>, lnum: i32) {
        crate::storage::memline::native::with_buf_line(buf, lnum, |bytes| {
            self.set_bytes(bytes);
        });
    }

    fn set_bytes(&mut self, bytes: &[u8]) {
        self.0.clear();
        self.0.reserve(bytes.len() + 1);
        self.0.extend_from_slice(bytes);
        self.0.push(0);
    }

    #[inline]
    fn bytes(&self) -> &[u8] {
        let len = self.0.len().saturating_sub(1);
        &self.0[..len]
    }

    #[inline]
    fn cstr(&self) -> &core::ffi::CStr {
        core::ffi::CStr::from_bytes_with_nul(&self.0).unwrap_or(c"")
    }
}

struct MatchInitState {
    init: i32,
    find: i32,
    backward: bool,
    raw: bool,
    hash_dir: i32,
    comment_dir: i32,
    ignore_comment_end: bool,
    escaped: i32,
}

fn resolve_find_match_init(
    line_bytes: &[u8],
    pos: &mut crate::value::mbyte::Position,
    mut init: i32,
    dir: i32,
    compatible: bool,
    ignore_backslash: bool,
) -> Option<MatchInitState> {
    let mut find = 0;
    let mut backward = false;
    let mut raw = false;
    let mut hash_dir = 0;
    let mut comment_dir = 0;
    let mut ignore_comment_end = false;
    let mut escaped = 0;
    if matches!(init, 47 | 42 | 82) {
        comment_dir = dir;
        ignore_comment_end = init == 47;
        backward = dir != 1;
        raw = init == 82;
        init = 0;
    } else if init != 35 && init != 0 {
        find_mps_values(&mut init, &mut find, &mut backward, true);
        if dir != 0 {
            backward = dir != 1;
        }
        if find == 0 {
            return None;
        }
    } else if init == 35 {
        hash_dir = dir;
    } else {
        if !compatible {
            if let Some((hash_col, Some(_))) = parse_preproc_directive(line_bytes)
                && pos.col <= hash_col as i32
            {
                hash_dir = 1;
            } else if let Some((cdir, back, delta)) =
                detect_comment_marker_at(line_bytes, pos.col.max(0) as usize)
            {
                comment_dir = cdir;
                backward = back;
                pos.col += delta;
            }
        }
        if hash_dir == 0 && comment_dir == 0 {
            if line_bytes.get(pos.col.max(0) as usize).is_none() && pos.col != 0 {
                pos.col -= 1;
            }
            loop {
                let col = (pos.col.max(0) as usize).min(line_bytes.len());
                init = decode_utf8_char(&line_bytes[col..]);
                if init == 0 {
                    break;
                }
                find_mps_values(&mut init, &mut find, &mut backward, false);
                if find != 0 {
                    break;
                }
                pos.col += cluster_len(&line_bytes[col..]) as i32;
            }
            if find == 0 {
                if !compatible && parse_preproc_directive(line_bytes).is_some() {
                    hash_dir = 1;
                } else {
                    return None;
                }
            } else if !ignore_backslash {
                let mut col = pos.col;
                let mut n = 0;
                while check_prevcol(line_bytes, col, 92, Some(&mut col)) {
                    n += 1;
                }
                escaped = n & 1;
            }
        }
    }
    Some(MatchInitState {
        init,
        find,
        backward,
        raw,
        hash_dir,
        comment_dir,
        ignore_comment_end,
        escaped,
    })
}

// C UI and breakcheck services may set the borrowed interrupt flag.
#[allow(clippy::while_immutable_condition)]
fn findmatchlimit_pos(
    init_in: i32,
    flags: i32,
    maxtravel: i64,
) -> (Option<crate::value::mbyte::Position>, bool) {
    use crate::value::mbyte::Position;
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return (None, false);
    };
    let lines = || curbuf.read(reovim_base::typed_refs::buf::LINES);
    let mut pos = read_cursor();
    pos.extra = 0;
    let mut line_buf = LineBuf::new();
    line_buf.load(curbuf, pos.line);
    let compatible = retired::cpo_contains(b'%');
    let ignore_backslash = retired::cpo_contains(b'M');
    let dir = if flags & 1 != 0 {
        -1
    } else if flags & 2 != 0 {
        1
    } else {
        0
    };
    let Some(mut state) = resolve_find_match_init(
        line_buf.bytes(),
        &mut pos,
        init_in,
        dir,
        compatible,
        ignore_backslash,
    ) else {
        return (None, false);
    };
    let mut count = 0;
    let mut traveled = 0i32;
    let mut comment_col = i32::MAX;
    let mut lisp_comment = false;
    let lisp = curbuf.read(reovim_base::typed_refs::buf::LISP) != 0;
    let mut set_motion = false;
    if state.hash_dir != 0 {
        set_motion = true;
        if init_in != 35 {
            match parse_preproc_directive(line_buf.bytes()) {
                Some((_, Some(PreprocDirective::If | PreprocDirective::ElseOrElif))) => {
                    state.hash_dir = 1;
                }
                Some((_, Some(PreprocDirective::Endif))) => {
                    state.hash_dir = -1;
                }
                _ => return (None, set_motion),
            }
        }
        pos.col = 0;
    } else if crate::value::window::host::curwin_live()
        .is_some_and(|w| w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0)
        && (0..128).contains(&state.init)
        && b"()[]{}<>".contains(&(state.init as u8))
    {
        state.backward = !state.backward;
    }

    // SAFETY: Called on the main thread; `line_breakcheck` and `check_linecomment` inspect
    // editor interrupt flags and NUL-terminated `LineBuf` contents.
    let found = unsafe {
        if state.hash_dir != 0 {
            'hash: {
                while !reovim_base::editor_globals::got_int() {
                    if (state.hash_dir > 0 && pos.line == lines())
                        || (state.hash_dir <= 0 && pos.line == 1)
                    {
                        break;
                    }
                    pos.line += state.hash_dir;
                    line_buf.load(curbuf, pos.line);
                    line_breakcheck();
                    let Some((hash_col, directive)) = parse_preproc_directive(line_buf.bytes())
                    else {
                        continue;
                    };
                    pos.col = hash_col as i32;
                    if state.hash_dir > 0 {
                        match directive {
                            Some(PreprocDirective::If) => count += 1,
                            Some(PreprocDirective::ElseOrElif | PreprocDirective::Endif)
                                if count == 0 =>
                            {
                                break 'hash true;
                            }
                            Some(PreprocDirective::Endif) => count -= 1,
                            _ => {}
                        }
                    } else {
                        match directive {
                            Some(PreprocDirective::If) if count == 0 => break 'hash true,
                            Some(PreprocDirective::If) => count -= 1,
                            Some(PreprocDirective::ElseOrElif) if init_in == 35 && count == 0 => {
                                break 'hash true;
                            }
                            Some(PreprocDirective::Endif) => count += 1,
                            _ => {}
                        }
                    }
                }
                false
            }
        } else {
            let init = state.init;
            let find = state.find;
            let backward = state.backward;
            let raw = state.raw;
            let comment_dir = state.comment_dir;
            let ignore_comment_end = state.ignore_comment_end;
            let escaped = state.escaped;
            let mut quotes = -1;
            let mut start_in_quotes = -1;
            let mut in_quote = false;
            let mut match_pos = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            if (backward && comment_dir != 0) || lisp {
                comment_col = check_linecomment(line_buf.cstr().as_ptr().cast());
            }
            if lisp && comment_col != i32::MAX && pos.col > comment_col {
                lisp_comment = true;
            }
            // A search that starts in a lisp comment stays in it, and one for a comment looks at
            // other bytes.
            let brackets = (comment_dir == 0 && !lisp_comment)
                .then(|| BracketBytes::new(init, find))
                .flatten();
            let passes_over = |line: i32| {
                brackets.and_then(|brackets| {
                    crate::storage::memline::native::with_buf_line(curbuf, line, |bytes| {
                        brackets.passes_over(bytes, lisp, flags & 4 != 0)
                    })
                })
            };
            'find: {
                while !reovim_base::editor_globals::got_int() {
                    if backward {
                        if lisp_comment && pos.col < comment_col {
                            break;
                        }
                        if pos.col == 0 {
                            if pos.line == 1 {
                                break;
                            }
                            pos.line -= 1;
                            if maxtravel > 0 {
                                traveled += 1;
                                if i64::from(traveled) > maxtravel {
                                    break;
                                }
                            }
                            if let Some(passed) = passes_over(pos.line) {
                                start_in_quotes = start_in_quotes.max(0);
                                if passed == PassedLine::EndsString {
                                    in_quote = false;
                                    start_in_quotes = 0;
                                }
                                line_breakcheck();
                                continue;
                            }
                            line_buf.load(curbuf, pos.line);
                            pos.col = line_buf.bytes().len() as i32;
                            quotes = -1;
                            line_breakcheck();
                            if comment_dir != 0
                                && !lisp
                                && pos.col > 1
                                && !may_open_comment(line_buf.bytes(), raw)
                            {
                                // Only the test of column 0 is left to do on this line.
                                pos.col = 1;
                            } else if comment_dir != 0 || lisp {
                                comment_col = check_linecomment(line_buf.cstr().as_ptr().cast());
                            }
                            if lisp && comment_col != i32::MAX {
                                pos.col = comment_col;
                            }
                        } else if let Some(brackets) = brackets
                            && quotes != -1
                        {
                            pos.col = brackets.last(&line_buf.bytes()[..pos.col as usize]) as i32;
                        } else {
                            pos.col -= 1;
                            pos.col -= crate::value::mbyte::utf_head_off_slice(
                                line_buf.bytes(),
                                pos.col.max(0) as usize,
                            ) as i32;
                        }
                    } else if line_buf.bytes().get(pos.col.max(0) as usize).is_none()
                        || (lisp && comment_col != i32::MAX && pos.col == comment_col)
                    {
                        if pos.line == lines() || lisp_comment {
                            break;
                        }
                        pos.line += 1;
                        if maxtravel != 0 {
                            let before = traveled;
                            traveled += 1;
                            if i64::from(before) > maxtravel {
                                break;
                            }
                        }
                        if let Some(passed) = passes_over(pos.line) {
                            start_in_quotes = start_in_quotes.max(0);
                            if passed == PassedLine::EndsString {
                                in_quote = false;
                                start_in_quotes = 0;
                            }
                            line_breakcheck();
                            // Behind the end of every line: the next one comes next.
                            pos.col = i32::MAX;
                            continue;
                        }
                        line_buf.load(curbuf, pos.line);
                        pos.col = 0;
                        quotes = -1;
                        line_breakcheck();
                        if lisp {
                            comment_col = check_linecomment(line_buf.cstr().as_ptr().cast());
                        }
                    } else {
                        let col = (pos.col.max(0) as usize).min(line_buf.bytes().len());
                        pos.col += cluster_len(&line_buf.bytes()[col..]) as i32;
                        // The quotes are counted at the first character of a line.
                        if let Some(brackets) = brackets
                            && quotes != -1
                        {
                            let line = line_buf.bytes();
                            // A lisp comment ends the line.
                            let end = usize::try_from(comment_col)
                                .ok()
                                .filter(|&end| lisp && end >= pos.col as usize)
                                .map_or(line.len(), |end| end.min(line.len()));
                            pos.col += brackets.first(&line[pos.col as usize..end]) as i32;
                        }
                    }
                    let line_bytes = line_buf.bytes();
                    let col = (pos.col.max(0) as usize).min(line_bytes.len());
                    if pos.col == 0
                        && flags & 4 != 0
                        && line_bytes.first().is_some_and(|&b| matches!(b, 123 | 125))
                    {
                        if i32::from(line_bytes[0]) == find && count == 0 {
                            break 'find true;
                        }
                        break;
                    }
                    if comment_dir != 0 {
                        if comment_dir == 1 {
                            if line_bytes.get(col) == Some(&b'*')
                                && line_bytes.get(col + 1) == Some(&b'/')
                            {
                                pos.col += 1;
                                break 'find true;
                            }
                        } else if col != 0 {
                            if raw {
                                if line_bytes.get(col - 1) == Some(&b'R')
                                    && line_bytes.get(col) == Some(&b'"')
                                    && line_bytes.get(col + 1..).is_some_and(|s| s.contains(&b'('))
                                {
                                    let end = if count > 0 { match_pos } else { read_cursor() };
                                    if !find_rawstring_end(line_bytes, &pos, &end) {
                                        count += 1;
                                        match_pos = pos;
                                        match_pos.col -= 1;
                                    }
                                }
                            } else if line_bytes.get(col - 1) == Some(&b'/')
                                && line_bytes.get(col) == Some(&b'*')
                                && (col == 1 || line_bytes.get(col - 2) != Some(&b'*'))
                                && pos.col < comment_col
                            {
                                count += 1;
                                match_pos = pos;
                                match_pos.col -= 1;
                            } else if line_bytes.get(col - 1) == Some(&b'*')
                                && line_bytes.get(col) == Some(&b'/')
                            {
                                if count > 0 {
                                    pos = match_pos;
                                } else if col > 1
                                    && line_bytes.get(col - 2) == Some(&b'/')
                                    && pos.col <= comment_col
                                {
                                    pos.col -= 2;
                                } else if ignore_comment_end {
                                    continue;
                                } else {
                                    break 'find false;
                                }
                                break 'find true;
                            }
                        }
                        continue;
                    }
                    if compatible {
                        quotes = 0;
                    } else if quotes == -1 {
                        let target_col = (pos.col + i32::from(backward)).max(0) as usize;
                        let (q_parity, at_start) = scan_line_quotes(line_bytes, target_col);
                        quotes = q_parity;
                        if quotes == 0 {
                            in_quote = false;
                            if line_bytes.last() == Some(&b'\\') {
                                quotes = 1;
                                if start_in_quotes == -1 {
                                    in_quote = true;
                                    start_in_quotes = 1;
                                } else if backward {
                                    in_quote = true;
                                }
                            }
                            if pos.line > 1
                                && crate::storage::memline::native::with_buf_line(
                                    curbuf,
                                    pos.line - 1,
                                    |prev_bytes| prev_bytes.last() == Some(&b'\\'),
                                )
                            {
                                quotes = 1;
                                if start_in_quotes == -1 {
                                    in_quote = at_start != 0;
                                    if in_quote {
                                        start_in_quotes = 1;
                                    }
                                } else if !backward {
                                    in_quote = true;
                                }
                            }
                        }
                    }
                    if start_in_quotes == -1 {
                        start_in_quotes = 0;
                    }
                    let col = (pos.col.max(0) as usize).min(line_bytes.len());
                    let c = decode_utf8_char(&line_bytes[col..]);
                    if c == 0 {
                        if col == 0 || line_bytes.get(col - 1) != Some(&b'\\') {
                            in_quote = false;
                            start_in_quotes = 0;
                        }
                        continue;
                    }
                    if c == 34 {
                        if quotes != 0 && has_even_trailing_backslashes(&line_bytes[..col]) {
                            in_quote = !in_quote;
                            start_in_quotes = 0;
                        }
                        continue;
                    }
                    if c == 39
                        && !compatible
                        && init != 39
                        && find != 39
                        && let Some(delta) = char_literal_skip(line_bytes, col, backward)
                    {
                        pos.col += delta;
                        continue;
                    }
                    if lisp
                        && (0..128).contains(&c)
                        && b"(){}[]".contains(&(c as u8))
                        && pos.col > 1
                        && check_prevcol(line_bytes, pos.col, 92, None)
                        && check_prevcol(line_bytes, pos.col - 1, 35, None)
                    {
                        continue;
                    }
                    if (!in_quote || start_in_quotes == 1) && (c == init || c == find) {
                        let mut n = 0;
                        if !ignore_backslash {
                            let mut col = pos.col;
                            while check_prevcol(line_bytes, col, 92, Some(&mut col)) {
                                n += 1;
                            }
                        }
                        if ignore_backslash || n & 1 == escaped {
                            if c == init {
                                count += 1;
                            } else {
                                if count == 0 {
                                    break 'find true;
                                }
                                count -= 1;
                            }
                        }
                    }
                }
                if comment_dir == -1 && count > 0 {
                    pos = match_pos;
                    break 'find true;
                }
                false
            }
        }
    };
    (found.then_some(pos), set_motion)
}
/// Find the match of the item under or after the cursor, or of `init`. An operator that waits for
/// this motion becomes linewise when the match asks for it.
pub fn find_match_limit(
    operator: Option<&mut OperatorArguments>,
    init: i32,
    flags: i32,
    maxtravel: i64,
) -> Option<crate::value::mbyte::Position> {
    let (found, linewise) = findmatchlimit_pos(init, flags, maxtravel);
    if linewise && let Some(operator) = operator {
        operator.motion = 1;
    }
    found
}
/// # Safety
/// `oap` must be null or a valid writable `OperatorArguments` pointer on the main thread.
pub unsafe fn reovim_findmatchlimit(
    oap: *mut c_void,
    init: i32,
    flags: i32,
    maxtravel: i64,
) -> *mut crate::value::mbyte::Position {
    // SAFETY: Caller passes null or a valid, unshared `OperatorArguments`.
    let operator = unsafe { oap.cast::<OperatorArguments>().as_mut() };
    match find_match_limit(operator, init, flags, maxtravel) {
        Some(pos) => retired::set_match_position(pos),
        None => ptr::null_mut(),
    }
}
fn set_char_search_from_args(eval_args: crate::value::EvalArgs<'_>) {
    let Some(dict) = eval_args.dict(0) else {
        return;
    };
    let mut number_buffer = [0u8; 65];
    if let Some(val) = dict.find_value(b"char")
        && let Some(bytes) = val.str_bytes(&mut number_buffer)
    {
        let code = decode_utf8_char(bytes);
        let len = cluster_len(bytes) as i32;
        set_last_csearch_bytes(code, bytes, len);
    }
    for (key, until) in [(b"forward".as_slice(), false), (b"until".as_slice(), true)] {
        if let Some(val) = dict.find_value(key) {
            let enabled = val.number_checked().unwrap_or(0) != 0;
            if until {
                retired::last_until().store(enabled, core::sync::atomic::Ordering::Relaxed);
            } else {
                retired::last_direction().store(
                    if enabled { 1 } else { -1 },
                    core::sync::atomic::Ordering::Relaxed,
                );
            }
        }
    }
}
/// # Safety
/// Caller passes a valid `typval_T` argument array on the main thread.
pub unsafe fn reovim_f_setcharsearch(args: *mut crate::value::Value) {
    // SAFETY: Caller passes a valid `typval_T` argument array on the main thread.
    let eval_args = unsafe { crate::value::EvalArgs::from_raw(args) };
    set_char_search_from_args(eval_args);
}

pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_setmouse as setmouse;

#[inline]
fn match_col(pos: &mut crate::value::mbyte::Position) -> i32 {
    // SAFETY: Called on the main thread with a valid current window and mutable `Position`.
    unsafe {
        let mut column = 0;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_getvcol(
            *crate::value::window::host::current_win(),
            pos,
            core::ptr::null_mut(),
            &mut column,
            core::ptr::null_mut(),
        );
        column
    }
}

use crate::os_time::reovim_os_time as time;
use crate::value::mbyte::reovim_mb_isupper as upper;
#[inline]
fn skip_regexp_ex(
    pat: &core::ffi::CStr,
    delim: i32,
    magic: bool,
    copy: Option<&mut *mut u8>,
    magic_out: Option<&mut i32>,
) -> *mut u8 {
    // SAFETY: `pat` is a valid NUL-terminated CStr; optional `copy`/`magic_out` point to valid stack slots.
    unsafe {
        crate::regex::reovim_skip_regexp_ex(
            pat.as_ptr().cast_mut().cast(),
            delim,
            i32::from(magic),
            copy.map_or(ptr::null_mut(), core::ptr::from_mut),
            ptr::null_mut(),
            magic_out.map_or(ptr::null_mut(), core::ptr::from_mut),
        )
    }
}
#[inline]
fn magic(pat: &core::ffi::CStr) -> i32 {
    let mut m = 3i32;
    let use_magic = magic_set();
    skip_regexp_ex(pat, 0, use_magic, None, Some(&mut m));
    m
}
pub use crate::options::reovim_magic_isset as magic_set;
/// Adds the first `len` bytes of `pat` to the search history.
pub fn history(pat: &core::ffi::CStr, len: usize) {
    let len = len.min(pat.count_bytes());
    // SAFETY: `pat` holds at least `len` bytes and is only read, on the main thread.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_h_add(
            1,
            pat.as_ptr().cast_mut().cast(),
            len,
            true,
            0,
        );
    }
}
/// The pattern compiled last as a message shows it.
fn compiled_cstr(compiled: &Option<SharedText>) -> &core::ffi::CStr {
    compiled.as_ref().map_or(c"", SharedText::as_cstr)
}
#[inline]
fn missing_pattern(subst: bool) {
    crate::message::emsg_cstr(if subst {
        c"E33: No previous substitute regular expression"
    } else {
        c"E35: No previous regular expression"
    });
}
#[inline]
fn reverse_bytes(src: &[u8]) -> Vec<u8> {
    let mut dst = vec![0u8; src.len() + 1];
    reovim_base::text_unicode::reverse_clusters_into(
        src,
        &mut dst,
        crate::value::mbyte::arabic_shaping(),
        |c1, c2, state| reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(state)),
    );
    dst
}
#[inline]
fn give_warning_cstr(text: &core::ffi::CStr, highlight: bool) {
    crate::message::give_warning_cstr(text, highlight, false);
}
#[inline]
fn wrap_warning(top: bool) {
    if short_message(b's') {
        return;
    }
    let text = if top {
        c"search hit TOP, continuing at BOTTOM"
    } else {
        c"search hit BOTTOM, continuing at TOP"
    };
    give_warning_cstr(text, true);
}
#[inline]
fn compare(ic: bool, a: &[u8], b: &[u8]) -> i32 {
    if ic {
        crate::regex::compare(a, b)
    } else {
        match a.cmp(b) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }
}
#[inline]
fn compare_prefix(ic: bool, a: &[u8], b: &[u8], len: usize) -> i32 {
    if ic {
        crate::regex::compare(&a[..a.len().min(len)], &b[..b.len().min(len)])
    } else {
        crate::regex::cstr_strncmp_bytes(a, b, len)
    }
}
#[inline]
fn find_match_pos() -> Option<crate::value::mbyte::Position> {
    findmatchlimit_pos(0, 0, 0).0
}
#[inline]
fn beep_match() {
    crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(0x2000)
}
use crate::os_time::reovim_os_delay as delay;
use crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail as char_available;
use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as cursor_shape;
use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
fn move_position(pos: &mut crate::value::mbyte::Position, forward: bool, skipnul: bool) -> i32 {
    use crate::storage::memline;
    match (forward, skipnul) {
        (true, true) => memline::reovim_ml_increment_skip(pos),
        (true, false) => memline::reovim_ml_increment(pos),
        (false, true) => memline::reovim_ml_decrement_skip(pos),
        (false, false) => memline::reovim_ml_decrement(pos),
    }
}
use crate::upcalls_features::reovim_upcall_feat_fold_open_cursor as fold_open;
#[inline]
fn start_select() {
    crate::upcalls_l5_input::reovim_upcall_l5i_nm_may_start_select(i32::from(b'c'))
}
#[inline]
fn show_count(s: &core::ffi::CStr) {
    reovim_base::editor_globals::set_msg_ext_overwrite(true);
    crate::message::reovim_msg_ext_set_kind(reovim_base::message_kind::MessageKind::SearchCount);
    give_warning_cstr(s, false);
}
fn format_invalid_arg_error(arg: &[u8]) -> Vec<u8> {
    let prefix = b"E475: Invalid argument: ";
    let mut msg = Vec::with_capacity(prefix.len() + arg.len() + 1);
    msg.extend_from_slice(prefix);
    msg.extend_from_slice(arg);
    msg.push(0);
    msg
}
#[inline]
fn invalid_count_pos(arg: &core::ffi::CStr) {
    let msg = format_invalid_arg_error(arg.to_bytes());
    if let Ok(cstr) = core::ffi::CStr::from_bytes_with_nul(&msg) {
        crate::message::emsg_cstr(cstr);
    }
}
#[inline]
fn time_limit(msec: i64) -> u64 {
    // SAFETY: Delegates to the profiler time-limit helper with `reovim_os_hrtime`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_profile_setlimit(
            msec,
            crate::os_time::reovim_os_hrtime,
        )
    }
}
use crate::message::reovim_msg_putchar as message_char;
use crate::upcalls_features::reovim_upcall_feat_cmp_gotocmdline as goto_cmdline;
use crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck as fast_breakcheck;
fn format_i32_padded(dst: &mut [u8], value: i32, width: usize, suffix: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut tmp = [0u8; 16];
    let mut start = tmp.len();
    let mut mag = value.unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    if value < 0 {
        start -= 1;
        tmp[start] = b'-';
    }
    let digits = &tmp[start..];
    let mut pos = 0usize;
    let pad = width.saturating_sub(digits.len()).min(max_len - pos);
    dst[pos..pos + pad].fill(b' ');
    pos += pad;
    let take_digits = digits.len().min(max_len - pos);
    dst[pos..pos + take_digits].copy_from_slice(&digits[..take_digits]);
    pos += take_digits;
    let take_suffix = suffix.len().min(max_len - pos);
    dst[pos..pos + take_suffix].copy_from_slice(&suffix[..take_suffix]);
    pos += take_suffix;
    dst[pos] = 0;
    pos
}

#[inline]
fn path_numbers(count: i32, lnum: i32) {
    let mut buf = [0u8; 64];
    let n = format_i32_padded(&mut buf, count, 3, b": ");
    crate::message::msg_puts_hl_bytes(&buf[..n], 0, false);
    let n = format_i32_padded(&mut buf, lnum, 4, b"");
    crate::message::msg_puts_hl_bytes(&buf[..n], reovim_base::hlf::HLF_N, false);
    crate::message::msg_puts_hl_bytes(b" ", 0, false);
}
#[inline]
fn print_line(line: &core::ffi::CStr) {
    crate::message::msg_prt_line_bytes(line.to_bytes(), false)
}
/// Buffered RAII reader for include-file traversal (`:ilist`, `:checkpath`, `[I`, `[D`).
pub(super) struct PathReader {
    reader: std::io::BufReader<std::fs::File>,
    scratch: Vec<u8>,
}

impl PathReader {
    pub(super) fn open(filename: &core::ffi::CStr) -> Option<Self> {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt;
            std::ffi::OsStr::from_bytes(filename.to_bytes())
        };
        #[cfg(not(unix))]
        let path = std::str::from_utf8(filename.to_bytes()).ok()?;
        let file = std::fs::File::open(path).ok()?;
        Some(Self {
            reader: std::io::BufReader::new(file),
            scratch: Vec::with_capacity(512),
        })
    }

    /// Reads one line into `buf`, NUL-terminating it and discarding any tail past `buf.len() - 1`.
    /// Returns `true` on EOF or I/O error (matching `vim_fgets`).
    pub(super) fn read_line(&mut self, buf: &mut [u8]) -> bool {
        read_path_line_from(&mut self.reader, &mut self.scratch, buf)
    }
}

fn read_path_line_from(
    reader: &mut impl std::io::BufRead,
    scratch: &mut Vec<u8>,
    buf: &mut [u8],
) -> bool {
    use std::io::{BufRead, Read};
    let Some(max_read) = buf.len().checked_sub(1) else {
        return true;
    };
    if max_read == 0 {
        buf[0] = 0;
        return true;
    }
    scratch.clear();
    let n = match reader
        .by_ref()
        .take(max_read as u64)
        .read_until(b'\n', scratch)
    {
        Ok(0) | Err(_) => return true,
        Ok(n) => n,
    };
    buf[..n].copy_from_slice(&scratch[..n]);
    buf[n] = 0;
    if n == max_read && scratch[n - 1] != b'\n' {
        let _ = reader.skip_until(b'\n');
    }
    false
}
#[inline]
fn short_message(flag: u8) -> bool {
    reovim_base::option_values::shortmess(flag)
}

/// Typed search error messages replacing magic integer codes in `search_error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SearchErrorKind<'a> {
    InvalidString(&'a core::ffi::CStr),
    Interrupted,
    PatternNotFound(&'a core::ffi::CStr),
    HitTop(&'a core::ffi::CStr),
    HitBottom(&'a core::ffi::CStr),
    ExpectedSlashOrQuestion,
}

impl<'a> SearchErrorKind<'a> {
    #[inline]
    pub(super) const fn for_not_found(
        wrap: bool,
        hit_top: bool,
        pattern: &'a core::ffi::CStr,
    ) -> Self {
        if wrap {
            Self::PatternNotFound(pattern)
        } else if hit_top {
            Self::HitTop(pattern)
        } else {
            Self::HitBottom(pattern)
        }
    }

    #[inline]
    const fn pattern_cstr(self) -> Option<&'a core::ffi::CStr> {
        match self {
            Self::InvalidString(pattern)
            | Self::PatternNotFound(pattern)
            | Self::HitTop(pattern)
            | Self::HitBottom(pattern) => Some(pattern),
            Self::Interrupted | Self::ExpectedSlashOrQuestion => None,
        }
    }

    #[inline]
    const fn prefix_bytes(self) -> &'static [u8] {
        match self {
            Self::InvalidString(_) => b"E383: Invalid search string: ",
            Self::Interrupted => b"Interrupted",
            Self::PatternNotFound(_) => b"E486: Pattern not found: ",
            Self::HitTop(_) => b"E384: Search hit TOP without match for: ",
            Self::HitBottom(_) => b"E385: Search hit BOTTOM without match for: ",
            Self::ExpectedSlashOrQuestion => b"E386: Expected '?' or '/'  after ';'",
        }
    }

    #[inline]
    const fn message_cstr(self) -> &'static core::ffi::CStr {
        match self {
            Self::InvalidString(_) => c"E383: Invalid search string: %s",
            Self::Interrupted => c"Interrupted",
            Self::PatternNotFound(_) => c"E486: Pattern not found: %s",
            Self::HitTop(_) => c"E384: Search hit TOP without match for: %s",
            Self::HitBottom(_) => c"E385: Search hit BOTTOM without match for: %s",
            Self::ExpectedSlashOrQuestion => c"E386: Expected '?' or '/'  after ';'",
        }
    }
}

fn format_search_error_bytes(kind: SearchErrorKind<'_>, dst: &mut [u8]) -> usize {
    match kind.pattern_cstr() {
        Some(pattern) => {
            let n = crate::message::copy_fixed_message(dst, kind.prefix_bytes());
            n + crate::message::append_fixed_message(dst, pattern.to_bytes())
        }
        None => crate::message::copy_fixed_message(dst, kind.message_cstr().to_bytes()),
    }
}

/// Typed command-line UI steps for interactive search display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchCmdUiStep<'a> {
    Start,
    BusyStart,
    DisplayAndFinish(&'a core::ffi::CStr),
}

#[inline]
pub(super) fn search_error(kind: SearchErrorKind<'_>) {
    if kind.pattern_cstr().is_none() {
        crate::message::emsg_cstr(kind.message_cstr());
        return;
    }
    let mut buf = [0u8; 1025];
    format_search_error_bytes(kind, &mut buf);
    if let Ok(cstr) = core::ffi::CStr::from_bytes_until_nul(&buf) {
        crate::message::emsg_cstr(cstr);
    }
}
use crate::message::reovim_messaging as messaging;
use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
use crate::upcalls_l6_ui::ui_has_messages as external_messages;
#[inline]
fn command_ui(step: SearchCmdUiStep<'_>) {
    match step {
        SearchCmdUiStep::Start => {
            crate::message::reovim_msg_start();
            crate::message::reovim_msg_ext_set_kind(
                reovim_base::message_kind::MessageKind::SearchCmd,
            );
        }
        SearchCmdUiStep::BusyStart => crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start(),
        SearchCmdUiStep::DisplayAndFinish(text) => {
            crate::message::msg_outtrans_bytes(text.to_bytes(), 0, false);
            crate::message::reovim_msg_clr_eos();
            crate::message::reovim_msg_check();
            crate::upcalls_features::reovim_upcall_feat_cmp_gotocmdline(false);
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
            crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
            reovim_base::editor_globals::set_msg_nowait(true);
        }
    }
}
fn format_signed_offset(dst: &mut [u8], value: i64) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let max_len = dst.len() - 1;
    let mut tmp = [0u8; 24];
    let mut start = tmp.len();
    let mut mag = value.unsigned_abs();
    loop {
        start -= 1;
        tmp[start] = b'0' + (mag % 10) as u8;
        mag /= 10;
        if mag == 0 {
            break;
        }
    }
    start -= 1;
    tmp[start] = if value < 0 { b'-' } else { b'+' };
    let formatted = &tmp[start..];
    let take = formatted.len().min(max_len);
    dst[..take].copy_from_slice(&formatted[..take]);
    dst[take] = 0;
    take
}
#[inline]
fn composing_first(c: i32) -> bool {
    crate::grapheme::utf_iscomposing_first(c)
}
#[inline]
fn truncate_message(text: &core::ffi::CStr) -> Option<Vec<u8>> {
    let mut out = crate::message::msg_strtrunc_cstr(text, true)?;
    let end = out
        .iter()
        .position(|&b| b == 0)
        .map_or(out.len(), |nul| nul + 1);
    out.truncate(end);
    Some(out)
}
#[inline]
fn walk_position(pos: &mut crate::value::mbyte::Position, forward: bool) -> i32 {
    move_position(pos, forward, true)
}
#[inline]
fn wrapped_autocmd() {
    // SAFETY: Fires `EVENT_SEARCHWRAPPED` (96) with null optional pointers on the main thread.
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_apply(
            96,
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            ptr::null_mut(),
        );
    }
}
use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as previous_mark;

#[cfg(test)]
mod tests {
    use super::{
        line_has_rawstring_close, pat_has_uppercase_bytes, prev_col_matches, rawstring_delim,
    };

    #[test]
    fn pat_has_uppercase_respects_escapes_and_magic_modes() {
        let ascii_upper = |c: i32| (b'A' as i32..=b'Z' as i32).contains(&c);
        assert!(!pat_has_uppercase_bytes(
            b"hello_world",
            3,
            |_| 1,
            |s| i32::from(s[0]),
            ascii_upper
        ));
        assert!(pat_has_uppercase_bytes(
            b"helloWorld",
            3,
            |_| 1,
            |s| i32::from(s[0]),
            ascii_upper
        ));
        // Escaped uppercase (`\A`, `\_A`, `\%V`) is ignored in magic <= 3
        assert!(!pat_has_uppercase_bytes(
            b"\\A\\_B\\%C",
            3,
            |_| 1,
            |s| i32::from(s[0]),
            ascii_upper
        ));
        // Very magic (magic == 4): `%A` and `_B` are skipped, trailing `\` does not OOB
        assert!(!pat_has_uppercase_bytes(
            b"%A_B\\",
            4,
            |_| 1,
            |s| i32::from(s[0]),
            ascii_upper
        ));
        assert!(pat_has_uppercase_bytes(
            b"%aB",
            4,
            |_| 1,
            |s| i32::from(s[0]),
            ascii_upper
        ));
    }

    #[test]
    fn prev_col_matches_handles_bounds_and_multibyte_head_offset() {
        assert_eq!(prev_col_matches(b"abc", 0, b'a' as i32, |_| 0), (-1, false));
        assert_eq!(prev_col_matches(b"abc", 1, b'a' as i32, |_| 0), (0, true));
        assert_eq!(prev_col_matches(b"abc", 2, b'a' as i32, |_| 0), (1, false));
        // Simulates a 2-byte UTF-8 sequence starting at index 1
        assert_eq!(prev_col_matches(b"aXY", 3, b'X' as i32, |_| 1), (1, true));
        // Out-of-bounds col does not panic
        assert_eq!(prev_col_matches(b"ab", 10, b'b' as i32, |_| 0), (9, false));
    }

    #[test]
    fn rawstring_delim_and_close_detection_handle_bounds_and_custom_delimiters() {
        assert_eq!(rawstring_delim(b"R\"foo(bar)foo\"", 1), b"foo");
        assert_eq!(rawstring_delim(b"R\"(bar)\"", 1), b"");
        assert_eq!(rawstring_delim(b"R\"", 10), b"");

        assert!(line_has_rawstring_close(
            b"R\"foo(bar)foo\"",
            2,
            None,
            b"foo"
        ));
        assert!(!line_has_rawstring_close(
            b"R\"foo(bar)bar\"",
            2,
            None,
            b"foo"
        ));
        assert!(!line_has_rawstring_close(
            b"R\"foo(bar)foo\"",
            2,
            Some(9),
            b"foo"
        ));
        assert!(line_has_rawstring_close(b"hello)\"", 0, None, b""));
    }

    #[test]
    fn format_signed_offset_and_path_numbers_match_printf_width_and_signs() {
        use super::{format_i32_padded, format_signed_offset};
        let mut buf = [0xffu8; 32];
        assert_eq!(format_signed_offset(&mut buf, 0), 2);
        assert_eq!(&buf[..3], b"+0\0");
        assert_eq!(format_signed_offset(&mut buf, 42), 3);
        assert_eq!(&buf[..4], b"+42\0");
        assert_eq!(format_signed_offset(&mut buf, -7), 2);
        assert_eq!(&buf[..3], b"-7\0");
        assert_eq!(format_signed_offset(&mut buf, i64::MIN), 20);
        assert_eq!(&buf[..21], b"-9223372036854775808\0");

        let n = format_i32_padded(&mut buf, 1, 3, b": ");
        assert_eq!(&buf[..n + 1], b"  1: \0");
        let n = format_i32_padded(&mut buf, 42, 4, b"");
        assert_eq!(&buf[..n + 1], b"  42\0");
    }

    #[test]
    fn find_mps_in_slice_matches_ascii_and_utf8_pairs_with_switchit() {
        use super::{MpsMatch, find_mps_in_slice};
        let utf8_char = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or_else(|| i32::from(s[0]), |c| c as i32)
        };
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let mps = "(:),{:},[:],\u{00ab}:\u{00bb}".as_bytes();
        assert_eq!(
            find_mps_in_slice(mps, i32::from(b'('), false, utf8_char, utf8_len),
            Some(MpsMatch {
                init: i32::from(b'('),
                find: i32::from(b')'),
                backwards: false,
            })
        );
        assert_eq!(
            find_mps_in_slice(mps, i32::from(b'('), true, utf8_char, utf8_len),
            Some(MpsMatch {
                init: i32::from(b')'),
                find: i32::from(b'('),
                backwards: true,
            })
        );
        assert_eq!(
            find_mps_in_slice(mps, 0x00bb, false, utf8_char, utf8_len),
            Some(MpsMatch {
                init: 0x00bb,
                find: 0x00ab,
                backwards: true,
            })
        );
        assert_eq!(
            find_mps_in_slice(mps, i32::from(b'x'), false, utf8_char, utf8_len),
            None
        );
    }

    #[test]
    fn find_linecomment_offset_handles_c_and_lisp_rules() {
        use super::{find_linecomment_offset, may_open_comment};
        assert!(may_open_comment(b"x /* c", false) && !may_open_comment(b"x = \"a\" / 2", false));
        assert!(may_open_comment(b"R\"(a", true) && !may_open_comment(b"/* c */", true));
        assert_eq!(
            find_linecomment_offset(b"int x = 1; // comment", false, |_| false),
            11
        );
        assert_eq!(
            find_linecomment_offset(b"/*//* not line comment", false, |_| false),
            i32::MAX
        );
        assert_eq!(
            find_linecomment_offset(b"\"//\" // real", false, |off| off == 1),
            5
        );
        assert_eq!(
            find_linecomment_offset(b"(foo \"a;b\" ; real)", true, |_| false),
            11
        );
        assert_eq!(
            find_linecomment_offset(b"#\\; ; comment", true, |_| false),
            4
        );
        assert_eq!(
            find_linecomment_offset(b"\"esc\\\"still;in\" ; out", true, |_| false),
            16
        );
    }

    #[test]
    fn format_search_stat_label_and_alignment_match_expected_formats() {
        use super::{SearchStat, format_search_stat_label, write_search_stat_right_aligned};
        let stat = SearchStat {
            current: 3,
            count: 12,
            exact: true,
            incomplete: 0,
            last_maxcount: 99,
        };
        assert_eq!(format_search_stat_label(&stat, 99, false, false), b"[3/12]");
        assert_eq!(format_search_stat_label(&stat, 99, true, false), b"[12/3]");
        assert_eq!(
            format_search_stat_label(&stat, 99, false, true),
            b"W [3/12]"
        );
        assert_eq!(
            format_search_stat_label(&stat, 10, false, false),
            b"[3/>10]"
        );
        assert_eq!(format_search_stat_label(&stat, 10, true, false), b"[>10/3]");
        let over = SearchStat {
            current: 15,
            count: 20,
            ..stat
        };
        assert_eq!(
            format_search_stat_label(&over, 10, false, false),
            b"[>10/>10]"
        );
        let inc = SearchStat {
            incomplete: 1,
            ..stat
        };
        assert_eq!(format_search_stat_label(&inc, 99, false, true), b"W [?/??]");

        let mut msg = b"/foo      ".to_vec();
        write_search_stat_right_aligned(&mut msg, b"[3/12]");
        assert_eq!(&msg, b"/foo[3/12]");
    }

    #[test]
    fn parse_search_offset_and_message_helpers_preserve_semantics() {
        use super::{build_search_message_buf, parse_search_offset, rotate_leading_spaces_to_end};
        assert_eq!(parse_search_offset(b"+12rest", true), (true, false, 12, 3));
        assert_eq!(parse_search_offset(b"-rest", true), (true, false, -1, 1));
        assert_eq!(parse_search_offset(b"+", true), (true, false, 1, 1));
        assert_eq!(parse_search_offset(b"e+2;x", true), (false, true, 2, 3));
        assert_eq!(parse_search_offset(b"s-1", true), (false, false, -1, 3));
        assert_eq!(parse_search_offset(b"e+2", false), (false, false, 0, 0));

        let msg = build_search_message_buf(12, b'/', b"abc", b"+2", false, false);
        assert_eq!(&msg, b"/abc+2     \0");
        let silent = build_search_message_buf(6, b'/', b"abc", b"", false, true);
        assert_eq!(&silent, b"     \0");

        let mut rtl = b"   cba".to_vec();
        rotate_leading_spaces_to_end(&mut rtl);
        assert_eq!(&rtl, b"cba   ");
    }

    #[test]
    fn empty_multi_match_initializes_null_and_zero_positions() {
        let m = super::empty_multi_match();
        assert!(m.prog.is_null());
        assert_eq!(m.col, 0);
        assert_eq!(m.ic, 0);
        assert_eq!(m.maxcol, 0);
        for i in 0..10 {
            assert_eq!((m.start[i].line, m.start[i].col), (0, 0));
            assert_eq!((m.end[i].line, m.end[i].col), (0, 0));
        }
    }

    #[test]
    fn search_error_kind_selects_expected_not_found_messages() {
        use super::SearchErrorKind;
        let p = c"foo";
        assert_eq!(
            SearchErrorKind::for_not_found(true, true, p),
            SearchErrorKind::PatternNotFound(p)
        );
        assert_eq!(
            SearchErrorKind::for_not_found(false, true, p),
            SearchErrorKind::HitTop(p)
        );
        assert_eq!(
            SearchErrorKind::for_not_found(false, false, p),
            SearchErrorKind::HitBottom(p)
        );
        assert_eq!(
            SearchErrorKind::InvalidString(p).message_cstr(),
            c"E383: Invalid search string: %s"
        );
        assert_eq!(SearchErrorKind::Interrupted.message_cstr(), c"Interrupted");
        assert_eq!(
            SearchErrorKind::PatternNotFound(p).message_cstr(),
            c"E486: Pattern not found: %s"
        );
        assert_eq!(
            SearchErrorKind::HitTop(p).message_cstr(),
            c"E384: Search hit TOP without match for: %s"
        );
        assert_eq!(
            SearchErrorKind::HitBottom(p).message_cstr(),
            c"E385: Search hit BOTTOM without match for: %s"
        );
        assert_eq!(
            SearchErrorKind::ExpectedSlashOrQuestion.message_cstr(),
            c"E386: Expected '?' or '/'  after ';'"
        );
    }

    #[test]
    fn showmatch_pair_matching_distinguishes_open_and_close_chars() {
        use super::is_showmatch_char_in_pairs;
        let ascii_char = |s: &[u8]| i32::from(s[0]);
        let ascii_len = |_: &[u8]| 1usize;
        let mps = b"(:),{:},[:]";
        assert!(is_showmatch_char_in_pairs(
            mps,
            i32::from(b')'),
            false,
            ascii_char,
            ascii_len
        ));
        assert!(!is_showmatch_char_in_pairs(
            mps,
            i32::from(b'('),
            false,
            ascii_char,
            ascii_len
        ));
        assert!(is_showmatch_char_in_pairs(
            mps,
            i32::from(b'('),
            true,
            ascii_char,
            ascii_len
        ));
        assert!(!is_showmatch_char_in_pairs(
            mps,
            i32::from(b')'),
            true,
            ascii_char,
            ascii_len
        ));
        assert!(!is_showmatch_char_in_pairs(
            b"a:",
            i32::from(b'a'),
            false,
            ascii_char,
            ascii_len
        ));
    }

    #[test]
    fn preproc_and_comment_edge_slice_helpers_handle_bounds() {
        use super::{
            PreprocDirective, char_literal_skip, detect_comment_marker_at,
            has_even_trailing_backslashes, parse_preproc_directive, scan_line_quotes,
            skip_ascii_blanks,
        };
        assert_eq!(skip_ascii_blanks(b"  \t #if FOO", 0), 4);
        assert_eq!(
            parse_preproc_directive(b"  #  ifdef X"),
            Some((2, Some(PreprocDirective::If)))
        );
        assert_eq!(
            parse_preproc_directive(b"\t#elif Y"),
            Some((1, Some(PreprocDirective::ElseOrElif)))
        );
        assert_eq!(
            parse_preproc_directive(b"#endif"),
            Some((0, Some(PreprocDirective::Endif)))
        );
        assert_eq!(parse_preproc_directive(b"  #define X"), Some((2, None)));
        assert_eq!(parse_preproc_directive(b"  int x;"), None);

        assert_eq!(detect_comment_marker_at(b"/* a */", 0), Some((1, false, 1)));
        assert_eq!(detect_comment_marker_at(b"/* a */", 1), Some((1, false, 0)));
        assert_eq!(detect_comment_marker_at(b"/* a */", 5), Some((-1, true, 0)));
        assert_eq!(
            detect_comment_marker_at(b"/* a */", 6),
            Some((-1, true, -1))
        );
        assert_eq!(detect_comment_marker_at(b"/* a */", 7), None);

        assert_eq!(scan_line_quotes(b"\"a\" + \"b\"", 4), (1, 1));
        assert_eq!(scan_line_quotes(b"\"a\"", 2), (1, 0));
        assert!(has_even_trailing_backslashes(b"abc"));
        assert!(!has_even_trailing_backslashes(b"abc\\"));
        assert!(has_even_trailing_backslashes(b"abc\\\\"));

        assert_eq!(char_literal_skip(b"'a'", 0, false), Some(2));
        assert_eq!(char_literal_skip(b"'\\n'", 0, false), Some(3));
        assert_eq!(char_literal_skip(b"'a'", 2, true), Some(-2));
        assert_eq!(char_literal_skip(b"'\\n'", 3, true), Some(-3));
        assert_eq!(char_literal_skip(b"'a", 0, false), None);
    }

    #[test]
    fn format_search_offset_display_matches_vim_offset_syntax() {
        use super::{Offset, format_search_offset_display};
        let mut buf = [0u8; 40];
        let mut off = Offset {
            dir: b'/',
            line: true,
            end: false,
            amount: 2,
        };
        let n = format_search_offset_display(b'/', &off, &mut buf);
        assert_eq!(&buf[..n], b"/+2");

        off = Offset {
            dir: b'/',
            line: false,
            end: true,
            amount: -1,
        };
        let n = format_search_offset_display(b'/', &off, &mut buf);
        assert_eq!(&buf[..n], b"/e-1");

        off = Offset {
            dir: b'?',
            line: false,
            end: false,
            amount: 3,
        };
        let n = format_search_offset_display(b'?', &off, &mut buf);
        assert_eq!(&buf[..n], b"?s+3");

        off = Offset {
            dir: b'/',
            line: false,
            end: false,
            amount: 0,
        };
        assert_eq!(format_search_offset_display(b'/', &off, &mut buf), 0);
    }

    #[test]
    fn a_bracket_search_passes_over_lines_without_brackets_and_quotes() {
        use super::{BracketBytes, PassedLine};
        assert!(BracketBytes::new(0xab, 0xbb).is_none());
        assert!(BracketBytes::new(i32::from(b'('), 0).is_none());
        let parens = BracketBytes::new(i32::from(b'('), i32::from(b')')).unwrap();
        let over = |line: &[u8], lisp| parens.passes_over(line, lisp, false);
        for line in [&b"a(b"[..], b")", b"say \"x", b"it's"] {
            assert_eq!(over(line, false), None);
        }
        assert_eq!(over(b"", false), Some(PassedLine::EndsString));
        assert_eq!(over(b"a [b] {c}", false), Some(PassedLine::EndsString));
        assert_eq!(over(b"goes on \\", false), Some(PassedLine::KeepsString));
        assert_eq!(over(b"x ; note", false), Some(PassedLine::EndsString));
        assert_eq!(over(b"x ; note", true), Some(PassedLine::KeepsString));
        assert_eq!(over(b"#\\; no note", true), Some(PassedLine::EndsString));
        assert_eq!(parens.passes_over(b"{", false, true), None);
        assert!(parens.passes_over(b" {", false, true).is_some());
        assert_eq!((parens.last(b"a(b)c"), parens.last(b"abc")), (3, 0));
        assert_eq!((parens.first(b"a(b)c"), parens.first(b"abc")), (1, 3));
    }

    #[test]
    fn check_prevcol_and_find_char_in_line_handle_ascii_and_utf8() {
        use super::{CharSearchQuery, CharTarget, check_prevcol, find_char_in_line};

        let mut prev = -1;
        assert!(check_prevcol(b"abc", 2, i32::from(b'b'), Some(&mut prev)));
        assert_eq!(prev, 1);
        assert!(!check_prevcol(b"abc", 0, i32::from(b'a'), None));

        // Forward `f` / `t` on ASCII
        assert_eq!(
            find_char_in_line(
                b"ababa",
                CharSearchQuery {
                    start_col: 0,
                    dir: 1,
                    count: 2,
                    stop: true,
                    until: false,
                    target: CharTarget::Byte(i32::from(b'a')),
                }
            ),
            Some(4)
        );
        assert_eq!(
            find_char_in_line(
                b"ababa",
                CharSearchQuery {
                    start_col: 0,
                    dir: 1,
                    count: 1,
                    stop: true,
                    until: true,
                    target: CharTarget::Byte(i32::from(b'a')),
                }
            ),
            Some(1)
        );
        assert_eq!(
            find_char_in_line(
                b"ababa",
                CharSearchQuery {
                    start_col: 0,
                    dir: 1,
                    count: 3,
                    stop: true,
                    until: false,
                    target: CharTarget::Byte(i32::from(b'a')),
                }
            ),
            None
        );

        // Backward `T` on ASCII stops just after the char (char_len 1, #156).
        assert_eq!(
            find_char_in_line(
                b"ababa",
                CharSearchQuery {
                    start_col: 4,
                    dir: -1,
                    count: 1,
                    stop: true,
                    until: true,
                    target: CharTarget::Byte(i32::from(b'a')),
                }
            ),
            Some(3)
        );

        // Backward `F` / `T` on UTF-8 multibyte
        let line = "a한b한c".as_bytes();
        let han = "한".as_bytes();
        assert_eq!(
            find_char_in_line(
                line,
                CharSearchQuery {
                    start_col: 0,
                    dir: 1,
                    count: 1,
                    stop: true,
                    until: false,
                    target: CharTarget::Cluster(han),
                }
            ),
            Some(1)
        );
        assert_eq!(
            find_char_in_line(
                line,
                CharSearchQuery {
                    start_col: 0,
                    dir: 1,
                    count: 2,
                    stop: true,
                    until: false,
                    target: CharTarget::Cluster(han),
                }
            ),
            Some(5)
        );
        assert_eq!(
            find_char_in_line(
                line,
                CharSearchQuery {
                    start_col: 8,
                    dir: -1,
                    count: 1,
                    stop: true,
                    until: false,
                    target: CharTarget::Cluster(han),
                }
            ),
            Some(5)
        );
        assert_eq!(
            find_char_in_line(
                line,
                CharSearchQuery {
                    start_col: 8,
                    dir: -1,
                    count: 1,
                    stop: true,
                    until: true,
                    target: CharTarget::Cluster(han),
                }
            ),
            Some(8)
        );
    }

    #[test]
    fn match_exact_line_and_invalid_arg_error_are_pure_safe_rust() {
        use super::{format_invalid_arg_error, match_exact_line_bytes};
        assert_eq!(
            match_exact_line_bytes(b"  hello world", b"hello", false, false, 5),
            (2, true)
        );
        assert_eq!(
            match_exact_line_bytes(b"\tHELLO", b"hello", true, true, 0),
            (1, true)
        );
        assert_eq!(
            match_exact_line_bytes(b"   ", b"", false, false, 0),
            (3, false)
        );
        assert_eq!(
            format_invalid_arg_error(b"badpos"),
            b"E475: Invalid argument: badpos\0"
        );
    }

    #[test]
    fn line_buf_and_next_cluster_col_handle_utf8_and_nul_safety() {
        use super::{LineBuf, next_cluster_col};
        let mut lb = LineBuf::new();
        lb.set_bytes(b"hello");
        assert_eq!(lb.bytes(), b"hello");
        assert_eq!(lb.cstr(), c"hello");
        lb.set_bytes(b"");
        assert_eq!(lb.bytes(), b"");
        assert_eq!(lb.cstr(), c"");

        let utf8 = "a한b".as_bytes();
        assert_eq!(next_cluster_col(utf8, 0), 1);
        assert_eq!(next_cluster_col(utf8, 1), 4);
        assert_eq!(next_cluster_col(utf8, 4), 5);
        assert_eq!(next_cluster_col(utf8, 5), 5);
        assert_eq!(next_cluster_col(utf8, 20), 20);
    }

    #[test]
    fn searchcount_entries_match_expected() {
        use super::{SearchStat, searchcount_stat_entries};
        let stat = SearchStat {
            current: 2,
            count: 7,
            exact: true,
            incomplete: 0,
            last_maxcount: 99,
        };
        assert_eq!(
            searchcount_stat_entries(&stat),
            [
                (b"current".as_slice(), 2),
                (b"total".as_slice(), 7),
                (b"exact_match".as_slice(), 1),
                (b"incomplete".as_slice(), 0),
                (b"maxcount".as_slice(), 99),
            ]
        );
    }

    #[test]
    fn resolve_find_match_init_detects_comments_preproc_and_flags() {
        use super::resolve_find_match_init;
        use crate::value::mbyte::Position;

        let mut pos = Position {
            line: 1,
            col: 0,
            extra: 0,
        };
        let cmt = resolve_find_match_init(b"/* hi */", &mut pos, 47, -1, false, false)
            .expect("comment mode");
        assert_eq!(cmt.comment_dir, -1);
        assert!(cmt.ignore_comment_end);
        assert!(cmt.backward);
        assert!(!cmt.raw);

        let mut pos2 = Position {
            line: 1,
            col: 1,
            extra: 0,
        };
        let pre = resolve_find_match_init(b"  #if FOO", &mut pos2, 0, 0, false, false)
            .expect("preproc directive");
        assert_eq!(pre.hash_dir, 1);

        let mut pos3 = Position {
            line: 1,
            col: 0,
            extra: 0,
        };
        let marker = resolve_find_match_init(b"/* x */", &mut pos3, 0, 0, false, false)
            .expect("comment marker");
        assert_eq!(marker.comment_dir, 1);
        assert!(!marker.backward);
        assert_eq!(pos3.col, 1);
    }

    #[test]
    fn path_line_crlf_trim_and_error_formatting_are_pure_safe_rust() {
        use super::{
            SearchErrorKind, clone_multi_match, empty_multi_match, ends_with_backslash,
            format_search_error_bytes, trim_path_line_crlf,
        };

        let mut line = *b"foo\\bar\r\n\0\0\0";
        let len = trim_path_line_crlf(&mut line, 9);
        assert_eq!(len, 7);
        assert_eq!(&line[..len + 1], b"foo\\bar\0");

        let mut cont = *b"hello\\\n\0";
        let cont_len = trim_path_line_crlf(&mut cont, 7);
        assert_eq!(cont_len, 6);
        assert!(ends_with_backslash(&cont[..cont_len]));
        assert!(!ends_with_backslash(b""));

        let mut err_buf = [0u8; 128];
        let n =
            format_search_error_bytes(SearchErrorKind::PatternNotFound(c"needle"), &mut err_buf);
        assert_eq!(&err_buf[..n + 1], b"E486: Pattern not found: needle\0");

        let mut reader = std::io::Cursor::new(b"first\r\n1234567890\nab\0cd\ntail".as_slice());
        let mut scratch = Vec::new();
        let mut buf = [0xffu8; 8];
        assert!(!super::read_path_line_from(&mut reader, &mut scratch, &mut buf));
        assert_eq!(&buf[..8], b"first\r\n\0");
        assert!(!super::read_path_line_from(&mut reader, &mut scratch, &mut buf));
        assert_eq!(&buf[..8], b"1234567\0");
        assert!(!super::read_path_line_from(&mut reader, &mut scratch, &mut buf));
        assert_eq!(&buf[..7], b"ab\0cd\n\0");
        assert!(!super::read_path_line_from(&mut reader, &mut scratch, &mut buf));
        assert_eq!(&buf[..5], b"tail\0");
        assert!(super::read_path_line_from(&mut reader, &mut scratch, &mut buf));

        let mut src = empty_multi_match();
        src.col = 7;
        src.ic = 1;
        src.start[0].line = 3;
        let cloned = clone_multi_match(&src);
        assert_eq!(cloned.col, 7);
        assert_eq!(cloned.ic, 1);
        assert_eq!(cloned.start[0].line, 3);
    }
}
