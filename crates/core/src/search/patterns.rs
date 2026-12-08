//! Search-pattern ownership and nested saves operate directly on C-owned slots.
use core::{ffi::c_void, ptr};
#[path = "path.rs"]
pub(crate) mod path;
#[path = "retired.rs"]
pub mod retired;
#[path = "state.rs"]
pub mod state;
pub use crate::value::abi_types::{SearchOffset as Offset, SearchPattern as Pattern};
pub use path::reovim_find_pattern_in_path;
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
    pub changedtick: i32,
    pub pattern: *mut u8,
    pub pattern_len: usize,
    pub buffer: *mut c_void,
}
#[repr(C)]
pub struct SearchArgs {
    pub stop_line: i32,
    pub time: *mut u64,
    pub timed_out: i32,
    pub wrapped: i32,
}
const SEARCHHOST_CHAR_CAPACITY: usize = 33;
const SEARCHHOST_CAP_OPERATOR: usize = 0;
const SEARCHHOST_CAP_CHAR: usize = 16;
const SEARCHHOST_CAP_LENGTH: usize = 52;
const SEARCHHOST_CAP_COMPOSING: usize = 20;
const SEARCHHOST_CAP_COUNT: usize = 68;
const SEARCHHOST_CAP_ARG: usize = 72;
const SEARCHHOST_OP_INCLUSIVE: usize = 17;
const SEARCHHOST_OP_MOTION: usize = 8;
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
fn duplicate(bytes: &[u8]) -> *mut u8 {
    let len = bytes.len();
    // SAFETY: Allocates `len + 1` bytes via `xmalloc`, copies `bytes`, and NUL-terminates.
    unsafe {
        let p = crate::allocation::xmalloc(len + 1).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), p, len);
        *p.add(len) = 0;
        p
    }
}
fn free_pattern(p: &mut Pattern) {
    // SAFETY: `p`'s fields are null or heap-allocated via `xmalloc` on the main thread.
    unsafe {
        crate::allocation::xfree(p.pattern.cast());
        crate::allocation::xfree(p.additional);
    }
}
fn copy_pattern(src: &Pattern, dest: &mut Pattern) {
    *dest = *src;
    if !src.pattern.is_null() {
        // SAFETY: `src.pattern` is readable for `src.len` bytes.
        let bytes = unsafe { core::slice::from_raw_parts(src.pattern, src.len) };
        dest.pattern = duplicate(bytes);
    }
}
unsafe fn save_re_pat(index: i32, pat: *mut u8, len: usize, magic: i32) {
    // SAFETY: `index` is 0 or 1 and `pat` is readable for `len` bytes on the main thread.
    unsafe {
        let slot = retired::PatternSlot::from_index(index);
        let mut p = retired::pattern_slot(slot);
        if p.pattern == pat {
            return;
        }
        free_pattern(&mut p);
        p.pattern = duplicate(core::slice::from_raw_parts(pat, len));
        p.len = len;
        p.magic = magic != 0;
        p.no_scs = reovim_base::editor_globals::no_smartcase();
        p.timestamp = time();
        p.additional = ptr::null_mut();
        retired::write_pattern_slot(slot, p);
        retired::last_index().store(index, core::sync::atomic::Ordering::Relaxed);
        if *retired::highlight_option() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                self::retired::UPD_SOME_VALID,
            );
        }
        crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);
    }
}
export!(reovim_save_re_pat,save_re_pat,(index:i32,pat:*mut u8,len:usize,magic:i32) -> ());
fn save_search_patterns() {
    // SAFETY: Called on the editor main thread where search pattern slots are exclusively accessed.
    unsafe {
        let old = retired::save_level().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if old != 0 {
            return;
        }
        for i in 0..2 {
            let src = retired::pattern_slot(retired::PatternSlot::from_index(i));
            copy_pattern(&src, &mut *retired::saved_patterns().add(i as usize));
        }
        let cur_pat = retired::pattern().load(core::sync::atomic::Ordering::Relaxed);
        if cur_pat.is_null() {
            retired::saved_pattern().store(ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
            retired::saved_pattern_len().store(0, core::sync::atomic::Ordering::Relaxed);
        } else {
            let cur_len = retired::pattern_len().load(core::sync::atomic::Ordering::Relaxed);
            retired::saved_pattern().store(
                duplicate(core::slice::from_raw_parts(cur_pat, cur_len)),
                core::sync::atomic::Ordering::Relaxed,
            );
            retired::saved_pattern_len().store(cur_len, core::sync::atomic::Ordering::Relaxed);
        }
        retired::saved_index().store(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
        retired::saved_highlight().store(
            reovim_base::editor_globals::no_hlsearch(),
            core::sync::atomic::Ordering::Relaxed,
        );
    }
}
export_safe_abi!(reovim_save_search_patterns,save_search_patterns,() -> ());
fn restore_search_patterns() {
    // SAFETY: Called on the editor main thread matching a prior `save_search_patterns` call.
    unsafe {
        let remaining =
            retired::save_level().fetch_sub(1, core::sync::atomic::Ordering::Relaxed) - 1;
        if remaining != 0 {
            return;
        }
        for i in 0..2 {
            let slot = retired::PatternSlot::from_index(i);
            let mut dst = retired::pattern_slot(slot);
            free_pattern(&mut dst);
            retired::write_pattern_slot(slot, *retired::saved_patterns().add(i as usize));
        }
        state::reovim_search_set_forward();
        let saved_pat = retired::saved_pattern().load(core::sync::atomic::Ordering::Relaxed);
        let old_pat = retired::pattern().swap(saved_pat, core::sync::atomic::Ordering::Relaxed);
        crate::allocation::xfree(old_pat.cast());
        retired::pattern_len().store(
            retired::saved_pattern_len().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
        retired::last_index().store(
            retired::saved_index().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
        crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(
            retired::saved_highlight().load(core::sync::atomic::Ordering::Relaxed),
        );
    }
}
export_safe_abi!(reovim_restore_search_patterns,restore_search_patterns,() -> ());
fn save_last_search_pattern() {
    // SAFETY: Called on the editor main thread where saved search pattern slots are exclusively accessed.
    unsafe {
        let level =
            retired::last_save_level().fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
        if level != 1 {
            return;
        }
        let src = retired::pattern_slot(retired::PatternSlot::Search);
        copy_pattern(&src, &mut *retired::saved_last());
        retired::saved_last_index().store(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
        retired::saved_last_highlight().store(
            reovim_base::editor_globals::no_hlsearch(),
            core::sync::atomic::Ordering::Relaxed,
        );
    }
}
export_safe_abi!(reovim_save_last_search_pattern,save_last_search_pattern,() -> ());
fn restore_last_search_pattern() {
    // SAFETY: Called on the editor main thread matching a prior `save_last_search_pattern` call.
    unsafe {
        let level =
            retired::last_save_level().fetch_sub(1, core::sync::atomic::Ordering::Relaxed) - 1;
        if level > 0 {
            return;
        }
        if level != 0 {
            error(
                c"restore_last_search_pattern() called more often than save_last_search_pattern()"
                    .as_ptr()
                    .cast(),
            );
            return;
        }
        let dst = retired::pattern_slot(retired::PatternSlot::Search);
        let saved = &mut *retired::saved_last();
        crate::allocation::xfree(dst.pattern.cast());
        retired::write_pattern_slot(retired::PatternSlot::Search, *saved);
        saved.pattern = ptr::null_mut();
        saved.len = 0;
        state::reovim_search_set_forward();
        retired::last_index().store(
            retired::saved_last_index().load(core::sync::atomic::Ordering::Relaxed),
            core::sync::atomic::Ordering::Relaxed,
        );
        crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(
            retired::saved_last_highlight().load(core::sync::atomic::Ordering::Relaxed),
        );
    }
}
export_safe_abi!(reovim_restore_last_search_pattern,restore_last_search_pattern,() -> ());
unsafe fn set_last_csearch(c: i32, s: *mut u8, len: i32) {
    // SAFETY: Caller passes `s` readable for `len` bytes on the main thread.
    unsafe {
        retired::last_char().store(c as u8, core::sync::atomic::Ordering::Relaxed);
        retired::char_len().store(len, core::sync::atomic::Ordering::Relaxed);
        if len != 0 {
            let copy_len = (len as usize).min(SEARCHHOST_CHAR_CAPACITY);
            ptr::copy_nonoverlapping(s, retired::char_bytes(), copy_len);
        } else {
            ptr::write_bytes(retired::char_bytes(), 0, SEARCHHOST_CHAR_CAPACITY);
        }
    }
}
export!(reovim_set_last_csearch,set_last_csearch,(c:i32,s:*mut u8,len:i32) -> ());
unsafe fn set_last_search_pat(s: *const u8, index: i32, magic: i32, setlast: bool) {
    // SAFETY: `index` is 0 or 1 and `s` is null or a valid NUL-terminated pattern string.
    unsafe {
        let slot = retired::PatternSlot::from_index(index);
        let mut p = retired::pattern_slot(slot);
        free_pattern(&mut p);
        if *s == 0 {
            p.pattern = ptr::null_mut();
            p.len = 0;
        } else {
            p.len = crate::garray::string_len(s);
            p.pattern = duplicate(core::slice::from_raw_parts(s, p.len));
        }
        p.timestamp = time();
        p.additional = ptr::null_mut();
        p.magic = magic != 0;
        p.no_scs = false;
        p.offset.dir = b'/';
        p.offset.line = false;
        p.offset.end = false;
        p.offset.amount = 0;
        retired::write_pattern_slot(slot, p);
        state::reovim_search_set_forward();
        if setlast {
            retired::last_index().store(index, core::sync::atomic::Ordering::Relaxed);
        }
        if retired::save_level().load(core::sync::atomic::Ordering::Relaxed) != 0 {
            let saved = &mut *retired::saved_patterns().add(index as usize);
            free_pattern(saved);
            // Preserve the original source slot, including its offset and metadata.
            *saved = retired::pattern_slot(retired::PatternSlot::Search);
            if p.pattern.is_null() {
                saved.pattern = ptr::null_mut();
                saved.len = 0;
            } else {
                saved.pattern = duplicate(core::slice::from_raw_parts(p.pattern, p.len));
                saved.len = p.len;
            }
            retired::saved_index().store(
                retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
                core::sync::atomic::Ordering::Relaxed,
            );
        }
        if *retired::highlight_option() != 0
            && index == retired::last_index().load(core::sync::atomic::Ordering::Relaxed)
            && !reovim_base::editor_globals::no_hlsearch()
        {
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
fn check_prevcol(line: &core::ffi::CStr, col: i32, ch: i32, prev: Option<&mut i32>) -> bool {
    let bytes = line.to_bytes();
    let (prev_col, matched) = prev_col_matches(bytes, col, ch, |idx| {
        crate::value::mbyte::utf_head_off_slice(bytes, idx) as i32
    });
    if let Some(prev_out) = prev {
        *prev_out = prev_col;
    }
    matched
}
fn find_rawstring_end(
    line: &core::ffi::CStr,
    start: &crate::value::mbyte::Position,
    end: &crate::value::mbyte::Position,
) -> bool {
    let delim = rawstring_delim(line.to_bytes(), start.col.max(0) as usize).to_vec();
    // SAFETY: Called on the main thread with a live current buffer and valid line range `start..=end`.
    unsafe {
        for n in start.line..=end.line {
            let s = crate::storage::memline::native::ml_get_buf(*retired::current_buf(), n);
            let s_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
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
            if line_has_rawstring_close(s_bytes, start_col, end_col, &delim) {
                return true;
            }
        }
        false
    }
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

#[allow(clippy::too_many_arguments)]
unsafe fn search_regcomp(
    mut pat: *mut u8,
    mut len: usize,
    used: *mut *mut u8,
    save: i32,
    which: i32,
    options: i32,
    matched: *mut crate::regex::MultiMatch,
) -> i32 {
    // SAFETY: Caller passes valid pattern/out-pointers and `MultiMatch` on the main thread.
    unsafe {
        *crate::regex::rc_did_emsg() = false;
        let mut magic = i32::from(magic_set());
        if pat.is_null() || *pat == 0 {
            let index = if which == 2 {
                retired::last_index().load(core::sync::atomic::Ordering::Relaxed)
            } else {
                which
            };
            let p = retired::pattern_slot(retired::PatternSlot::from_index(index));
            if p.pattern.is_null() {
                missing_pattern(which == 1);
                *crate::regex::rc_did_emsg() = true;
                return 0;
            }
            pat = p.pattern;
            len = p.len;
            magic = i32::from(p.magic);
            reovim_base::editor_globals::set_no_smartcase(p.no_scs);
        } else if options & 0x20 != 0 {
            history(pat, len);
        }
        if !used.is_null() {
            *used = pat;
        }
        let new_pat = if crate::value::window::host::curwin_live().is_some_and(|w| {
            w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0
                && w.read_cstr_bytes(reovim_base::typed_refs::win::RLCMD)
                    .first()
                    == Some(&b's')
        }) {
            reverse(core::ffi::CStr::from_ptr(pat.cast()))
        } else {
            duplicate(core::slice::from_raw_parts(pat, len))
        };
        let old_pat = retired::pattern().swap(new_pat, core::sync::atomic::Ordering::Relaxed);
        crate::allocation::xfree(old_pat.cast());
        retired::pattern_len().store(len, core::sync::atomic::Ordering::Relaxed);
        if options & 0x400 == 0 && *retired::cmd_flags() & 0x1000 == 0 {
            if save == 0 || save == 2 {
                save_re_pat(0, pat, len, magic);
            }
            if save == 1 || save == 2 {
                save_re_pat(1, pat, len, magic);
            }
        }
        (*matched).ic = ignorecase_opt(
            core::ffi::CStr::from_ptr(pat.cast()),
            *retired::ignorecase(),
            *retired::smartcase(),
        );
        (*matched).maxcol = 0;
        (*matched).prog = crate::regex::reovim_vim_regcomp(pat, i32::from(magic != 0));
        i32::from(!(*matched).prog.is_null())
    }
}
export!(reovim_search_regcomp,search_regcomp,(pat:*mut u8,len:usize,used:*mut *mut u8,save:i32,which:i32,options:i32,matched:*mut crate::regex::MultiMatch) -> i32);
unsafe fn last_pat_prog(matched: *mut crate::regex::MultiMatch) {
    // SAFETY: Caller passes a valid `MultiMatch` pointer on the main thread.
    unsafe {
        let last_idx = retired::last_index().load(core::sync::atomic::Ordering::Relaxed);
        if retired::pattern_slot(retired::PatternSlot::from_index(last_idx))
            .pattern
            .is_null()
        {
            (*matched).prog = ptr::null_mut();
            return;
        }
        reovim_base::editor_globals::add_emsg_off(1);
        search_regcomp(
            c"".as_ptr().cast_mut().cast(),
            0,
            ptr::null_mut(),
            0,
            last_idx,
            0x400,
            matched,
        );
        reovim_base::editor_globals::add_emsg_off(-(1));
    }
}
export!(reovim_last_pat_prog,last_pat_prog,(matched:*mut crate::regex::MultiMatch) -> ());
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
    target_byte: i32,
    target_cluster: &'a [u8],
}

/// Pure Safe Rust character-search kernel for `f`/`F`/`t`/`T` motions on a UTF-8 line slice.
fn find_char_in_line(line: &[u8], query: CharSearchQuery<'_>) -> Option<i32> {
    let mut col = query.start_col;
    let mut count = query.count;
    let mut stop = query.stop;
    let dir = query.dir;
    let len = line.len() as i32;
    let char_len = query.target_cluster.len() as i32;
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
            let matched = if char_len <= 1 {
                line.get(pos)
                    .is_some_and(|&b| i32::from(b) == query.target_byte)
            } else {
                line.get(pos..)
                    .is_some_and(|rest| rest.starts_with(query.target_cluster))
            };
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
unsafe fn search_for_exact_line(
    buf: *mut c_void,
    pos: *mut crate::value::mbyte::Position,
    dir: i32,
    pat: *mut u8,
) -> i32 {
    // SAFETY: Caller passes valid `buf`, `pos`, and NUL-terminated `pat` on the main thread.
    unsafe {
        let mut start = 0;
        let len = crate::upcalls_l5_input::reovim_upcall_l5i_compl_len();
        let lines = || {
            reovim_base::typed_refs::LiveBuffer::from_raw(buf)
                .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
        };
        if lines() == 0 {
            return 0;
        }
        loop {
            (*pos).line += dir;
            if (*pos).line < 1 {
                if *retired::wrapscan() != 0 {
                    (*pos).line = lines();
                    wrap_warning(true);
                } else {
                    (*pos).line = 1;
                    break;
                }
            } else if (*pos).line > lines() {
                if *retired::wrapscan() != 0 {
                    (*pos).line = 1;
                    wrap_warning(false);
                } else {
                    (*pos).line = 1;
                    break;
                }
            }
            if (*pos).line == start {
                break;
            }
            if start == 0 {
                start = (*pos).line;
            }
            let line = crate::storage::memline::native::ml_get_buf(buf, (*pos).line);
            let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
            let col = skip_ascii_blanks(line_bytes, 0);
            (*pos).col = col as i32;
            if crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_adding()
                && !crate::upcalls_l5_input::reovim_upcall_l5i_compl_status_sol()
            {
                if compare(
                    *retired::ignorecase() != 0,
                    core::ffi::CStr::from_ptr(line.add(col).cast()),
                    core::ffi::CStr::from_ptr(pat.cast()),
                ) == 0
                {
                    return 1;
                }
            } else if !line_bytes[col..].is_empty() {
                debug_assert!(len >= 0);
                if compare_prefix(
                    *retired::ignorecase() != 0,
                    line.add(col),
                    pat,
                    len as usize,
                ) == 0
                {
                    return 1;
                }
            }
        }
        0
    }
}
export!(reovim_search_for_exact_line,search_for_exact_line,(buf:*mut c_void,pos:*mut crate::value::mbyte::Position,dir:i32,pat:*mut u8) -> i32);
unsafe fn searchc(cap: *mut c_void, mut until: bool) -> i32 {
    // SAFETY: Caller passes a valid `cmdarg_T` pointer on the main thread.
    unsafe {
        let cap = cap.cast::<u8>();
        let mut c = ptr::read(cap.add(SEARCHHOST_CAP_CHAR).cast::<i32>());
        let mut dir = ptr::read(cap.add(SEARCHHOST_CAP_ARG).cast::<i32>());
        let count = ptr::read(cap.add(SEARCHHOST_CAP_COUNT).cast::<i32>());
        let mut stop = true;
        if c != 0 {
            if !reovim_base::editor_globals::key_stuffed() {
                retired::last_char().store(c as u8, core::sync::atomic::Ordering::Relaxed);
                retired::last_direction().store(dir, core::sync::atomic::Ordering::Relaxed);
                retired::last_until().store(until, core::sync::atomic::Ordering::Relaxed);
                let len = ptr::read(cap.add(SEARCHHOST_CAP_LENGTH).cast::<i32>());
                if len != 0 {
                    retired::char_len().store(len, core::sync::atomic::Ordering::Relaxed);
                    ptr::copy_nonoverlapping(
                        cap.add(SEARCHHOST_CAP_COMPOSING),
                        retired::char_bytes(),
                        len as usize,
                    );
                } else {
                    retired::char_len().store(
                        crate::unicode::reovim_utf_char2bytes(c, retired::char_bytes()),
                        core::sync::atomic::Ordering::Relaxed,
                    );
                }
            }
        } else {
            let last_c = retired::last_char().load(core::sync::atomic::Ordering::Relaxed);
            if last_c == 0 && retired::char_len().load(core::sync::atomic::Ordering::Relaxed) <= 1 {
                return 0;
            }
            let prev_dir = retired::last_direction().load(core::sync::atomic::Ordering::Relaxed);
            dir = if dir != 0 { -prev_dir } else { prev_dir };
            until = retired::last_until().load(core::sync::atomic::Ordering::Relaxed);
            c = i32::from(last_c);
            if count == 1 && until && !cpo_contains(b';') {
                stop = false;
            }
        }
        let op = ptr::read(cap.add(SEARCHHOST_CAP_OPERATOR).cast::<*mut u8>());
        *op.add(SEARCHHOST_OP_INCLUSIVE).cast::<bool>() = dir != -1;
        let pos = crate::value::window::host::curwin_live_mut()
            .expect("live curwin")
            .field_ptr(reovim_base::typed_refs::win::CURSOR);
        let p = crate::storage::memline::native::ml_get_buf(*retired::current_buf(), (*pos).line);
        let len = crate::regex::reovim_regex_line_len(*retired::current_buf(), (*pos).line);
        let line_slice = core::slice::from_raw_parts(p, len.max(0) as usize);
        let char_len = retired::char_len().load(core::sync::atomic::Ordering::Relaxed);
        let target_cluster = if char_len > 1 {
            core::slice::from_raw_parts(
                retired::char_bytes(),
                (char_len as usize).min(SEARCHHOST_CHAR_CAPACITY),
            )
        } else {
            &[]
        };
        let Some(new_col) = find_char_in_line(
            line_slice,
            CharSearchQuery {
                start_col: (*pos).col,
                dir,
                count,
                stop,
                until,
                target_byte: c,
                target_cluster,
            },
        ) else {
            return 0;
        };
        (*pos).col = new_col;
        1
    }
}
export!(reovim_searchc,searchc,(cap:*mut c_void,until:bool) -> i32);
fn is_zero_width(
    pattern_opt: Option<&[u8]>,
    move_to: bool,
    cur: &crate::value::mbyte::Position,
    direction: i32,
) -> i32 {
    // SAFETY: Called on the main thread with valid buffer, window, and optional pattern slice.
    unsafe {
        let mut result = -1;
        let errors = reovim_base::editor_globals::called_emsg();
        let (pattern, len) = match pattern_opt {
            Some(pat) => (pat.as_ptr().cast_mut(), pat.len()),
            None => {
                let p = retired::pattern_slot(retired::PatternSlot::from_index(
                    retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
                ));
                (p.pattern, p.len)
            }
        };
        let mut matched = empty_multi_match();
        if search_regcomp(pattern, len, ptr::null_mut(), 0, 0, 0x400, &mut matched) == 0 {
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
        if searchit(
            *retired::current_win(),
            *retired::current_buf(),
            &mut pos,
            ptr::null_mut(),
            direction,
            pattern,
            len,
            1,
            0x400 + if move_to { 0 } else { 0x100 },
            0,
            ptr::null_mut(),
        ) != 0
        {
            let nmatched;
            loop {
                matched.start[0].col += 1;
                let count = crate::regex::reovim_vim_regexec_multi(
                    &mut matched,
                    *retired::current_win(),
                    *retired::current_buf(),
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
        result
    }
}
fn showmatch(c: i32) {
    use crate::value::window::host as win_host;
    use reovim_base::typed_refs::{buf, win};
    // SAFETY: Called on the editor main thread with valid current buffer and window state.
    unsafe {
        let w_mut = win_host::curwin_live_mut().expect("live curwin in showmatch");
        let so: *mut i64 = if w_mut.read(win::SCROLLOFF) >= 0 {
            w_mut.field_ptr(win::SCROLLOFF)
        } else {
            retired::scrolloff()
        };
        let siso: *mut i64 = if w_mut.read(win::SIDESCROLLOFF) >= 0 {
            w_mut.field_ptr(win::SIDESCROLLOFF)
        } else {
            retired::sidescrolloff()
        };
        let pairs_bytes = win_host::curbuf_live()
            .expect("live curbuf in showmatch")
            .read_cstr_bytes(buf::MATCHPAIRS);
        let reverse = (w_mut.read(win::RIGHTLEFT) ^ *retired::reverse_insert()) != 0;
        if !is_showmatch_char_in_pairs(pairs_bytes, c, reverse, decode_utf8_char, cluster_len) {
            return;
        }
        let matched = find_match();
        if matched.is_null() {
            beep_match();
            return;
        }
        let w = win_host::curwin_live().expect("live curwin in showmatch");
        if (*matched).line < w.read(win::TOPLINE) || (*matched).line >= w.read(win::BOTLINE) {
            return;
        }
        if w.read(win::WRAP) == 0 {
            let col = match_col(&mut *matched);
            let w = win_host::curwin_live().expect("live curwin in showmatch");
            let left = w.read(win::LEFTCOL);
            let width = w.read(win::VIEW_WIDTH);
            if col < left || col >= left + width {
                return;
            }
        }
        let matched = *matched;
        let saved = win_host::curwin_live()
            .expect("live curwin in showmatch")
            .read(win::CURSOR);
        let saved_so = *so;
        let saved_siso = *siso;
        let mut w_mut = win_host::curwin_live_mut().expect("live curwin in showmatch");
        let virtcol = w_mut.read(win::VIRTUAL_COLUMN);
        if reovim_base::editor_globals::dollar_vcol() >= 0
            && reovim_base::editor_globals::dollar_vcol() <= virtcol
        {
            reovim_base::editor_globals::set_dollar_vcol(-1);
        }
        w_mut.write(win::VIRTUAL_COLUMN, virtcol + 1);
        let dollar = reovim_base::editor_globals::dollar_vcol();
        let state = *retired::state();
        *retired::state() = 0x6010;
        cursor_shape();
        win_host::curwin_live_mut()
            .expect("live curwin in showmatch")
            .write(win::CURSOR, matched);
        *so = 0;
        *siso = 0;
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(false);
        let _ = crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        flush();
        reovim_base::editor_globals::set_dollar_vcol(dollar);
        if cpo_contains(b'm') {
            delay(
                (*retired::matchtime() as u64)
                    .wrapping_mul(100)
                    .wrapping_add(8),
                true,
            );
        } else if !char_available() {
            delay(
                (*retired::matchtime() as u64)
                    .wrapping_mul(100)
                    .wrapping_add(9),
                false,
            );
        }
        win_host::curwin_live_mut()
            .expect("live curwin in showmatch")
            .write(win::CURSOR, saved);
        *so = saved_so;
        *siso = saved_siso;
        *retired::state() = state;
        cursor_shape();
    }
}
export_safe_abi!(reovim_showmatch,showmatch,(c:i32) -> ());
fn current_search(count: i32, forward: bool) -> i32 {
    // SAFETY: Called on the editor main thread with valid current buffer and window state.
    unsafe {
        use crate::value::mbyte::Position;
        let visual = crate::regex::visual_pos().cast_mut();
        let active = crate::value::window::host::visual_active();
        let wrapscan = retired::wrapscan().cast_mut();
        let saved_wrap = *wrapscan != 0;
        let saved_visual = *visual;
        let cursor = || {
            crate::value::window::host::curwin_live_mut()
                .expect("live curwin")
                .field_ptr(reovim_base::typed_refs::win::CURSOR)
        };
        let less = |a: Position, b: Position| (a.line, a.col) < (b.line, b.col);
        if *active
            && **crate::startup::globals_retired::p_sel
                .get()
                .cast::<*mut u8>()
                == b'e'
            && less(*visual, *cursor())
        {
            move_position(&mut *cursor(), false, false);
        }
        let skip = forward && *active && less(*cursor(), *visual);
        let mut pos = *cursor();
        let original = pos;
        if *active {
            move_position(&mut pos, forward, true);
        }
        let p = retired::pattern_slot(retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        ));
        let pat_opt = (!p.pattern.is_null()).then(|| core::slice::from_raw_parts(p.pattern, p.len));
        let zero = is_zero_width(pat_opt, true, &*cursor(), 1);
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
                *wrapscan = 0;
            }
            let p = retired::pattern_slot(retired::PatternSlot::from_index(
                retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            ));
            let result = searchit(
                *retired::current_win(),
                *retired::current_buf(),
                &mut pos,
                &mut end,
                if dir { 1 } else { -1 },
                p.pattern,
                p.len,
                if round == 0 { 1 } else { count },
                0x400 | flags,
                0,
                ptr::null_mut(),
            );
            *wrapscan = i32::from(saved_wrap);
            if round == 1 && result == 0 {
                *cursor() = original;
                if *active {
                    *visual = saved_visual;
                }
                return 0;
            } else if round == 0 && result == 0 {
                if forward {
                    pos = Position {
                        line: 0,
                        col: 0,
                        extra: 0,
                    };
                } else {
                    let buffer = crate::value::window::host::curwin_live()
                        .expect("live curwin")
                        .read(reovim_base::typed_refs::win::BUFFER);
                    pos.line = reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
                        .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES));
                    pos.col = crate::regex::reovim_regex_line_len(buffer, pos.line);
                }
            }
        }
        if !*active {
            *visual = pos;
        }
        *cursor() = end;
        if less(*visual, end) && forward {
            if skip {
                *cursor() = pos;
            } else {
                move_position(&mut *cursor(), false, false);
            }
        } else if *active && less(*cursor(), *visual) && forward {
            *cursor() = pos;
        }
        *active = true;
        reovim_base::editor_globals::set_visual_mode(118);
        if **crate::startup::globals_retired::p_sel
            .get()
            .cast::<*mut u8>()
            == b'e'
        {
            if forward && !less(*cursor(), *visual) {
                move_position(&mut *cursor(), true, false);
            } else if !forward && !less(*visual, *cursor()) {
                move_position(&mut *visual, true, false);
            }
        }
        if *retired::fold_flags() & FOLD_SEARCH != 0 && *retired::key_typed() {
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
unsafe fn f_searchcount(args: *mut crate::value::Value, ret: *mut crate::value::Value) {
    use crate::value::mbyte::Position;
    use crate::value::{
        reovim_tv_dict_add_nr, reovim_tv_dict_alloc_ret, reovim_tv_dict_find,
        reovim_tv_get_number_chk, reovim_tv_list_find,
    };
    // SAFETY: Caller passes valid `typval_T` `argvars` and `rettv` pointers on the main thread.
    unsafe {
        let mut pos = crate::value::window::host::curwin_live()
            .expect("live curwin")
            .read(reovim_base::typed_refs::win::CURSOR);
        let mut pattern = ptr::null();
        let mut maxcount = *retired::max_search_count() as i32;
        let mut timeout = 40;
        let mut recompute = true;
        reovim_tv_dict_alloc_ret(ret);
        if (*args).kind != 0 {
            if !check_count_args(&*args) {
                return;
            }
            let dict = (*args).data.dict;
            let mut error = false;
            for (key, target) in [(c"timeout", 0), (c"maxcount", 1), (c"recompute", 2)] {
                let item = reovim_tv_dict_find(dict, key.as_ptr().cast(), -1);
                if !item.is_null() {
                    let number = reovim_tv_get_number_chk(&(*item).value, &mut error);
                    if error {
                        return;
                    }
                    match target {
                        0 => timeout = number as i32,
                        1 => maxcount = number as i32,
                        _ => recompute = number != 0,
                    }
                }
            }
            let item = reovim_tv_dict_find(dict, c"pattern".as_ptr().cast(), -1);
            if !item.is_null() {
                pattern = crate::value::typval_retired::reovim_value_string(
                    &(*item).value,
                    ptr::null_mut(),
                    true,
                );
                if pattern.is_null() {
                    return;
                }
            }
            let item = reovim_tv_dict_find(dict, c"pos".as_ptr().cast(), -1);
            if !item.is_null() {
                if (*item).value.kind != 4 {
                    invalid_count_pos(c"pos");
                    return;
                }
                let list = (*item).value.data.list;
                if list.is_null() || (*list).len != 3 {
                    invalid_count_pos(c"List format should be [lnum, col, off]");
                    return;
                }
                for index in 0..3 {
                    let li = reovim_tv_list_find(list, index);
                    if !li.is_null() {
                        let number = reovim_tv_get_number_chk(&(*li).value, &mut error) as i32;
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
        let mut slot = retired::pattern_slot(pat_slot_kind);
        if pattern.is_null() || *pattern != 0 {
            if !pattern.is_null() {
                crate::allocation::xfree(slot.pattern.cast());
                slot.len = core::ffi::CStr::from_ptr(pattern.cast()).to_bytes().len();
                slot.pattern = duplicate(core::slice::from_raw_parts(pattern, slot.len));
                retired::write_pattern_slot(pat_slot_kind, slot);
            }
            if !slot.pattern.is_null() && *slot.pattern != 0 {
                let mut stat = SearchStat::default();
                let pos_ptr = &mut pos as *mut Position;
                update_search_stat(
                    0, &*pos_ptr, &*pos_ptr, &mut stat, recompute, maxcount, timeout,
                );
                for (key, number) in [
                    (c"current", stat.current),
                    (c"total", stat.count),
                    (c"exact_match", i32::from(stat.exact)),
                    (c"incomplete", stat.incomplete),
                    (c"maxcount", stat.last_maxcount),
                ] {
                    reovim_tv_dict_add_nr(
                        (*ret).data.dict,
                        key.as_ptr().cast(),
                        key.to_bytes().len(),
                        i64::from(number),
                    );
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
    buf: *mut c_void,
    changedtick: i64,
    /// on_bytes sees changed text before changedtick moves (#116).
    splice_epoch: u64,
    ic: i32,
    magic: bool,
    /// `'regexpengine'` and the `l` bit of `'cpoptions'` used by the regex compiler.
    compile_options: (i32, bool),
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

fn index_key(buf: *mut c_void, changedtick: i64, ic: i32, magic: bool) -> IndexKey {
    // SAFETY: Called on the editor main thread where regex/path option globals are initialized.
    unsafe {
        IndexKey {
            buf,
            changedtick,
            splice_epoch: crate::storage::updates::SPLICE_EPOCH
                .load(std::sync::atomic::Ordering::Relaxed),
            ic,
            magic,
            compile_options: crate::regex::compile_options_key(),
            maxmem: *crate::upcall_exports_l2::reovim_upcall_l2_path_option_var(6).cast::<i64>(),
            cpo_c: cpo_contains(b'c'),
        }
    }
}

/// `ignorecase_opt` without its `no_smartcase` reset: the ignore-case value
/// `search_regcomp(NULL, RE_LAST)` would compile the last pattern with.
fn last_pattern_ic(slot: &Pattern) -> i32 {
    // SAFETY: `slot.pattern` is a NUL-terminated pattern on the main thread.
    unsafe {
        let ic = *retired::ignorecase();
        if ic != 0
            && !slot.no_scs
            && *retired::smartcase() != 0
            && !retired::reovim_search_infercase()
        {
            i32::from(!pat_has_uppercase(core::ffi::CStr::from_ptr(
                slot.pattern.cast(),
            )))
        } else {
            ic
        }
    }
}

thread_local! {
    static MATCH_INDEX: RefCell<Option<MatchIndex>> = const { RefCell::new(None) };
}

/// `'cpoptions'` contains `flag`.
fn cpo_contains(flag: u8) -> bool {
    // SAFETY: `'cpoptions'` is a live NUL-terminated option string on the main thread.
    unsafe {
        core::ffi::CStr::from_ptr((*retired::cpo()).cast())
            .to_bytes()
            .contains(&flag)
    }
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
pub unsafe fn lookup_hl_match(
    buf: *mut c_void,
    lnum: i32,
    min_col: i32,
    ic: i32,
) -> Option<Option<(i32, i32)>> {
    // SAFETY: process-lifetime `reovim_search_host` on the editor main thread.
    unsafe {
        if buf != *retired::current_buf() {
            return None;
        }
        let pat_slot = retired::pattern_slot(retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        ));
        if pat_slot.pattern.is_null() || pat_slot.len == 0 {
            return None;
        }
        let pat_bytes = core::slice::from_raw_parts(pat_slot.pattern, pat_slot.len);
        let tick = retired::reovim_search_changedtick();
        let magic = pat_slot.magic;
        MATCH_INDEX.with_borrow(|slot| {
            let idx = slot.as_ref()?;
            let key = index_key(buf, tick, ic, magic);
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
    }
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
    // SAFETY: Called on the main thread with valid buffer, window, and search pattern state.
    unsafe {
        let saved_wrap = *retired::wrapscan();
        let p = *pos;
        let cache = retired::stat_cache();
        *stat = SearchStat::default();
        if dir == 0 && !recompute && order((*cache).last) != (0, 0, 0) {
            *stat = (*cache).stat;
            return;
        }
        (*cache).stat.last_maxcount = maxcount;
        let wrapped = (dir == 63 && order((*cache).last) < order(p))
            || (dir == 47 && order(p) < order((*cache).last));
        let pattern = retired::pattern_slot(retired::PatternSlot::from_index(
            retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
        ));
        let cur_buf = *retired::current_buf();
        let cur_tick = retired::reovim_search_changedtick();
        let pat_bytes: &[u8] = if !pattern.pattern.is_null() && pattern.len > 0 {
            core::slice::from_raw_parts(pattern.pattern, pattern.len)
        } else {
            &[]
        };
        let cur_key = index_key(
            cur_buf,
            cur_tick,
            if pat_bytes.is_empty() {
                0
            } else {
                last_pattern_ic(&pattern)
            },
            pattern.magic,
        );

        // Fast path: serve search count directly from the shared MatchIndex in O(log M).
        if let Some((current, count, exact, incomplete)) =
            stat_from_match_index(cur_key, pat_bytes, p, maxcount)
        {
            (*cache).stat.current = current;
            (*cache).stat.count = count;
            (*cache).stat.exact = exact;
            (*cache).stat.incomplete = incomplete;
            (*cache).last = p;
            (*cache).buffer = cur_buf;
            (*cache).changedtick = cur_tick as i32;
            *stat = (*cache).stat;
            *retired::wrapscan().cast_mut() = saved_wrap;
            return;
        }

        let cache_pat_matches = !(*cache).pattern.is_null()
            && (*cache).pattern_len == pattern.len
            && core::slice::from_raw_parts((*cache).pattern, (*cache).pattern_len) == pat_bytes;
        if !(i64::from((*cache).changedtick) == cur_tick
            && cache_pat_matches
            && order((*cache).last) == order(*cursor)
            && (*cache).buffer == *retired::current_buf())
            || wrapped
            || (*cache).stat.current < 0
            || (maxcount > 0 && (*cache).stat.current > maxcount)
            || recompute
        {
            (*cache).stat.current = 0;
            (*cache).stat.count = 0;
            (*cache).stat.exact = false;
            (*cache).stat.incomplete = 0;
            (*cache).last = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            (*cache).buffer = *retired::current_buf();
        }
        if order((*cache).last) == order(*cursor)
            && !wrapped
            && (if dir == 0 || dir == 47 {
                (*cache).stat.current < (*cache).stat.count
            } else {
                (*cache).stat.current > 1
            })
        {
            (*cache).stat.current += if dir == 0 {
                0
            } else if dir == 47 {
                1
            } else {
                -1
            };
        } else {
            let mut done = false;
            let mut end = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            *retired::wrapscan().cast_mut() = 0;
            let start = if timeout > 0 {
                time_limit(i64::from(timeout))
            } else {
                0
            };
            let mut reusable = empty_multi_match();
            let mut indexable =
                is_indexable_pattern(pat_bytes) && order((*cache).last) == (0, 0, 0);
            let mut collected: Vec<(Position, Position)> = Vec::new();
            while !*crate::value::host::got_int()
                && searchit_impl::<true>(
                    *retired::current_win(),
                    *retired::current_buf(),
                    ptr::addr_of_mut!((*cache).last),
                    &mut end,
                    1,
                    ptr::null_mut(),
                    0,
                    1,
                    0x400,
                    2,
                    ptr::null_mut(),
                    &mut reusable,
                ) != 0
            {
                done = true;
                if timeout > 0
                    && crate::upcalls_l4_eval::reovim_upcall_l4e_profile_passed_limit(start)
                {
                    (*cache).stat.incomplete = 1;
                    break;
                }
                if indexable {
                    let s = (*cache).last;
                    if s.line == end.line && s.col < end.col {
                        collected.push((s, end));
                    } else {
                        indexable = false;
                        collected.clear();
                    }
                }
                (*cache).stat.count += 1;
                if order((*cache).last) <= order(p) {
                    (*cache).stat.current = (*cache).stat.count;
                    if order(p) < order(end) {
                        (*cache).stat.exact = true;
                    }
                }
                fast_breakcheck();
                if maxcount > 0 && (*cache).stat.count > maxcount {
                    (*cache).stat.incomplete = 2;
                    break;
                }
            }
            crate::regex::entry_vim_regfree(reusable.prog);
            if *crate::value::host::got_int() {
                (*cache).stat.current = -1;
            }
            if indexable
                && !collected.is_empty()
                && !*crate::value::host::got_int()
                && (*cache).stat.incomplete == 0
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
                crate::allocation::xfree((*cache).pattern.cast());
                let pattern = retired::pattern_slot(retired::PatternSlot::from_index(
                    retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
                ));
                (*cache).pattern =
                    duplicate(core::slice::from_raw_parts(pattern.pattern, pattern.len));
                (*cache).pattern_len = pattern.len;
                (*cache).changedtick = retired::reovim_search_changedtick() as i32;
                (*cache).buffer = *retired::current_buf();
                (*cache).last = p;
            }
        }
        *stat = (*cache).stat;
        *retired::wrapscan().cast_mut() = saved_wrap;
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn show_pat_in_path(
    mut text: *mut u8,
    kind: i32,
    shown: bool,
    action: i32,
    file: *mut c_void,
    line_number: *mut i32,
    count: i32,
) {
    // SAFETY: Caller passes valid NUL-terminated `line`, optional `FILE*`, and writable `line_number`.
    unsafe {
        if shown {
            message_char(10);
        } else if reovim_base::editor_globals::msg_silent() == 0 {
            goto_cmdline(true);
        }
        if *crate::value::host::got_int() {
            return;
        }
        let mut len = crate::garray::string_len(text);
        loop {
            if !file.is_null() {
                if len > 0 && *text.add(len - 1) == 10 {
                    len -= 1;
                }
                if len > 0 && *text.add(len - 1) == 13 {
                    len -= 1;
                }
                *text.add(len) = 0;
            }
            if action == 4 {
                path_numbers(count, *line_number);
            }
            print_line(core::ffi::CStr::from_ptr(text.cast()));
            if *crate::value::host::got_int() || kind != 2 || len == 0 || *text.add(len - 1) != 92 {
                break;
            }
            if !file.is_null() {
                if read_path_line(text, file) {
                    break;
                }
                len = crate::garray::string_len(text);
                *line_number += 1;
            } else {
                *line_number += 1;
                let buffer = *retired::current_buf();
                if *line_number
                    > reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
                        .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
                {
                    break;
                }
                text = crate::storage::memline::native::ml_get_buf(buffer, *line_number);
                len = crate::regex::reovim_regex_line_len(buffer, *line_number) as usize;
            }
            message_char(10);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn searchit(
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
    // SAFETY: Caller passes valid buffer, window, position, pattern, and optional `SearchArgs`.
    unsafe {
        searchit_impl::<false>(
            win,
            buf,
            pos,
            end_pos,
            dir,
            pat,
            patlen,
            count,
            options,
            pat_use,
            extra,
            ptr::null_mut(),
        )
    }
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

#[allow(clippy::too_many_arguments)]
unsafe fn searchit_impl<const COUNT_ONLY: bool>(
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
    reusable: *mut crate::regex::MultiMatch,
) -> i32 {
    use crate::regex::reovim_vim_regexec_multi;
    // Counting always walks forward once without wrapping, messages or offsets.
    // Specialize the same search logic so these branches disappear at compile time.
    let dir = if COUNT_ONLY { 1 } else { dir };
    let mut count = if COUNT_ONLY { 1 } else { count };
    let options = if COUNT_ONLY { 0x400 } else { options };
    let extra = if COUNT_ONLY { ptr::null_mut() } else { extra };
    // SAFETY: Caller passes valid buffer, window, position, pattern, and optional `SearchArgs`.
    unsafe {
        let lines = || {
            reovim_base::typed_refs::LiveBuffer::from_raw(buf)
                .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
        };
        let errors = reovim_base::editor_globals::called_emsg();
        let mut local = empty_multi_match();
        let matched = if COUNT_ONLY && !reusable.is_null() {
            // The internal count loop owns this private stack slot;no caller snapshot is needed.
            &mut *reusable
        } else {
            if !reusable.is_null() {
                // Native compiled callers publish their match state only at transaction return.
                ptr::copy_nonoverlapping(reusable, &raw mut local, 1);
            }
            &mut local
        };
        let (stop, tm, timed_out) = if extra.is_null() {
            (0, ptr::null_mut(), ptr::null_mut())
        } else {
            (
                (*extra).stop_line,
                (*extra).time,
                ptr::addr_of_mut!((*extra).timed_out),
            )
        };

        if matched.prog.is_null()
            && search_regcomp(
                pat,
                patlen,
                ptr::null_mut(),
                0,
                pat_use,
                options & (0x20 | 0x400),
                matched,
            ) == 0
        {
            if options & 0x0c != 0 && !*crate::regex::rc_did_emsg() {
                let pat_ptr = retired::pattern().load(core::sync::atomic::Ordering::Relaxed);
                let pat_cstr = if pat_ptr.is_null() {
                    c""
                } else {
                    core::ffi::CStr::from_ptr(pat_ptr.cast())
                };
                search_error(SearchErrorKind::InvalidString(pat_cstr));
            }
            if !COUNT_ONLY && !reusable.is_null() {
                ptr::copy_nonoverlapping(&raw const local, reusable, 1);
            }
            return 0;
        }
        // Fast path (RS-167): serve `n`/`N`/search directly from the shared MatchIndex
        // in O(log M) with 0 regex executions when the index covers this buffer & pattern.
        if !COUNT_ONLY
            && buf == *retired::current_buf()
            && stop == 0
            && reusable.is_null()
            && (options & (0x40 | 0x20 | 0x1000)) == 0
            && (pat_use == 0 || pat_use == 2)
            && (*pos).line >= 1
        {
            let pat_slot = retired::pattern_slot(retired::PatternSlot::from_index(
                retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
            ));
            // Same magic `search_regcomp` used above; `matched.ic` is its ignore-case result.
            // `search_regcomp` reads an empty pattern (`n` passes "") as the last pattern too.
            let (pat_bytes, magic) = if pat.is_null() || *pat == 0 {
                if !pat_slot.pattern.is_null() && pat_slot.len > 0 {
                    (
                        core::slice::from_raw_parts(pat_slot.pattern, pat_slot.len),
                        pat_slot.magic,
                    )
                } else {
                    (&[][..], false)
                }
            } else {
                let len = if patlen > 0 {
                    patlen
                } else {
                    crate::garray::string_len(pat)
                };
                (core::slice::from_raw_parts(pat, len), magic_set())
            };
            let cur_tick = retired::reovim_search_changedtick();
            let wrap = *retired::wrapscan() != 0;
            let include_start = (options & 0x100) != 0;
            let key = index_key(buf, cur_tick, matched.ic, magic);

            match lookup_match_index(key, pat_bytes, *pos, dir, count, include_start, wrap) {
                IndexLookup::Miss => {}
                IndexLookup::NotFound => {
                    if options & 0x0c == 0x0c {
                        let pat_ptr =
                            retired::pattern().load(core::sync::atomic::Ordering::Relaxed);
                        let pat_cstr = if pat_ptr.is_null() {
                            c""
                        } else {
                            core::ffi::CStr::from_ptr(pat_ptr.cast())
                        };
                        search_error(SearchErrorKind::for_not_found(wrap, dir == -1, pat_cstr));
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
                        if !extra.is_null() {
                            (*extra).wrapped = 1;
                        }
                    }
                    *pos = ms;
                    (*pos).extra = 0;
                    if !end_pos.is_null() {
                        *end_pos = me;
                        (*end_pos).extra = 0;
                    }
                    *retired::match_lines() = 0;
                    *retired::match_endcol() = me.col;
                    crate::regex::entry_vim_regfree(matched.prog);
                    return 1;
                }
            }
        }

        let from_end = cpo_contains(b'c');
        let aborted = || {
            *crate::value::host::got_int()
                || reovim_base::editor_globals::called_emsg() > errors
                || (!timed_out.is_null() && *timed_out != 0)
        };
        let mut submatch = 0;
        let mut first_match = true;
        let mut break_loop = false;
        let mut found;
        let mut line_number;
        let mut fast_filter = crate::regex::SearchFastFilter::from_multi_match(matched);
        let mut skipped_fast: u32 = 0;
        let mut parallel_pat = if !COUNT_ONLY
            && (tm.is_null() || *tm.cast::<u64>() == 0)
            && !matched.prog.is_null()
            && (pat_use == 0 || pat_use == 2)
            && crate::regex::entry_re_multiline(matched.prog) == 0
        {
            let raw_bytes = if pat.is_null() || *pat == 0 {
                let pat_slot = retired::pattern_slot(retired::PatternSlot::from_index(
                    retired::last_index().load(core::sync::atomic::Ordering::Relaxed),
                ));
                if !pat_slot.pattern.is_null() && pat_slot.len > 0 {
                    core::slice::from_raw_parts(pat_slot.pattern, pat_slot.len)
                } else {
                    &[][..]
                }
            } else {
                let len = if patlen > 0 {
                    patlen
                } else {
                    crate::garray::string_len(pat)
                };
                core::slice::from_raw_parts(pat, len)
            };
            crate::storage::parallel_search::parse_simple_pattern(raw_bytes, matched.ic != 0)
        } else {
            None
        };
        loop {
            let char_len = if (*pos).col == i32::MAX {
                0
            } else if (*pos).line >= 1 && (*pos).line <= lines() && (*pos).col < i32::MAX - 2 {
                let text = crate::storage::memline::native::ml_get_buf(buf, (*pos).line);
                if crate::regex::reovim_regex_line_len(buf, (*pos).line) <= (*pos).col {
                    1
                } else {
                    crate::regex::cluster(text.offset((*pos).col as isize)) as i32
                }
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
            if (*pos).line == 0 {
                (*pos).line = 1;
                (*pos).col = 0;
                first_line = false;
            }
            line_number = if dir == -1 && start.col == 0 && options & 0x100 == 0 {
                first_line = false;
                (*pos).line - 1
            } else {
                (*pos).line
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
                        (*pos).col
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
                    if !first_line && let Some(sp) = effective_parallel_pat {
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
                            match crate::storage::parallel_search::find_first_matching_line(
                                buf,
                                r_lo,
                                r_hi,
                                dir,
                                sp,
                                crate::value::host::got_int(),
                                Some(crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck),
                                deadline,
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
                                    if *crate::value::host::got_int() {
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
                        let mut text = if line_number + matchpos.line > lines() {
                            c"".as_ptr().cast_mut().cast::<u8>()
                        } else {
                            crate::storage::memline::native::ml_get_buf(
                                buf,
                                line_number + matchpos.line,
                            )
                        };
                        if dir == 1 && first_line {
                            let mut ok = true;
                            while matchpos.line == 0
                                && (if options & 0x40 != 0 && first_match {
                                    nmatched == 1 && end.col - 1 < start.col + extra_col
                                } else {
                                    matchpos.col
                                        - i32::from(*text.offset(matchpos.col as isize) == 0)
                                        < start.col + extra_col
                                })
                            {
                                let col = if from_end {
                                    if nmatched > 1 {
                                        ok = false;
                                        break;
                                    }
                                    let mut col = end.col;
                                    if col == matchpos.col && *text.offset(col as isize) != 0 {
                                        col +=
                                            crate::regex::cluster(text.offset(col as isize)) as i32;
                                    }
                                    col
                                } else {
                                    let mut col = matched.col;
                                    if *text.offset(col as isize) != 0 {
                                        col +=
                                            crate::regex::cluster(text.offset(col as isize)) as i32;
                                    }
                                    col
                                };
                                if col == 0 && options & 0x100 != 0 {
                                    break;
                                }
                                if *text.offset(col as isize) == 0 {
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
                                text =
                                    crate::storage::memline::native::ml_get_buf(buf, line_number);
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
                                let col = if from_end {
                                    if nmatched > 1 {
                                        break;
                                    }
                                    let mut col = end.col;
                                    if col == matchpos.col && *text.offset(col as isize) != 0 {
                                        col +=
                                            crate::regex::cluster(text.offset(col as isize)) as i32;
                                    }
                                    col
                                } else {
                                    if matchpos.line > 0 {
                                        break;
                                    }
                                    let mut col = matchpos.col;
                                    if *text.offset(col as isize) != 0 {
                                        col +=
                                            crate::regex::cluster(text.offset(col as isize)) as i32;
                                    }
                                    col
                                };
                                let ended = *text.offset(col as isize) == 0;
                                if !ended {
                                    nmatched = reovim_vim_regexec_multi(
                                        matched,
                                        win,
                                        buf,
                                        line_number + matchpos.line,
                                        col,
                                        tm,
                                        timed_out,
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
                                text = crate::storage::memline::native::ml_get_buf(
                                    buf,
                                    line_number + matchpos.line,
                                );
                            }
                            if !ok {
                                next_line!();
                            }
                        }
                        if options & 0x40 != 0
                            && options & 0x80 == 0
                            && !(matchpos.line == end.line && matchpos.col == end.col)
                        {
                            (*pos).line = line_number + end.line;
                            (*pos).col = end.col;
                            if end.col == 0 {
                                if (*pos).line > 1 {
                                    (*pos).line -= 1;
                                    (*pos).col =
                                        crate::regex::reovim_regex_line_len(buf, (*pos).line);
                                }
                            } else {
                                (*pos).col -= 1;
                                if (*pos).line <= lines() {
                                    let text = crate::storage::memline::native::ml_get_buf(
                                        buf,
                                        (*pos).line,
                                    );
                                    (*pos).col -= crate::regex::reovim_regex_head_off(
                                        text,
                                        text.offset((*pos).col as isize),
                                    );
                                }
                            }
                            if !end_pos.is_null() {
                                (*end_pos).line = line_number + matchpos.line;
                                (*end_pos).col = matchpos.col;
                            }
                        } else {
                            (*pos).line = line_number + matchpos.line;
                            (*pos).col = matchpos.col;
                            if !end_pos.is_null() {
                                (*end_pos).line = line_number + end.line;
                                (*end_pos).col = end.col;
                            }
                        }
                        (*pos).extra = 0;
                        if !end_pos.is_null() {
                            (*end_pos).extra = 0;
                        }
                        found = true;
                        first_match = false;
                        *retired::match_lines() = end.line - matchpos.line;
                        *retired::match_endcol() = end.col;
                        break;
                    }
                    line_breakcheck();
                    if *crate::value::host::got_int() {
                        break;
                    }
                    if options & 0x800 != 0
                        && ((line_number - (*pos).line) & 0x3f) == 0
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
                if matched.prog.is_null()
                    || *retired::wrapscan() == 0
                    || stop != 0
                    || aborted()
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
                if !extra.is_null() {
                    (*extra).wrapped = 1;
                }
            }
            if aborted() || break_loop {
                break;
            }
            count -= 1;
            if count <= 0 || !found {
                break;
            }
        }
        if reusable.is_null() {
            crate::regex::entry_vim_regfree(matched.prog);
        } else if !COUNT_ONLY {
            ptr::copy_nonoverlapping(&raw const local, reusable, 1);
        }
        if !found {
            if *crate::value::host::got_int() {
                search_error(SearchErrorKind::Interrupted);
            } else if options & 0x0c == 0x0c {
                let pat_ptr = retired::pattern().load(core::sync::atomic::Ordering::Relaxed);
                let pat_cstr = if pat_ptr.is_null() {
                    c""
                } else {
                    core::ffi::CStr::from_ptr(pat_ptr.cast())
                };
                search_error(SearchErrorKind::for_not_found(
                    *retired::wrapscan() != 0,
                    line_number == 0,
                    pat_cstr,
                ));
            }
            return 0;
        }
        if (*pos).line > lines() {
            (*pos).line = lines();
            (*pos).col = crate::regex::reovim_regex_line_len(buf, (*pos).line);
            if (*pos).col > 0 {
                (*pos).col -= 1;
            }
        }
        submatch + 1
    }
}
export!(reovim_searchit,searchit,(win:*mut c_void,buf:*mut c_void,pos:*mut crate::value::mbyte::Position,end_pos:*mut crate::value::mbyte::Position,dir:i32,pat:*mut u8,patlen:usize,count:i32,options:i32,pat_use:i32,extra:*mut SearchArgs)->i32);

use crate::ffi::libc_ext::strcmp;
use crate::ffi::libc_ext::strncmp;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::text_unicode::reovim_utf8proc_decompose_casefold as utf8proc_decompose_char;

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
            let mut j = if bytes[i].is_ascii_digit() { i } else { i + 1 };
            let mut val = 0i64;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                val = val
                    .wrapping_mul(10)
                    .wrapping_add(i64::from(bytes[j] - b'0'));
                j += 1;
            }
            amount = if neg { val.wrapping_neg() } else { val };
            i = j;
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
    mut pat: *mut u8,
    mut patlen: usize,
    count: i32,
    options: i32,
    extra: *mut SearchArgs,
) -> i32 {
    // SAFETY: Called on the main thread with valid `oap`, `pat[..patlen]`, and optional `SearchArgs`.
    unsafe {
        reovim_base::editor_globals::set_searchcmdlen(0);
        let mut slot = retired::pattern_slot(retired::PatternSlot::Search);
        if slot.offset.line && cpo_contains(b'o') {
            slot.offset.line = false;
            slot.offset.amount = 0;
            retired::write_pattern_slot(retired::PatternSlot::Search, slot);
        }
        let old_offset = slot.offset;
        let cursor = || {
            crate::value::window::host::curwin_live_mut()
                .expect("live curwin")
                .field_ptr(reovim_base::typed_refs::win::CURSOR)
        };
        let lines = || {
            crate::value::window::host::curbuf_live()
                .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
        };
        let mut pos = *cursor();
        if dir == 0 {
            dir = i32::from(slot.offset.dir);
        } else {
            retired::set_pattern_dir(retired::PatternSlot::Search, dir as u8);
            state::reovim_search_set_forward();
        }
        if options & 1 != 0 {
            dir = if dir == 47 { 63 } else { 47 };
        }
        let fold = crate::upcalls_features::reovim_upcall_feat_fold_has_folding;
        if dir == 47 {
            if fold(
                *retired::current_win(),
                pos.line,
                ptr::null_mut(),
                &mut pos.line,
            ) {
                pos.col = i32::MAX - 2;
            }
        } else if fold(
            *retired::current_win(),
            pos.line,
            &mut pos.line,
            ptr::null_mut(),
        ) {
            pos.col = 0;
        }
        if reovim_base::editor_globals::no_hlsearch() && options & 0x400 == 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(
                self::retired::UPD_SOME_VALID,
            );
            crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);
        }
        let mut copied = ptr::null_mut();
        let mut message = Vec::<u8>::new();
        let mut has_offset = false;
        let result = 'command: loop {
            let mut search = pat;
            let mut searchlen = patlen;
            let mut terminated = ptr::null_mut();
            let cur_search_slot = retired::pattern_slot(retired::PatternSlot::Search);
            if pat.is_null() || *pat == 0 || i32::from(*pat) == delimiter {
                if cur_search_slot.pattern.is_null() {
                    let sub_slot = retired::pattern_slot(retired::PatternSlot::Substitute);
                    if sub_slot.pattern.is_null() {
                        missing_pattern(false);
                        break 'command 0;
                    }
                    search = sub_slot.pattern;
                    searchlen = sub_slot.len;
                } else {
                    search = c"".as_ptr().cast_mut().cast();
                    searchlen = 0;
                }
            }
            if !pat.is_null() && *pat != 0 {
                let previous = copied;
                let mut p = skip_expression(
                    core::ffi::CStr::from_ptr(pat.cast()),
                    delimiter,
                    magic_set(),
                    &mut copied,
                );
                if copied != previous {
                    let len = crate::garray::string_len(copied);
                    reovim_base::editor_globals::set_searchcmdlen(
                        reovim_base::editor_globals::searchcmdlen()
                            + patlen.wrapping_sub(len) as i32,
                    );
                    pat = copied;
                    patlen = len;
                    search = copied;
                    searchlen = len;
                }
                if i32::from(*p) == delimiter {
                    searchlen = p.offset_from(pat) as usize;
                    terminated = p;
                    *p = 0;
                    p = p.add(1);
                }
                let rest = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
                let (off_line, off_end, off_amount, off_consumed) =
                    parse_search_offset(rest, options & 0x10 != 0);
                let mut updated = retired::pattern_slot(retired::PatternSlot::Search);
                updated.offset.line = off_line;
                updated.offset.end = off_end;
                updated.offset.amount = off_amount;
                retired::write_pattern_slot(retired::PatternSlot::Search, updated);
                p = p.add(off_consumed);
                let consumed = p.offset_from(pat) as usize;
                reovim_base::editor_globals::set_searchcmdlen(
                    reovim_base::editor_globals::searchcmdlen() + consumed as i32,
                );
                patlen = patlen.wrapping_sub(consumed);
                pat = p;
            }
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
                let (p, len) = if *search == 0 {
                    (cur_slot.pattern, cur_slot.len)
                } else {
                    (search, searchlen)
                };
                let size = if !short_message(b'S') || reovim_base::editor_globals::cmd_silent() {
                    let available = if external_messages() {
                        0
                    } else if *retired::message_scrolled() != 0
                        && !reovim_base::editor_globals::cmd_silent()
                    {
                        ((*retired::rows() - *retired::message_row()) * *retired::columns() - 1)
                            as usize
                    } else {
                        ((*retired::rows() - *retired::message_row() - 1) * *retired::columns()
                            + reovim_base::editor_globals::sc_col()
                            - 1) as usize
                    };
                    available.max(len + offset_len + 16 + 3)
                } else {
                    len + offset_len + 3
                };
                let silent = reovim_base::editor_globals::cmd_silent();
                let pat_slice = core::slice::from_raw_parts(p, len);
                let compose = !silent && composing_first(decode_utf8_char(pat_slice));
                message = build_search_message_buf(
                    size,
                    dir as u8,
                    pat_slice,
                    &offset[..offset_len],
                    compose,
                    silent,
                );
                if !silent {
                    command_ui(SearchCmdUiStep::BusyStart);
                    let truncated =
                        truncate_message(core::ffi::CStr::from_ptr(message.as_ptr().cast()));
                    if !truncated.is_null() {
                        let bytes = core::ffi::CStr::from_ptr(truncated.cast()).to_bytes_with_nul();
                        message = bytes.to_vec();
                        crate::allocation::xfree(truncated.cast());
                    }
                    if crate::value::window::host::curwin_live().is_some_and(|w| {
                        w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0
                            && w.read_cstr_bytes(reovim_base::typed_refs::win::RLCMD)
                                .first()
                                == Some(&b's')
                    }) {
                        let reversed = reverse(core::ffi::CStr::from_ptr(message.as_ptr().cast()));
                        let bytes = core::ffi::CStr::from_ptr(reversed.cast()).to_bytes_with_nul();
                        message = bytes.to_vec();
                        crate::allocation::xfree(reversed.cast());
                        let text_len = message.len().saturating_sub(1);
                        rotate_leading_spaces_to_end(&mut message[..text_len]);
                    }
                    command_ui(SearchCmdUiStep::DisplayAndFinish(
                        core::ffi::CStr::from_ptr(message.as_ptr().cast()),
                    ));
                }
                show_stats = !short_message(b'S');
            }
            let offset = cur_slot.offset;
            if !offset.line && offset.amount != 0 && pos.col < i32::MAX - 2 {
                let remaining = step_position_by_offset(&mut pos, offset.amount, false);
                if remaining != 0 {
                    if offset.amount > 0 {
                        pos.line = 0;
                        pos.col = i32::MAX;
                    } else {
                        pos.line = lines() + 1;
                        pos.col = 0;
                    }
                }
            }
            let chained = !pat.is_null() && *pat == b';';
            let flags = i32::from(cur_slot.offset.end) * 0x40
                + (options
                    & (0x400 | 0x800 | 0x20 | 0x0c | 0x100 | if chained { 0 } else { 0x80 }));
            let matched = searchit(
                *retired::current_win(),
                *retired::current_buf(),
                &mut pos,
                ptr::null_mut(),
                if dir == 47 { 1 } else { -1 },
                search,
                searchlen,
                count,
                flags,
                2,
                extra,
            );
            if !terminated.is_null() {
                *terminated = delimiter as u8;
            }
            let wrapped = !short_message(b's') && !extra.is_null() && (*extra).wrapped != 0;
            if matched == 0 {
                break 'command 0;
            }
            if cur_slot.offset.end && !oap.is_null() {
                *oap.cast::<u8>().add(SEARCHHOST_OP_INCLUSIVE).cast::<bool>() = true;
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
                let cursor = cursor();
                let recompute = count != 1
                    || has_offset
                    || (*retired::fold_flags() & FOLD_SEARCH == 0
                        && fold(
                            *retired::current_win(),
                            (*cursor).line,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        ));
                cmdline_search_stat(
                    dir,
                    &mut pos,
                    &mut *cursor,
                    wrapped,
                    &mut message,
                    recompute,
                    *retired::max_search_count() as i32,
                    40,
                );
            }
            if options & 0x10 == 0 || !chained {
                if options & 0x200 != 0 {
                    previous_mark();
                }
                *cursor() = pos;
                crate::value::window::host::curwin_live_mut()
                    .expect("live curwin")
                    .write(reovim_base::typed_refs::win::SET_CURSWANT, 1);
                break 'command result;
            }
            pat = pat.add(1);
            dir = i32::from(*pat);
            delimiter = dir;
            if dir != 63 && dir != 47 {
                search_error(SearchErrorKind::ExpectedSlashOrQuestion);
                break 'command 0;
            }
            pat = pat.add(1);
            patlen = patlen.wrapping_sub(1);
        };
        if options & 0x400 != 0 || *retired::cmd_flags() & 0x1000 != 0 {
            let mut updated = retired::pattern_slot(retired::PatternSlot::Search);
            updated.offset = old_offset;
            retired::write_pattern_slot(retired::PatternSlot::Search, updated);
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

// C UI and breakcheck services may set the borrowed interrupt flag.
#[allow(clippy::while_immutable_condition)]
unsafe fn findmatchlimit(
    oap: *mut c_void,
    mut init: i32,
    flags: i32,
    maxtravel: i64,
) -> *mut crate::value::mbyte::Position {
    use crate::value::mbyte::Position;
    // SAFETY: Called on the main thread with valid current buffer, window, and optional `oap`.
    unsafe {
        let cursor = || {
            crate::value::window::host::curwin_live_mut()
                .expect("live curwin")
                .field_ptr(reovim_base::typed_refs::win::CURSOR)
        };
        let lines = || {
            crate::value::window::host::curbuf_live()
                .map_or(0, |b| b.read(reovim_base::typed_refs::buf::LINES))
        };
        let line =
            |number| crate::storage::memline::native::ml_get_buf(*retired::current_buf(), number);
        let length = |number| crate::regex::reovim_regex_line_len(*retired::current_buf(), number);
        let mut pos = *cursor();
        pos.extra = 0;
        let mut text = line(pos.line);
        let mut line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let compatible = cpo_contains(b'%');
        let ignore_backslash = cpo_contains(b'M');
        let dir = if flags & 1 != 0 {
            -1
        } else if flags & 2 != 0 {
            1
        } else {
            0
        };
        let mut find = 0;
        let mut count = 0;
        let mut backward = false;
        let mut raw = false;
        let mut hash_dir = 0;
        let mut comment_dir = 0;
        let mut ignore_comment_end = false;
        let mut escaped = 0;
        let mut traveled = 0i32;
        let mut comment_col = i32::MAX;
        let mut lisp_comment = false;
        let lisp = crate::value::window::host::curbuf_live()
            .is_some_and(|b| b.read(reovim_base::typed_refs::buf::LISP) != 0);
        let found = 'find: {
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
                    break 'find false;
                }
            } else {
                if init == 35 {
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
                                break 'find false;
                            }
                        } else if !ignore_backslash {
                            let mut col = pos.col;
                            let mut n = 0;
                            let text_cstr = core::ffi::CStr::from_ptr(text.cast());
                            while check_prevcol(text_cstr, col, 92, Some(&mut col)) {
                                n += 1;
                            }
                            escaped = n & 1;
                        }
                    }
                }
                if hash_dir != 0 {
                    if !oap.is_null() {
                        *oap.cast::<u8>().add(SEARCHHOST_OP_MOTION).cast::<i32>() = 1;
                    }
                    if init != 35 {
                        match parse_preproc_directive(line_bytes) {
                            Some((
                                _,
                                Some(PreprocDirective::If | PreprocDirective::ElseOrElif),
                            )) => {
                                hash_dir = 1;
                            }
                            Some((_, Some(PreprocDirective::Endif))) => {
                                hash_dir = -1;
                            }
                            _ => break 'find false,
                        }
                    }
                    pos.col = 0;
                    while !*crate::value::host::got_int() {
                        if (hash_dir > 0 && pos.line == lines()) || (hash_dir <= 0 && pos.line == 1)
                        {
                            break;
                        }
                        pos.line += hash_dir;
                        text = line(pos.line);
                        line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                        line_breakcheck();
                        let Some((hash_col, directive)) = parse_preproc_directive(line_bytes)
                        else {
                            continue;
                        };
                        pos.col = hash_col as i32;
                        if hash_dir > 0 {
                            match directive {
                                Some(PreprocDirective::If) => count += 1,
                                Some(PreprocDirective::ElseOrElif | PreprocDirective::Endif)
                                    if count == 0 =>
                                {
                                    break 'find true;
                                }
                                Some(PreprocDirective::Endif) => count -= 1,
                                _ => {}
                            }
                        } else {
                            match directive {
                                Some(PreprocDirective::If) if count == 0 => break 'find true,
                                Some(PreprocDirective::If) => count -= 1,
                                Some(PreprocDirective::ElseOrElif) if init == 35 && count == 0 => {
                                    break 'find true;
                                }
                                Some(PreprocDirective::Endif) => count += 1,
                                _ => {}
                            }
                        }
                    }
                    break 'find false;
                }
            }
            if crate::value::window::host::curwin_live()
                .is_some_and(|w| w.read(reovim_base::typed_refs::win::RIGHTLEFT) != 0)
                && (0..128).contains(&init)
                && b"()[]{}<>".contains(&(init as u8))
            {
                backward = !backward;
            }
            let mut quotes = -1;
            let mut start_in_quotes = -1;
            let mut in_quote = false;
            let mut match_pos = Position {
                line: 0,
                col: 0,
                extra: 0,
            };
            if (backward && comment_dir != 0) || lisp {
                comment_col = check_linecomment(text);
            }
            if lisp && comment_col != i32::MAX && pos.col > comment_col {
                lisp_comment = true;
            }
            while !*crate::value::host::got_int() {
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
                        text = line(pos.line);
                        line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                        pos.col = length(pos.line);
                        quotes = -1;
                        line_breakcheck();
                        if comment_dir != 0 || lisp {
                            comment_col = check_linecomment(text);
                        }
                        if lisp && comment_col != i32::MAX {
                            pos.col = comment_col;
                        }
                    } else {
                        pos.col -= 1;
                        pos.col -= crate::value::mbyte::reovim_utf_head_off(
                            text,
                            text.offset(pos.col as isize),
                        );
                    }
                } else {
                    if line_bytes.get(pos.col.max(0) as usize).is_none()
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
                        text = line(pos.line);
                        line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                        pos.col = 0;
                        quotes = -1;
                        line_breakcheck();
                        if lisp {
                            comment_col = check_linecomment(text);
                        }
                    } else {
                        let col = (pos.col.max(0) as usize).min(line_bytes.len());
                        pos.col += cluster_len(&line_bytes[col..]) as i32;
                    }
                }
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
                                let end = if count > 0 {
                                    &mut match_pos as *mut Position
                                } else {
                                    cursor()
                                };
                                if !find_rawstring_end(
                                    core::ffi::CStr::from_ptr(text.cast()),
                                    &pos,
                                    &*end,
                                ) {
                                    count += 1;
                                    match_pos = pos;
                                    match_pos.col -= 1;
                                }
                                text = line(pos.line);
                                line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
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
                        if pos.line > 1 {
                            let previous = line(pos.line - 1);
                            let prev_bytes = core::ffi::CStr::from_ptr(previous.cast()).to_bytes();
                            if prev_bytes.last() == Some(&b'\\') {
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
                            text = line(pos.line);
                            line_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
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
                let text_cstr = core::ffi::CStr::from_ptr(text.cast());
                if reovim_base::typed_refs::LiveBuffer::from_raw(*retired::current_buf())
                    .is_some_and(|b| b.read(reovim_base::typed_refs::buf::LISP) != 0)
                    && (0..128).contains(&c)
                    && b"(){}[]".contains(&(c as u8))
                    && pos.col > 1
                    && check_prevcol(text_cstr, pos.col, 92, None)
                    && check_prevcol(text_cstr, pos.col - 1, 35, None)
                {
                    continue;
                }
                if (!in_quote || start_in_quotes == 1) && (c == init || c == find) {
                    let mut n = 0;
                    if !ignore_backslash {
                        let mut col = pos.col;
                        while check_prevcol(text_cstr, col, 92, Some(&mut col)) {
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
        };
        *retired::match_position() = pos;
        if found {
            retired::match_position()
        } else {
            ptr::null_mut()
        }
    }
}
export!(reovim_findmatchlimit,findmatchlimit,(oap:*mut c_void,init:i32,flags:i32,maxtravel:i64)->*mut crate::value::mbyte::Position);
unsafe fn f_setcharsearch(args: *mut crate::value::Value) {
    // SAFETY: Caller passes a valid `typval_T` argument array on the main thread.
    unsafe {
        if (crate::value::typval_retired::reovim_value_check_arg)(args, 0, 5) == 0 {
            return;
        }
        let dict = (*args).data.dict;
        if dict.is_null() {
            return;
        }
        let mut number_buffer = [0u8; 65];
        let text = crate::value::reovim_tv_dict_get_string(
            dict,
            c"char".as_ptr().cast(),
            false,
            number_buffer.as_mut_ptr(),
        );
        if !text.is_null() {
            let code = crate::utf8::reovim_utf_ptr2char(text);
            set_last_csearch(
                code,
                text,
                crate::grapheme::reovim_utfc_ptr2len(
                    text,
                    crate::value::mbyte::retired::utf_composinglike,
                ),
            );
        }
        for (key, until) in [(c"forward", false), (c"until", true)] {
            let item = crate::value::reovim_tv_dict_find(dict, key.as_ptr().cast(), -1);
            if !item.is_null() {
                let mut error = false;
                let enabled =
                    crate::value::reovim_tv_get_number_chk(&(*item).value, &mut error) != 0;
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
}
export!(reovim_f_setcharsearch,f_setcharsearch,(args:*mut crate::value::Value)->());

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

use crate::xmalloc_u8 as alloc_u8;

use reovim_storage::filesystem_buffered::errno_ptr;

use crate::message::reovim_iemsg as error;
use crate::os_time::reovim_os_time as time;
use crate::value::mbyte::reovim_mb_isupper as upper;
#[inline]
fn magic(pat: &core::ffi::CStr) -> i32 {
    // SAFETY: `pat` is a valid NUL-terminated regex pattern on the main thread.
    unsafe {
        let mut m = 3i32;
        crate::regex::reovim_skip_regexp_ex(
            pat.as_ptr().cast_mut().cast(),
            0,
            i32::from(magic_set()),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut m,
        );
        m
    }
}
pub use crate::options::reovim_magic_isset as magic_set;
#[inline]
pub unsafe fn history(pat: *mut u8, len: usize) {
    // SAFETY: Caller passes `pat` readable for `len` bytes on the main thread.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_add(1, pat, len, true, 0) }
}
#[inline]
fn missing_pattern(subst: bool) {
    // SAFETY: Called on the main thread with static NUL-terminated error strings.
    unsafe {
        (crate::value::typval_retired::reovim_value_message)(
            if subst {
                c"E33: No previous substitute regular expression"
            } else {
                c"E35: No previous regular expression"
            }
            .as_ptr()
            .cast(),
        );
    }
}
#[inline]
fn reverse(text: &core::ffi::CStr) -> *mut u8 {
    // SAFETY: `text` is a valid NUL-terminated UTF-8 string on the main thread.
    unsafe {
        crate::text_unicode::reovim_text_reverse_clusters(
            text.as_ptr().cast_mut().cast(),
            utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
            alloc_u8,
        )
    }
}
#[inline]
fn wrap_warning(top: bool) {
    // SAFETY: Called on the main thread with static NUL-terminated warning strings.
    unsafe {
        if !short_message(b's') {
            let text = crate::value::typval_retired::reovim_value_translate(
                if top {
                    c"search hit TOP, continuing at BOTTOM"
                } else {
                    c"search hit BOTTOM, continuing at TOP"
                }
                .as_ptr()
                .cast(),
            );
            crate::message::reovim_give_warning(text, true, false);
        }
    }
}
#[inline]
fn compare(ic: bool, a: &core::ffi::CStr, b: &core::ffi::CStr) -> i32 {
    // SAFETY: `a` and `b` are valid NUL-terminated C strings.
    unsafe {
        crate::value::mbyte::reovim_mb_strcmp_ic(
            ic,
            a.as_ptr().cast(),
            b.as_ptr().cast(),
            1 << 10,
            utf8proc_decompose_char,
            strcmp,
        )
    }
}
#[inline]
unsafe fn compare_prefix(ic: bool, a: *const u8, b: *const u8, len: usize) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated strings `a` and `b` readable up to `len` bytes.
    unsafe {
        if ic {
            crate::text_unicode::reovim_text_utf_compare(
                a,
                b,
                len,
                len,
                1 << 10,
                utf8proc_decompose_char,
            )
        } else {
            strncmp(a.cast(), b.cast(), len)
        }
    }
}
#[inline]
fn find_match() -> *mut crate::value::mbyte::Position {
    // SAFETY: Called on the editor main thread with valid current buffer and window state.
    unsafe { findmatchlimit(ptr::null_mut(), 0, 0, 0) }
}
#[inline]
fn beep_match() {
    // SAFETY: Called on the editor main thread with initialized UI state.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(0x2000) }
}
use crate::os_time::reovim_os_delay as delay;
use crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail as char_available;
use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as cursor_shape;
use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
fn move_position(pos: &mut crate::value::mbyte::Position, forward: bool, skipnul: bool) {
    // SAFETY: `pos` is a valid mutable `Position` reference on the main thread.
    unsafe {
        if forward {
            if skipnul {
                crate::storage::memline::reovim_ml_increment_skip(pos);
            } else {
                crate::storage::memline::reovim_ml_increment(pos);
            }
        } else if skipnul {
            crate::storage::memline::reovim_ml_decrement_skip(pos);
        } else {
            crate::storage::memline::reovim_ml_decrement(pos);
        }
    }
}
use crate::upcalls_features::reovim_upcall_feat_fold_open_cursor as fold_open;
#[inline]
fn start_select() {
    // SAFETY: Called on the editor main thread to start select mode if configured.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_nm_may_start_select(i32::from(b'c')) }
}
#[inline]
fn show_count(s: &core::ffi::CStr) {
    // SAFETY: `s` is a valid NUL-terminated count string on the main thread.
    unsafe {
        reovim_base::editor_globals::set_msg_ext_overwrite(true);
        crate::message::reovim_msg_ext_set_kind(c"search_count".as_ptr().cast());
        crate::message::reovim_give_warning(s.as_ptr().cast_mut().cast(), false, false);
    }
}
#[inline]
fn check_count_args(args: &crate::value::Value) -> bool {
    // SAFETY: `args` is a valid `typval_T` argument reference on the main thread.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(
            core::ptr::from_ref(args).cast_mut(),
            0,
        ) != 0
    }
}
#[inline]
fn invalid_count_pos(arg: &core::ffi::CStr) {
    // SAFETY: `arg` is a valid NUL-terminated argument string on the main thread.
    unsafe {
        (crate::value::typval_retired::reovim_value_string_error)(
            c"E475: Invalid argument: %s".as_ptr().cast(),
            arg.as_ptr().cast(),
        )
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
    // SAFETY: `buf` is a NUL-terminated 64-byte stack buffer passed to main-thread message APIs.
    unsafe {
        let mut buf = [0u8; 64];
        format_i32_padded(&mut buf, count, 3, b": ");
        crate::message::reovim_msg_puts(buf.as_ptr());
        format_i32_padded(&mut buf, lnum, 4, b"");
        crate::message::reovim_msg_puts_hl(buf.as_ptr(), 12, false);
        crate::message::reovim_msg_puts(c" ".as_ptr().cast());
    }
}
#[inline]
fn print_line(line: &core::ffi::CStr) {
    // SAFETY: `line` is a valid NUL-terminated line reference on the main thread.
    unsafe { crate::message::reovim_msg_prt_line(line.as_ptr().cast(), false) }
}
#[inline]
unsafe fn read_path_line(line: *mut u8, fp: *mut c_void) -> bool {
    // SAFETY: Caller passes a 512-byte writable `line` buffer and a valid open `FILE*` `fp`.
    unsafe { crate::fileio::stdio::reovim_fileio_fgets(line, 512, fp, errno_ptr(), 4) }
}
#[inline]
fn short_message(flag: u8) -> bool {
    // SAFETY: Called on the editor main thread where `'shortmess'` is initialized.
    unsafe { crate::options::reovim_shortmess(i32::from(flag)) }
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

/// Typed command-line UI steps for interactive search display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchCmdUiStep<'a> {
    Start,
    BusyStart,
    DisplayAndFinish(&'a core::ffi::CStr),
}

#[inline]
pub(super) fn search_error(kind: SearchErrorKind<'_>) {
    let msg = kind.message_cstr().as_ptr().cast();
    // SAFETY: Runs on the editor main thread; all pattern payloads in `SearchErrorKind` are valid `&CStr`.
    unsafe {
        match kind {
            SearchErrorKind::InvalidString(pattern)
            | SearchErrorKind::PatternNotFound(pattern)
            | SearchErrorKind::HitTop(pattern)
            | SearchErrorKind::HitBottom(pattern) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    msg,
                    pattern.as_ptr().cast(),
                );
            }
            SearchErrorKind::Interrupted | SearchErrorKind::ExpectedSlashOrQuestion => {
                (crate::value::typval_retired::reovim_value_message)(msg);
            }
        }
    }
}
use crate::message::reovim_messaging as messaging;
use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
use crate::upcalls_l6_ui::ui_has_messages as external_messages;
#[inline]
fn command_ui(step: SearchCmdUiStep<'_>) {
    // SAFETY: Runs on the editor main thread; `text` is a valid `&CStr` for `DisplayAndFinish`.
    unsafe {
        match step {
            SearchCmdUiStep::Start => {
                crate::message::reovim_msg_start();
                crate::message::reovim_msg_ext_set_kind(c"search_cmd".as_ptr().cast());
            }
            SearchCmdUiStep::BusyStart => crate::upcalls_l6_ui::reovim_upcall_l6u_busy_start(),
            SearchCmdUiStep::DisplayAndFinish(text) => {
                crate::message::reovim_msg_outtrans(text.as_ptr().cast(), 0, false);
                crate::message::reovim_msg_clr_eos();
                crate::message::reovim_msg_check();
                crate::upcalls_features::reovim_upcall_feat_cmp_gotocmdline(false);
                crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
                crate::upcalls_l6_ui::reovim_upcall_l6u_busy_stop();
                *crate::message::host::nowait() = true;
            }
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
fn truncate_message(text: &core::ffi::CStr) -> *mut u8 {
    // SAFETY: `text` is a valid NUL-terminated CStr on the main thread.
    unsafe { crate::message::reovim_msg_strtrunc(text.as_ptr().cast_mut().cast(), 1) }
}
#[inline]
fn skip_expression(pat: &core::ffi::CStr, delim: i32, magic: bool, copy: &mut *mut u8) -> *mut u8 {
    // SAFETY: `pat` is a valid NUL-terminated CStr and `copy` is a valid writable out-reference.
    unsafe {
        crate::regex::reovim_skip_regexp_ex(
            pat.as_ptr().cast_mut().cast(),
            delim,
            i32::from(magic),
            copy,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
#[inline]
fn walk_position(pos: &mut crate::value::mbyte::Position, forward: bool) -> i32 {
    // SAFETY: `pos` is a valid mutable `Position` reference on the main thread.
    unsafe {
        if forward {
            crate::storage::memline::reovim_ml_increment_skip(pos)
        } else {
            crate::storage::memline::reovim_ml_decrement_skip(pos)
        }
    }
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
        use super::find_linecomment_offset;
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
    fn check_prevcol_and_find_char_in_line_handle_ascii_and_utf8() {
        use super::{CharSearchQuery, check_prevcol, find_char_in_line};

        let mut prev = -1;
        assert!(check_prevcol(c"abc", 2, i32::from(b'b'), Some(&mut prev)));
        assert_eq!(prev, 1);
        assert!(!check_prevcol(c"abc", 0, i32::from(b'a'), None));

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
                    target_byte: i32::from(b'a'),
                    target_cluster: &[],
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
                    target_byte: i32::from(b'a'),
                    target_cluster: &[],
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
                    target_byte: i32::from(b'a'),
                    target_cluster: &[],
                }
            ),
            None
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
                    target_byte: 0,
                    target_cluster: han,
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
                    target_byte: 0,
                    target_cluster: han,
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
                    target_byte: 0,
                    target_cluster: han,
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
                    target_byte: 0,
                    target_cluster: han,
                }
            ),
            Some(8)
        );
    }
}
