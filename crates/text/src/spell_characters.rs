//! Word characters, capitalization and spelling copies retain dictionary case tables.
use crate::upcalls::{
    reovim_upcall_l3_mb_islower as mb_islower, reovim_upcall_l3_mb_isupper as mb_isupper,
    reovim_upcall_l3_mb_toupper as mb_toupper, reovim_upcall_l3_text_fname as text_fname,
};
use core::ffi::{CStr, c_void};
use reovim_base::SyncCell;
use reovim_base::text::{copy_option_part_bytes, is_valid_option_name, skip_to_option_part_offset};
use reovim_base::unicode::utf_class_with_chartab as utf_class;
use reovim_base::upcalls::reovim_upcall_l0_semsg_bytes;
use reovim_base::{
    garray::GArray, grapheme, render, text_unicode, unicode, utf8, utf8proc,
};

const MAXWLEN: usize = 254;

#[allow(non_upper_case_globals)]
pub static spelltab: SyncCell<Table> = SyncCell::new(Table {
    word: [false; 256],
    upper: [false; 256],
    fold: [0; 256],
    capitals: [0; 256],
});

#[allow(non_upper_case_globals)]
pub static did_set_spelltab: SyncCell<bool> = SyncCell::new(false);

pub const OFF_W_S: usize = 16;
pub const OFF_W_P_SPELL: usize = 1036;
pub const OFF_B_P_SPL: usize = 1104;
pub const OFF_B_LANGP: usize = 792;
pub const OFF_B_SPELL_ISMW: usize = 816;
pub const OFF_B_SPELL_ISMW_MB: usize = 1072;
pub const OFF_B_CJK: usize = 1124;
pub const OFF_B_CHARTAB: usize = 5592;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table {
    pub word: [bool; 256],
    pub upper: [bool; 256],
    pub fold: [u8; 256],
    pub capitals: [u8; 256],
}

impl Table {
    /// Reset ASCII word/case/fold/capital entries to Neovim's default spell table.
    pub fn clear(&mut self) {
        self.word.fill(false);
        self.upper.fill(false);
        for i in 0..256 {
            self.fold[i] = i as u8;
            self.capitals[i] = i as u8;
        }
        self.word[48..=57].fill(true);
        for i in 65..=90 {
            self.word[i] = true;
            self.upper[i] = true;
            self.fold[i] = (i + 32) as u8;
        }
        for i in 97..=122 {
            self.word[i] = true;
            self.capitals[i] = (i - 32) as u8;
        }
    }
}

use crate::spell_dictionary::field;

#[inline]
pub(crate) fn cstr_slice(buf: &[u8]) -> &[u8] {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..len]
}

#[inline]
pub(crate) fn arabic_shaping() -> bool {
    // SAFETY: Global option slots 25 (`p_arshape`) and 26 (`p_tbidi`) are initialized `i32`s.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
            && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0
    }
}

#[inline]
pub(crate) fn cluster_len_spell(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    if first < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return 1;
    }
    grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .max(1)
}

#[inline]
fn decode_first_char(bytes: &[u8]) -> (usize, i32) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    if first < 128 {
        (1, i32::from(first))
    } else {
        utf8::decode_with_length_slice(bytes)
    }
}

pub(crate) fn syntax(w: *const c_void) -> *mut c_void {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe { *field(w, OFF_W_S) }
}

pub fn upper(c: i32) -> bool {
    if c >= 128 {
        // SAFETY: `mb_isupper` accepts any non-ASCII codepoint on the main thread.
        unsafe { mb_isupper(c) }
    } else if let Ok(idx) = usize::try_from(c) {
        // SAFETY: `spelltab` is initialized on the main thread and `idx < 128`.
        unsafe { (*spelltab.get()).upper[idx] }
    } else {
        false
    }
}

#[inline]
fn fold_non_ascii(c: i32) -> i32 {
    text_unicode::fold_with(c, |ch| {
        let mut out = 0i32;
        (utf8proc::casefold_into(ch, core::slice::from_mut(&mut out)) == 1).then_some(out)
    })
}

fn fold(c: i32) -> i32 {
    if c >= 128 {
        fold_non_ascii(c)
    } else if let Ok(idx) = usize::try_from(c) {
        // SAFETY: `spelltab` is initialized on the main thread and `idx < 128`.
        unsafe { (*spelltab.get()).fold[idx].into() }
    } else {
        c
    }
}

pub fn capital(c: i32) -> i32 {
    if c >= 128 {
        // SAFETY: `mb_toupper` accepts any non-ASCII codepoint on the main thread.
        unsafe { mb_toupper(c) }
    } else if let Ok(idx) = usize::try_from(c) {
        // SAFETY: `spelltab` is initialized on the main thread and `idx < 128`.
        unsafe { (*spelltab.get()).capitals[idx].into() }
    } else {
        c
    }
}

/// Classify a codepoint for camelCase splitting: `2` = ASCII digit, `1` = uppercase, `0` = other.
pub fn character_type_with(c: i32, is_upper: impl FnOnce(i32) -> bool) -> i32 {
    if (48..=57).contains(&c) {
        2
    } else if is_upper(c) {
        1
    } else {
        0
    }
}

/// Decide whether a Unicode character class counts as a spell word character.
pub fn word_class_for(class: i32, cjk: bool) -> bool {
    if cjk {
        class == 2 || class == 0x2800
    } else {
        class >= 2 && class != 0x2070 && class != 0x2080 && class != 3
    }
}

pub fn class(c: i32) -> i32 {
    // SAFETY: `curbuf_ptr` points to the active buffer with a valid `OFF_B_CHARTAB`.
    unsafe {
        utf_class(
            c,
            field(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(21)
                    .cast::<*mut core::ffi::c_void>(),
                OFF_B_CHARTAB,
            ),
        )
    }
}

/// Safe main-thread check for whether codepoint `c` is a non-midword spell word character
/// in the current window.
pub(crate) fn is_word_char_curwin(c: i32) -> bool {
    // SAFETY: Main-thread read of current window's `OFF_B_CJK` and initialized `spelltab`.
    let (table, cjk) = unsafe {
        let curwin =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>();
        (
            &*spelltab.get(),
            *field::<i32>(syntax(curwin), OFF_B_CJK) != 0,
        )
    };
    is_word_codepoint(c, table, cjk, class)
}

struct WindowWordTable<'a> {
    table: &'a Table,
    mid_ascii: &'a [bool; 256],
    mid_mb: Option<&'a [u8]>,
    cjk: bool,
    arabic: bool,
}

impl<'a> WindowWordTable<'a> {
    /// # Safety
    /// `w` must be a live window pointer on the main thread, and the returned
    /// borrows must not outlive the current main-thread call.
    unsafe fn from_window(w: *const c_void) -> Self {
        // SAFETY: Caller guarantees `w` is a live window pointer on the main thread.
        unsafe {
            let s = syntax(w);
            let m = *field::<*const u8>(s, OFF_B_SPELL_ISMW_MB);
            Self {
                table: &*spelltab.get(),
                mid_ascii: &*field::<[bool; 256]>(s, OFF_B_SPELL_ISMW),
                mid_mb: (!m.is_null()).then(|| CStr::from_ptr(m.cast()).to_bytes()),
                cjk: *field::<i32>(s, OFF_B_CJK) != 0,
                arabic: arabic_shaping(),
            }
        }
    }

    fn with_curwin<R>(f: impl FnOnce(&WindowWordTable<'_>) -> R) -> R {
        // SAFETY: `curwin` and `spelltab` are initialized on the main thread.
        let wt = unsafe {
            let curwin = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                .cast::<*mut core::ffi::c_void>();
            WindowWordTable::from_window(curwin)
        };
        f(&wt)
    }

    fn is_word(&self, bytes: &[u8]) -> bool {
        is_word_slice(
            bytes,
            self.table,
            self.mid_ascii,
            self.mid_mb,
            self.cjk,
            self.arabic,
            class,
        )
    }

    fn is_word_wide(&self, slice: &[i32]) -> bool {
        let Some(&first) = slice.first() else {
            return false;
        };
        let next = if is_midword_codepoint(first, self.mid_ascii, self.mid_mb) {
            slice.get(1).copied().unwrap_or(0)
        } else {
            first
        };
        is_word_codepoint(next, self.table, self.cjk, class)
    }
}

/// Safe main-thread wide-character word check using the current window.
pub(crate) fn is_word_wide_curwin(slice: &[i32]) -> bool {
    WindowWordTable::with_curwin(|wt| wt.is_word_wide(slice))
}

/// Safe main-thread casefold of `input` into NUL-terminated `out` using the current window.
pub(crate) fn casefold_curwin(input: &[u8], out: &mut [u8]) -> i32 {
    if out.is_empty() {
        return 0;
    }
    WindowWordTable::with_curwin(|wt| {
        let ok = casefold_bytes(input, out, wt.table, fold_non_ascii, |rest| {
            wt.is_word(rest)
        });
        i32::from(ok)
    })
}

/// Safe main-thread capitalization classification (`WF_ALLCAP`/`WF_ONECAP`/`WF_KEEPCAP`) of `bytes`.
pub(crate) fn caps_slice(bytes: &[u8]) -> i32 {
    caps_bytes(
        bytes,
        arabic_shaping(),
        |rest| is_word_char_curwin(decode_first_char(rest).1),
        upper,
    )
}

/// Safe main-thread all-caps conversion of `src` into NUL-terminated `out`.
pub(crate) fn allcap_slice(src: &[u8], out: &mut [u8]) {
    // SAFETY: `spelltab` is initialized on the main thread.
    let table = unsafe { &*spelltab.get() };
    all_cap_bytes(src, out, table, capital);
}

/// Safe main-thread case formatting of `src` into NUL-terminated `out` according to `flags`.
pub(crate) fn make_case_slice(src: &[u8], out: &mut [u8], flags: i32) {
    if out.is_empty() {
        return;
    }
    if flags & 4 != 0 {
        allcap_slice(src, out);
    } else if flags & 2 != 0 {
        one_cap_bytes(src, out, capital);
    } else {
        let copy_len = src.len().min(out.len() - 1);
        out[..copy_len].copy_from_slice(&src[..copy_len]);
        out[copy_len] = 0;
    }
}

fn is_word_codepoint(
    c: i32,
    table: &Table,
    cjk: bool,
    char_class: impl FnOnce(i32) -> i32,
) -> bool {
    if c > 255 {
        word_class_for(char_class(c), cjk)
    } else if c >= 0 {
        table.word[c as usize]
    } else {
        false
    }
}

fn is_midword_codepoint(c: i32, mid_ascii: &[bool; 256], mid_mb: Option<&[u8]>) -> bool {
    if (0..256).contains(&c) {
        mid_ascii[c as usize]
    } else {
        mid_mb.is_some_and(|mb| utf8_contains_codepoint(mb, c))
    }
}

fn is_word_slice(
    bytes: &[u8],
    table: &Table,
    mid_ascii: &[bool; 256],
    mid_mb: Option<&[u8]>,
    cjk: bool,
    arabic: bool,
    char_class: impl FnOnce(i32) -> i32,
) -> bool {
    let Some(&first) = bytes.first() else {
        return false;
    };
    if first.is_ascii() && !mid_ascii[first as usize] {
        return table.word[first as usize];
    }
    let decoded = render::decode_bounded_slice(bytes).unwrap_or((1, i32::from(first)));
    let step = if first == 0 {
        0
    } else {
        cluster_len_spell(bytes, arabic)
    };
    let next_slice = if step == 1 {
        if mid_ascii[first as usize] {
            &bytes[1..]
        } else {
            bytes
        }
    } else if is_midword_codepoint(decoded.1, mid_ascii, mid_mb) {
        &bytes[step..]
    } else {
        bytes
    };
    let c = if next_slice.len() == bytes.len() {
        decoded.1
    } else {
        decode_first_char(next_slice).1
    };
    is_word_codepoint(c, table, cjk, char_class)
}

/// Find the byte offset where a camelCase word ends, and whether a camelCase split occurred.
pub fn camel_split_offset(
    word: &[u8],
    arabic: bool,
    mut is_word_at: impl FnMut(&[u8]) -> bool,
    mut is_upper: impl FnMut(i32) -> bool,
) -> (usize, bool) {
    if word.is_empty() {
        return (0, false);
    }
    let (_, c) = decode_first_char(word);
    let mut prev_pos = 0usize;
    let mut pos = cluster_len_spell(word, arabic);
    let mut previous = -1;
    let mut last = character_type_with(c, &mut is_upper);
    while pos < word.len() && is_word_at(&word[pos..]) {
        let (_, cur_ch) = decode_first_char(&word[pos..]);
        let current = character_type_with(cur_ch, &mut is_upper);
        if previous == 1 && last == 1 && current == 0 {
            return (prev_pos, true);
        } else if (current == 1 && last == 0) || (current != last && (current == 2 || last == 2)) {
            return (pos, true);
        }
        previous = last;
        last = current;
        prev_pos = pos;
        pos += cluster_len_spell(&word[pos..], arabic);
    }
    (pos, false)
}

pub fn valid_case(word: i32, tree: i32) -> bool {
    (word == 4 && tree & 0x40 == 0) || (tree & (4 | 0x80) == 0 && (tree & 2 == 0 || word & 2 != 0))
}

pub unsafe extern "C-unwind" fn no_spell_error() {
    let msg = b"E756: Spell checking is not possible";
    // SAFETY: `msg` is a valid static byte slice for the duration of the upcall.
    unsafe {
        reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
    }
}

/// Skip comment/whitespace prefix on `line` and write indented copy into NUL-terminated `buf`.
pub fn cat_line_bytes(buf: &mut [u8], line: &[u8]) {
    let skipped = line
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t' | b'*' | b'#' | b'/' | b'"'))
        .count();
    let rest = &line[skipped..];
    if rest.is_empty() {
        return;
    }
    let n = skipped + 1;
    if n + 1 < buf.len() {
        buf[..n].fill(b' ');
        let max_copy = buf.len() - n - 1;
        let copy_len = rest.len().min(max_copy);
        buf[n..n + copy_len].copy_from_slice(&rest[..copy_len]);
        buf[n + copy_len] = 0;
    }
}

/// Decide whether `'encoding'` can be used directly for spell files (`None` means fall back to `"latin1"`).
pub fn select_encoding_name(enc: &[u8]) -> Option<&[u8]> {
    if enc.len() < 60 && enc != b"iso-8859-15" {
        Some(enc)
    } else {
        None
    }
}

/// Pure Safe Rust check for whether a non-NUL ASCII/byte code `n` occurs in `bytes`.
pub fn byte_in_cstr_bytes(bytes: &[u8], n: i32) -> bool {
    u8::try_from(n)
        .ok()
        .is_some_and(|b| b != 0 && bytes.contains(&b))
}

/// Casefold `input` into NUL-terminated `out`, applying Greek final-sigma (`ς`) rules.
pub fn casefold_bytes(
    input: &[u8],
    out: &mut [u8],
    table: &Table,
    mut fold_non_ascii: impl FnMut(i32) -> i32,
    mut is_word_at: impl FnMut(&[u8]) -> bool,
) -> bool {
    if out.is_empty() {
        return false;
    }
    if input.len() >= out.len() {
        out[0] = 0;
        return false;
    }
    let mut out_pos = 0usize;
    let mut rest = input;
    while !rest.is_empty() {
        if out_pos + 21 > out.len() {
            out[out_pos] = 0;
            return false;
        }
        let first = rest[0];
        if first != 0 && first.is_ascii() {
            let folded = table.fold[first as usize];
            if folded.is_ascii() {
                out[out_pos] = folded;
                out_pos += 1;
                rest = &rest[1..];
                continue;
            }
        }
        let (step, mut c) = decode_first_char(rest);
        rest = &rest[step.max(1)..];
        if c == 0x03a3 || c == 0x03c2 {
            c = if rest.is_empty() || !is_word_at(rest) {
                0x03c2
            } else {
                0x03c3
            };
        } else if c >= 128 {
            c = fold_non_ascii(c);
        } else if c >= 0 {
            c = i32::from(table.fold[c as usize]);
        }
        out_pos += unicode::char2bytes_slice(c, &mut out[out_pos..]);
    }
    out[out_pos] = 0;
    true
}

/// Classify capitalization flags of `word`: `0` (lower), `2` (onecap), `4` (allcap), `0x80` (mixed).
pub fn caps_bytes(
    word: &[u8],
    arabic: bool,
    mut is_word_at: impl FnMut(&[u8]) -> bool,
    mut is_upper: impl FnMut(i32) -> bool,
) -> i32 {
    let mut rest = word;
    while !rest.is_empty() && !is_word_at(rest) {
        let step = cluster_len_spell(rest, arabic);
        rest = &rest[step..];
    }
    if rest.is_empty() {
        return 0;
    }
    let (_, c) = decode_first_char(rest);
    let step = cluster_len_spell(rest, arabic);
    rest = &rest[step..];
    let first = is_upper(c);
    let mut all = first;
    let mut second = false;
    while !rest.is_empty() {
        if is_word_at(rest) {
            let (_, ch) = decode_first_char(rest);
            if !is_upper(ch) {
                if second && all {
                    return 0x80;
                }
                all = false;
            } else if !all {
                return 0x80;
            }
            second = true;
        }
        let step = cluster_len_spell(rest, arabic);
        rest = &rest[step..];
    }
    if all {
        4
    } else if first {
        2
    } else {
        0
    }
}

/// Copy `word` into `out` (NUL-terminated) with only its first codepoint mapped by `map_first`.
pub fn one_cap_bytes(word: &[u8], out: &mut [u8], map_first: impl FnOnce(i32) -> i32) {
    if out.is_empty() {
        return;
    }
    if word.is_empty() {
        out[0] = 0;
        return;
    }
    let (step, c) = decode_first_char(word);
    let mapped = map_first(c);
    let n = unicode::char2bytes_slice(mapped, out);
    let rest = &word[step.min(word.len())..];
    let max_copy = out.len().saturating_sub(n + 1);
    let copy_len = rest.len().min(max_copy);
    out[n..n + copy_len].copy_from_slice(&rest[..copy_len]);
    out[n + copy_len] = 0;
}

/// Copy `word` into `out` (NUL-terminated) converted to all-capitals (expanding `ß` to `"SS"`).
pub fn all_cap_bytes(
    word: &[u8],
    out: &mut [u8],
    table: &Table,
    mut cap_non_ascii: impl FnMut(i32) -> i32,
) {
    if out.is_empty() {
        return;
    }
    let limit = out.len().saturating_sub(21);
    let mut pos = 0usize;
    let mut rest = word;
    while !rest.is_empty() {
        let first = rest[0];
        if first.is_ascii() {
            let mapped = table.capitals[first as usize];
            if mapped.is_ascii() {
                if pos >= limit {
                    break;
                }
                out[pos] = mapped;
                pos += 1;
                rest = &rest[1..];
                continue;
            }
        }
        let (step, mut c) = decode_first_char(rest);
        rest = &rest[step.max(1)..];
        if c == 0xdf {
            c = i32::from(b'S');
            if pos + 1 >= out.len() {
                break;
            }
            out[pos] = b'S';
            pos += 1;
        } else if c >= 128 {
            c = cap_non_ascii(c);
        } else if c >= 0 {
            c = i32::from(table.capitals[c as usize]);
        }
        if pos >= limit {
            break;
        }
        pos += unicode::char2bytes_slice(c, &mut out[pos..]);
    }
    out[pos] = 0;
}

/// Compute the byte length in `word` corresponding to the cluster count of `folded`.
pub fn nofold_length_bytes(folded: &[u8], word: &[u8], arabic: bool) -> usize {
    let mut f_idx = 0usize;
    let mut w_idx = 0usize;
    while f_idx < folded.len()
        && w_idx < word.len()
        && folded[f_idx].is_ascii()
        && (f_idx + 1 == folded.len() || folded[f_idx + 1].is_ascii())
        && word[w_idx].is_ascii()
        && (w_idx + 1 == word.len() || word[w_idx + 1].is_ascii())
    {
        f_idx += 1;
        w_idx += 1;
    }
    let mut count = 0usize;
    while f_idx < folded.len() {
        let step = cluster_len_spell(&folded[f_idx..], arabic);
        if step == 0 {
            break;
        }
        count += 1;
        f_idx += step;
    }
    while count > 0 && w_idx < word.len() {
        let step = cluster_len_spell(&word[w_idx..], arabic);
        if step == 0 {
            break;
        }
        count -= 1;
        w_idx += step;
    }
    w_idx
}

/// Find the byte offset of the first non-word cluster in `word`.
pub fn word_end_offset(
    word: &[u8],
    arabic: bool,
    mut is_word_at: impl FnMut(&[u8]) -> bool,
) -> usize {
    let mut pos = 0usize;
    while pos < word.len() && is_word_at(&word[pos..]) {
        pos += cluster_len_spell(&word[pos..], arabic);
    }
    pos
}

/// Pure Safe validator for a single `'spellfile'` entry: length in `4..4092`,
/// ends with `.add`, and every byte satisfies `is_fname`.
pub(crate) fn is_valid_spellfile_entry(name: &[u8], is_fname: impl Fn(u8) -> bool) -> bool {
    (4..4092).contains(&name.len()) && name.ends_with(b".add") && name.iter().all(|&b| is_fname(b))
}

/// Pure Safe validator for a comma-separated `'spellfile'` option value.
pub(crate) fn is_valid_spellfile_list(mut value: &[u8], is_fname: impl Fn(u8) -> bool) -> bool {
    let mut name = [0u8; 4096];
    while !value.is_empty() {
        let (n, consumed) = copy_option_part_bytes(value, b",", &mut name);
        let skip = skip_to_option_part_offset(&value[consumed..]);
        value = &value[consumed + skip..];
        if !is_valid_spellfile_entry(&name[..n], &is_fname) {
            return false;
        }
    }
    true
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_character_type(c: i32) -> i32 {
    character_type_with(c, upper)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_camel(
    start: *mut u8,
    w: *mut c_void,
    result: *mut bool,
) -> *mut u8 {
    // SAFETY: Caller passes NUL-terminated `start`, live window `w`, and writable `result`.
    unsafe {
        let bytes = CStr::from_ptr(start.cast()).to_bytes();
        let wt = WindowWordTable::from_window(w);
        let (offset, split) =
            camel_split_offset(bytes, wt.arabic, |slice| wt.is_word(slice), upper);
        *result = split;
        start.add(offset)
    }
}

/// # Safety
/// Flags obey the Native spelling bit layout.
pub extern "C" fn reovim_spell_valid_case(word: i32, tree: i32) -> bool {
    valid_case(word, tree)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_check_window(w: *mut c_void) -> bool {
    // SAFETY: Caller passes a live window pointer `w`.
    unsafe {
        if *field::<i32>(w, OFF_W_P_SPELL) == 0 {
            return false;
        }
        let s = syntax(w);
        let language = *field::<*const u8>(s, OFF_B_P_SPL);
        if *language == 0 {
            return false;
        }
        let a = &*field::<GArray>(s, OFF_B_LANGP);
        a.len > 0 && !a.data.cast::<*const c_void>().read().is_null()
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_no_check(w: *mut c_void) -> bool {
    // SAFETY: Caller passes a live window pointer `w`.
    unsafe {
        if *field::<i32>(w, OFF_W_P_SPELL) == 0
            || **field::<*const u8>(syntax(w), OFF_B_P_SPL) == 0
            || (*field::<GArray>(syntax(w), OFF_B_LANGP)).len == 0
        {
            no_spell_error();
            true
        } else {
            false
        }
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_cat_line(buf: *mut u8, line: *mut u8, max: i32) {
    if max <= 0 {
        return;
    }
    // SAFETY: Caller passes writable `buf` of `max` bytes and NUL-terminated `line`.
    let (out, src) = unsafe {
        (
            core::slice::from_raw_parts_mut(buf, max as usize),
            CStr::from_ptr(line.cast()).to_bytes(),
        )
    };
    cat_line_bytes(out, src);
}

pub use reovim_spell_encoding as encoding;

/// Safe main-thread reader for the raw `'encoding'` option C string.
pub(crate) fn raw_encoding_cstr() -> &'static CStr {
    // SAFETY: `p_enc_ptr` yields the live NUL-terminated encoding option string.
    unsafe {
        let p = *crate::upcalls::reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>();
        CStr::from_ptr(p.cast())
    }
}

/// Safe main-thread reader for the effective spell-file `'encoding'` C string (`"latin1"` fallback).
pub(crate) fn encoding_cstr() -> &'static CStr {
    let raw = raw_encoding_cstr();
    if select_encoding_name(raw.to_bytes()).is_some() {
        raw
    } else {
        c"latin1"
    }
}

/// Safe main-thread reader for the effective spell-file `'encoding'` bytes.
#[inline]
pub(crate) fn encoding_bytes() -> &'static [u8] {
    encoding_cstr().to_bytes()
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_encoding() -> *mut u8 {
    encoding_cstr().as_ptr().cast_mut().cast()
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_byte_in(p: *mut u8, n: i32) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated string pointer `p`.
    unsafe { byte_in_cstr_bytes(CStr::from_ptr(p.cast()).to_bytes(), n) }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_table_clear(t: *mut Table) {
    // SAFETY: Caller passes a valid writable `Table` pointer.
    unsafe { (*t).clear() }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_table_init() {
    // SAFETY: Global `spelltab` and `did_set_spelltab` are initialized on the main thread.
    unsafe {
        *did_set_spelltab.get() = false;
        let tab = &mut *spelltab.get();
        tab.clear();
        for i in 128..256 {
            let f = fold(i as i32);
            let u = mb_toupper(i as i32);
            tab.upper[i] = mb_isupper(i as i32);
            tab.word[i] = tab.upper[i] || mb_islower(i as i32);
            tab.fold[i] = if f < 256 { f as u8 } else { i as u8 };
            tab.capitals[i] = if u < 256 { u as u8 } else { i as u8 };
        }
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_isword(p: *const u8, w: *const c_void) -> bool {
    // SAFETY: Caller guarantees `p` is NUL-terminated and `w` is a live window pointer.
    unsafe {
        let first = *p;
        let s = syntax(w);
        let mid_ascii = &*field::<[bool; 256]>(s, OFF_B_SPELL_ISMW);
        let table = &*spelltab.get();
        if first.is_ascii() && !mid_ascii[first as usize] {
            return table.word[first as usize];
        }
        let wt = WindowWordTable::from_window(w);
        wt.is_word(CStr::from_ptr(p.cast()).to_bytes())
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_isword_nmw(p: *const u8, w: *const c_void) -> bool {
    // SAFETY: Caller guarantees `p` is NUL-terminated and `w` is a live window pointer.
    unsafe {
        let c = utf8::reovim_utf_ptr2char(p);
        let cjk = *field::<i32>(syntax(w), OFF_B_CJK) != 0;
        is_word_codepoint(c, &*spelltab.get(), cjk, class)
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_word_class(class: i32, w: *const c_void) -> bool {
    // SAFETY: Caller passes a live window pointer `w`.
    let cjk = unsafe { *field::<i32>(syntax(w), OFF_B_CJK) != 0 };
    word_class_for(class, cjk)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_isword_wide(p: *const i32, w: *const c_void) -> bool {
    // SAFETY: Caller passes a valid wide-character pointer `p` and live window `w`.
    let (next, wt) = unsafe {
        let wt = WindowWordTable::from_window(w);
        let next = if is_midword_codepoint(*p, wt.mid_ascii, wt.mid_mb) {
            *p.add(1)
        } else {
            *p
        };
        (next, wt)
    };
    is_word_codepoint(next, wt.table, wt.cjk, class)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_casefold(
    w: *const c_void,
    str: *const u8,
    len: i32,
    buf: *mut u8,
    capacity: i32,
) -> i32 {
    if capacity <= 0 {
        return 0;
    }
    // SAFETY: Caller provides `len` readable bytes at `str`, `capacity` writable bytes at `buf`, and live window `w`.
    let (input, out, wt) = unsafe {
        (
            core::slice::from_raw_parts(str, len.max(0) as usize),
            core::slice::from_raw_parts_mut(buf, capacity as usize),
            WindowWordTable::from_window(w),
        )
    };
    let ok = casefold_bytes(input, out, wt.table, fold_non_ascii, |rest| {
        wt.is_word(rest)
    });
    i32::from(ok)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_caps(word: *const u8, end: *const u8) -> i32 {
    // SAFETY: Caller passes valid `word` (bounded by `end` if non-null, else NUL-terminated).
    let bytes = unsafe {
        if end.is_null() {
            CStr::from_ptr(word.cast()).to_bytes()
        } else {
            core::slice::from_raw_parts(word, end.offset_from(word).max(0) as usize)
        }
    };
    caps_slice(bytes)
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_onecap(word: *const u8, output: *mut u8, up: bool) {
    // SAFETY: Caller passes NUL-terminated `word` and writable `output` of `MAXWLEN` bytes.
    let (src, out) = unsafe {
        (
            CStr::from_ptr(word.cast()).to_bytes(),
            core::slice::from_raw_parts_mut(output, MAXWLEN),
        )
    };
    one_cap_bytes(src, out, |c| if up { capital(c) } else { fold(c) });
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_allcap(word: *const u8, output: *mut u8) {
    // SAFETY: Caller passes NUL-terminated `word` and writable `output` of `MAXWLEN` bytes.
    let (src, out) = unsafe {
        (
            CStr::from_ptr(word.cast()).to_bytes(),
            core::slice::from_raw_parts_mut(output, MAXWLEN),
        )
    };
    allcap_slice(src, out);
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_nofold_length(
    folded: *mut u8,
    len: i32,
    word: *mut u8,
) -> i32 {
    if len <= 0 {
        return 0;
    }
    // SAFETY: Caller passes `len` readable bytes at `folded` and NUL-terminated `word`.
    let (folded_bytes, word_bytes) = unsafe {
        (
            core::slice::from_raw_parts(folded, len as usize),
            CStr::from_ptr(word.cast()).to_bytes(),
        )
    };
    nofold_length_bytes(folded_bytes, word_bytes, arabic_shaping()) as i32
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_make_case(word: *mut u8, out: *mut u8, flags: i32) {
    // SAFETY: Caller passes NUL-terminated `word` and writable `out` of `MAXWLEN` bytes.
    let (src, dst) = unsafe {
        (
            CStr::from_ptr(word.cast()).to_bytes(),
            core::slice::from_raw_parts_mut(out, MAXWLEN),
        )
    };
    make_case_slice(src, dst, flags);
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_word_end(start: *mut u8, w: *mut c_void) -> *mut u8 {
    // SAFETY: Caller passes NUL-terminated `start` and live window `w`.
    unsafe {
        let bytes = CStr::from_ptr(start.cast()).to_bytes();
        let wt = WindowWordTable::from_window(w);
        let offset = word_end_offset(bytes, wt.arabic, |rest| wt.is_word(rest));
        start.add(offset)
    }
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_valid_language(value: *const u8) -> bool {
    // SAFETY: caller guarantees `value` is NUL-terminated.
    let bytes = unsafe { CStr::from_ptr(value.cast()).to_bytes() };
    is_valid_option_name(bytes, b".-_,@")
}

/// # Safety
/// Native supplies audited field offsets, live options and original byte-string bounds.
pub unsafe extern "C-unwind" fn reovim_spell_valid_file(value: *const u8) -> bool {
    // SAFETY: caller guarantees `value` is NUL-terminated and `text_fname` runs on the main thread.
    unsafe {
        let bytes = CStr::from_ptr(value.cast()).to_bytes();
        is_valid_spellfile_list(bytes, |b| text_fname(b.into()))
    }
}

/// Pure Safe Rust check for whether `codepoint` (`> 0`) appears in UTF-8 byte slice `haystack`
/// (equivalent to `vim_strchr(haystack, codepoint) != NULL`).
pub fn utf8_contains_codepoint(haystack: &[u8], codepoint: i32) -> bool {
    if codepoint <= 0 {
        return false;
    }
    if codepoint < 128 {
        return haystack.contains(&(codepoint as u8));
    }
    let Ok(ch) = char::try_from(codepoint as u32) else {
        return false;
    };
    let mut buf = [0u8; 4];
    let needle = ch.encode_utf8(&mut buf).as_bytes();
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod spell_characters_safe_tests {
    use super::*;

    fn ascii_table() -> Table {
        let mut t = Table {
            word: [false; 256],
            upper: [false; 256],
            fold: [0; 256],
            capitals: [0; 256],
        };
        t.clear();
        t
    }

    fn cstr_slice(buf: &[u8]) -> &[u8] {
        let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        &buf[..nul]
    }

    #[test]
    fn spell_valid_case_enforces_keepcase_and_allcap_rules() {
        assert!(reovim_spell_valid_case(0, 0));
        assert!(reovim_spell_valid_case(0x01, 0x01));
        assert!(!reovim_spell_valid_case(0, 0x04));
        assert!(reovim_spell_valid_case(4, 0));
        assert!(reovim_spell_valid_case(4, 0x80));
        assert!(!reovim_spell_valid_case(4, 0x40 | 0x80));
        assert!(!reovim_spell_valid_case(4, 0x42));
    }

    #[test]
    fn table_clear_sets_ascii_word_and_case_maps() {
        let t = ascii_table();
        assert!(t.word[b'0' as usize]);
        assert!(t.word[b'A' as usize]);
        assert!(t.upper[b'A' as usize]);
        assert_eq!(t.fold[b'A' as usize], b'a');
        assert_eq!(t.capitals[b'a' as usize], b'A');
        assert!(!t.word[b' ' as usize]);
    }

    #[test]
    fn character_type_and_word_class_classify_expected_ranges() {
        assert_eq!(character_type_with(b'5' as i32, |_| false), 2);
        assert_eq!(character_type_with(b'A' as i32, |_| true), 1);
        assert_eq!(character_type_with(b'a' as i32, |_| false), 0);
        assert!(word_class_for(2, true));
        assert!(word_class_for(0x2800, true));
        assert!(!word_class_for(4, true));
        assert!(word_class_for(4, false));
        assert!(!word_class_for(3, false));
        assert!(!word_class_for(0x2070, false));
    }

    #[test]
    fn cat_line_bytes_indents_after_comment_prefix() {
        let mut buf = [0u8; 32];
        cat_line_bytes(&mut buf, b"  // hello");
        assert_eq!(cstr_slice(&buf), b"      hello");

        let mut empty = [b'x'; 8];
        cat_line_bytes(&mut empty, b"  ###  ");
        assert_eq!(empty, [b'x'; 8]);
    }

    #[test]
    fn casefold_bytes_handles_ascii_and_greek_final_sigma() {
        let t = ascii_table();
        let mut out = [0u8; 64];
        assert!(casefold_bytes(
            b"Hello",
            &mut out,
            &t,
            |c| c,
            |s| s.first().is_some_and(u8::is_ascii_alphabetic)
        ));
        assert_eq!(cstr_slice(&out), b"hello");

        // Greek capital sigma at end of word folds to final sigma `ς` (U+03C2),
        // while medial sigma folds to `σ` (U+03C3).
        let greek = "ΣaΣ".as_bytes();
        assert!(casefold_bytes(
            greek,
            &mut out,
            &t,
            |c| c,
            |s| s.first().is_some_and(u8::is_ascii_alphabetic)
        ));
        assert_eq!(cstr_slice(&out), "σaς".as_bytes());
    }

    #[test]
    fn caps_one_cap_and_all_cap_bytes_match_spell_rules() {
        let t = ascii_table();
        let is_w = |s: &[u8]| s.first().is_some_and(u8::is_ascii_alphabetic);
        let is_up = |c: i32| (65..=90).contains(&c);
        assert_eq!(caps_bytes(b"hello", false, is_w, is_up), 0);
        assert_eq!(caps_bytes(b"Hello", false, is_w, is_up), 2);
        assert_eq!(caps_bytes(b"HELLO", false, is_w, is_up), 4);
        assert_eq!(caps_bytes(b"HeLLo", false, is_w, is_up), 0x80);
        assert_eq!(caps_bytes(b"hEllo", false, is_w, is_up), 0x80);

        let mut out = [0u8; 64];
        one_cap_bytes(b"hello", &mut out, |c| i32::from(t.capitals[c as usize]));
        assert_eq!(cstr_slice(&out), b"Hello");

        // German sharp s (`ß`, U+00DF) expands to `SS`.
        all_cap_bytes("straße".as_bytes(), &mut out, &t, |c| c);
        assert_eq!(cstr_slice(&out), b"STRASSE");
    }

    #[test]
    fn camel_split_nofold_and_word_end_offsets() {
        let is_w = |s: &[u8]| s.first().is_some_and(u8::is_ascii_alphanumeric);
        let is_up = |c: i32| (65..=90).contains(&c);
        assert_eq!(
            camel_split_offset(b"camelCase", false, is_w, is_up),
            (5, true)
        );
        assert_eq!(
            camel_split_offset(b"HTTPServer", false, is_w, is_up),
            (4, true)
        );
        assert_eq!(
            camel_split_offset(b"word123", false, is_w, is_up),
            (4, true)
        );
        assert_eq!(camel_split_offset(b"plain", false, is_w, is_up), (5, false));

        assert_eq!(word_end_offset(b"hello world", false, is_w), 5);
        assert_eq!(nofold_length_bytes(b"abc", b"ABCdef", false), 3);
        assert_eq!(
            nofold_length_bytes("éa".as_bytes(), "ÉA!".as_bytes(), false),
            3
        );
        assert_eq!(select_encoding_name(b"utf-8"), Some(&b"utf-8"[..]));
        assert_eq!(select_encoding_name(b"iso-8859-15"), None);
    }

    #[test]
    fn utf8_contains_codepoint_matches_ascii_and_multibyte_chars() {
        let s = "abcé한🦀".as_bytes();
        assert!(utf8_contains_codepoint(s, i32::from(b'a')));
        assert!(utf8_contains_codepoint(s, i32::from(b'c')));
        assert!(utf8_contains_codepoint(s, 'é' as i32));
        assert!(utf8_contains_codepoint(s, '한' as i32));
        assert!(utf8_contains_codepoint(s, '🦀' as i32));
        assert!(!utf8_contains_codepoint(s, i32::from(b'z')));
        assert!(!utf8_contains_codepoint(s, '글' as i32));
        assert!(!utf8_contains_codepoint(s, 0));
        assert!(!utf8_contains_codepoint(s, -1));
        assert!(!utf8_contains_codepoint(s, 0xD800));
        assert!(!utf8_contains_codepoint(b"", i32::from(b'a')));

        let is_ascii_fname = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'_';
        assert!(super::is_valid_spellfile_entry(
            b"en.utf8.add",
            is_ascii_fname
        ));
        assert!(!super::is_valid_spellfile_entry(b"en.txt", is_ascii_fname));
        assert!(!super::is_valid_spellfile_entry(b"a.a", is_ascii_fname));
        assert!(!super::is_valid_spellfile_entry(
            b"bad name.add",
            is_ascii_fname
        ));
        assert!(super::is_valid_spellfile_list(b"", is_ascii_fname));
        assert!(super::is_valid_spellfile_list(
            b"en.utf8.add, fr.latin1.add",
            is_ascii_fname
        ));
        assert!(super::is_valid_spellfile_list(
            b"a\\,b.utf8.add",
            |b| is_ascii_fname(b) || b == b','
        ));
        assert!(!super::is_valid_spellfile_list(
            b"en.utf8.add,bad.txt",
            is_ascii_fname
        ));
        assert!(!super::is_valid_spellfile_list(
            b"en.utf8.add,,fr.utf8.add",
            is_ascii_fname
        ));

        assert_eq!(super::fold_non_ascii('É' as i32), 'é' as i32);
        assert_eq!(super::fold_non_ascii('ß' as i32), 'ß' as i32);
        assert_eq!(super::fold_non_ascii('İ' as i32), 'İ' as i32);
        assert_eq!(super::fold_non_ascii('Σ' as i32), 'σ' as i32);
    }
}
