//! Dictionary lifetime, compound and syllable rules use canonical Rust owners.
use crate::regex_engine::boundaries::reovim_regex_exec_program as regex_exec_program;
use crate::spell_language::reovim_spell_language_parse_direct;
use crate::{
    spell_characters::{
        self as characters, OFF_B_P_SPL, OFF_B_SPELL_ISMW, OFF_B_SPELL_ISMW_MB, OFF_W_P_SPELL,
    },
    spell_models::*,
    upcalls::{
        reovim_upcall_l2s_ml_open as storage_open,
        reovim_upcall_l2s_storage_close as storage_close,
        reovim_upcall_l2s_storage_open_file as storage_open_file,
        reovim_upcall_l3_log_open_memline_err as log_open_memline_err,
        reovim_upcall_l3_os_remove as os_remove,
        reovim_upcall_l3_regex_free_program as regex_free_program,
    },
};
use core::sync::atomic::{AtomicPtr, Ordering};
use core::{ffi::c_void, ptr};
use reovim_base::allocation;
use reovim_base::{garray, grapheme, render, utf8proc};
use std::sync::Mutex;

const BUF_SIZE: usize = 12752;

#[allow(non_upper_case_globals)]
pub static first_lang: AtomicPtr<Slang> = AtomicPtr::new(ptr::null_mut());

#[allow(non_upper_case_globals)]
pub static int_wordlist: Mutex<Option<Vec<u8>>> = Mutex::new(None);

#[allow(non_upper_case_globals)]
pub static repl_from: Mutex<Option<Vec<u8>>> = Mutex::new(None);

#[allow(non_upper_case_globals)]
pub static repl_to: Mutex<Option<Vec<u8>>> = Mutex::new(None);

#[inline]
pub(crate) fn first_lang_get() -> *mut Slang {
    first_lang.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn first_lang_set(p: *mut Slang) {
    first_lang.store(p, Ordering::Relaxed);
}

#[inline]
pub(crate) fn has_int_wordlist() -> bool {
    int_wordlist
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
}

pub(crate) fn set_int_wordlist(path: &[u8]) {
    let mut buf = Vec::with_capacity(path.len() + 1);
    buf.extend_from_slice(path);
    buf.push(0);
    *int_wordlist.lock().unwrap_or_else(|e| e.into_inner()) = Some(buf);
}

pub(crate) fn clone_int_wordlist() -> Option<Vec<u8>> {
    int_wordlist
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub(crate) fn take_int_wordlist() -> Option<Vec<u8>> {
    int_wordlist
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}

/// Store the last spell replacement pair (`from`, `to`) as NUL-terminated Safe Rust buffers.
pub(crate) fn set_repl_pair(from: &[u8], to: &[u8]) {
    let mut from_buf = Vec::with_capacity(from.len() + 1);
    from_buf.extend_from_slice(from);
    from_buf.push(0);
    let mut to_buf = Vec::with_capacity(to.len() + 1);
    to_buf.extend_from_slice(to);
    to_buf.push(0);
    *repl_from.lock().unwrap_or_else(|e| e.into_inner()) = Some(from_buf);
    *repl_to.lock().unwrap_or_else(|e| e.into_inner()) = Some(to_buf);
}

/// Clear the stored spell replacement pair.
pub(crate) fn clear_repl_pair() {
    *repl_from.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *repl_to.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Clone the stored spell replacement pair (both NUL-terminated) if both are set.
pub(crate) fn clone_repl_pair() -> Option<(Vec<u8>, Vec<u8>)> {
    let from = repl_from
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    let to = repl_to.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    Some((from, to))
}

const OFF_B_SPELL: usize = 11171;
const OFF_B_P_SWF: usize = 10672;
pub const OFF_B_NEXT: usize = 120;
pub const OFF_BUF_LANGP: usize = 12056;
pub const OFF_W_NEXT: usize = 112;

#[inline]
fn arabic_shaping() -> bool {
    // SAFETY: Global option slots 25 (`p_arshape`) and 26 (`p_tbidi`) are initialized `i32`s.
    unsafe {
        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
            && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0
    }
}

/// Pure Safe Rust grapheme cluster decoder returning `(base_codepoint, cluster_byte_len)`.
fn decode_cluster_slice(bytes: &[u8], arabic: bool) -> (i32, usize) {
    let Some(&first) = bytes.first() else {
        return (0, 0);
    };
    if first < 0x80 && (bytes.len() == 1 || bytes[1] < 0x80) {
        return (i32::from(first), 1);
    }
    let decoded = render::decode_bounded_slice(bytes).unwrap_or((1, i32::from(first)));
    let len = grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .max(1);
    (decoded.1, len)
}
pub unsafe fn field<T>(p: *const c_void, n: usize) -> *mut T {
    // SAFETY: caller supplies a valid struct pointer and known field byte offset.
    unsafe { p.cast::<u8>().add(n).cast_mut().cast() }
}
unsafe fn alloc(lang: *mut u8) -> *mut Slang {
    let mut slang = Box::new(Slang::new());
    if !lang.is_null() {
        // SAFETY: `lang` is a non-null NUL-terminated C string.
        let bytes = unsafe { core::ffi::CStr::from_ptr(lang.cast()).to_bytes() };
        slang.set_name_bytes(bytes);
    }
    Box::into_raw(slang)
}
unsafe fn close_buffer(b: *mut c_void) {
    // SAFETY: caller guarantees `b` is null or a live spell suggestion buffer.
    unsafe {
        if b.is_null() {
            return;
        }
        storage_close(b, 1);
        allocation::xfree(b);
    }
}
fn clear_suggestion_safe(slang: &mut Slang) {
    slang.sl_strie.clear();
    if !slang.sl_sugbuf.is_null() {
        // SAFETY: `sl_sugbuf` is a live suggestion buffer owned by `slang`.
        unsafe {
            close_buffer(slang.sl_sugbuf);
        }
        slang.sl_sugbuf = ptr::null_mut();
    }
    slang.sl_sugloaded = false;
    slang.sl_sugtime = 0;
}

/// Pure Safe Rust reset of all Rust-owned fields on `slang` (leaving FFI program/buffer teardown to `clear_safe`).
fn reset_rust_fields(slang: &mut Slang) {
    slang.sl_ftrie.clear();
    slang.sl_ktrie.clear();
    slang.sl_ptrie.clear();
    slang.sl_strie.clear();
    slang.sl_rep.clear();
    slang.sl_repsal.clear();
    slang.sl_sal = SalTable::Empty;
    slang.sl_info = None;
    slang.sl_midword = None;
    slang.sl_comprules = None;
    slang.sl_compstartflags.clear();
    slang.sl_compallflags.clear();
    slang.sl_syllable = None;
    slang.sl_syl_items.clear();
    slang.sl_comppat.clear();
    slang.sl_wordcount.clear();
    slang.sl_map_hash.clear();
    slang.sl_sounddone.clear();
    slang.sl_sugloaded = false;
    slang.sl_sugtime = 0;
    slang.sl_compmax = 254;
    slang.sl_compminlen = 0;
    slang.sl_compsylmax = 254;
    slang.sl_regions[0] = 0;
}

fn clear_safe(slang: &mut Slang) {
    for prog in slang.sl_prefprog.drain(..) {
        if !prog.is_null() {
            // SAFETY: Each non-null `sl_prefprog` entry was compiled by `vim_regcomp`.
            unsafe {
                regex_free_program(prog);
            }
        }
    }
    if !slang.sl_compprog.is_null() {
        // SAFETY: `sl_compprog` was compiled by `vim_regcomp`.
        unsafe {
            regex_free_program(slang.sl_compprog);
        }
        slang.sl_compprog = ptr::null_mut();
    }
    clear_suggestion_safe(slang);
    reset_rust_fields(slang);
}

unsafe fn free(p: *mut Slang) {
    // SAFETY: `p` was allocated by `alloc` via `Box::into_raw` and is uniquely owned by the caller.
    let mut slang = unsafe { Box::from_raw(p) };
    clear_safe(&mut slang);
}
unsafe fn count_word(p: *mut Slang, word: *mut u8, len: i32, count: u8) {
    // SAFETY: Caller passes a live `Slang` and valid `word` (NUL-terminated when `len == -1`, or `len` bytes).
    unsafe {
        let raw = if len == -1 {
            core::ffi::CStr::from_ptr(word.cast()).to_bytes()
        } else if !(0..254).contains(&len) {
            return;
        } else {
            let slice = core::slice::from_raw_parts(word, len as usize);
            match slice.iter().position(|&b| b == 0) {
                Some(z) => &slice[..z],
                None => slice,
            }
        };
        (*p).record_wordcount(raw, count);
    }
}
/// Error returned when a `SYLLABLE` multi-character entry reaches or exceeds 30 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyllableTooLong;

/// Pure Safe Rust parser for Vim's `SYLLABLE` specification (`<single_chars>/<multi1>/<multi2>...`).
/// Returns `Ok((first_slash_offset, multi_char_entries))` or `Err(SyllableTooLong)` if any entry is `>= 30` bytes.
pub fn parse_syllable_items(raw: &[u8]) -> Result<(Option<usize>, Vec<&[u8]>), SyllableTooLong> {
    let Some(first_slash) = raw.iter().position(|&b| b == b'/') else {
        return Ok((None, Vec::new()));
    };
    let mut items = Vec::new();
    let mut pos = first_slash + 1;
    while pos < raw.len() {
        let rest = &raw[pos..];
        let next_slash = rest.iter().position(|&b| b == b'/');
        let item = match next_slash {
            Some(rel) => &rest[..rel],
            None => rest,
        };
        if item.len() >= 30 {
            return Err(SyllableTooLong);
        }
        items.push(item);
        match next_slash {
            Some(rel) => pos += rel + 1,
            None => break,
        }
    }
    Ok((Some(first_slash), items))
}
/// Pure Safe Rust initializer for `slang.sl_syl_items` from `slang.sl_syllable`.
pub(crate) fn init_syllables_safe(slang: &mut Slang) -> i32 {
    slang.sl_syl_items.clear();
    let Some(raw) = slang.sl_syllable.as_deref() else {
        return 1;
    };
    let Ok((first_slash, items)) = parse_syllable_items(raw) else {
        return -2;
    };
    for item in items {
        let mut syl = Syllable {
            sy_chars: [0u8; 30],
            sy_len: item.len() as i32,
        };
        syl.sy_chars[..item.len()].copy_from_slice(item);
        slang.sl_syl_items.push(syl);
    }
    if let (Some(slash), Some(buf)) = (first_slash, slang.sl_syllable.as_mut()) {
        buf.truncate(slash);
    }
    1
}

unsafe fn init_syllables(p: *mut Slang) -> i32 {
    // SAFETY: Caller passes a live `Slang`.
    init_syllables_safe(unsafe { &mut *p })
}
/// Pure Safe Rust lookup of a 2-byte spell region code inside a packed region list.
pub fn match_region_code(regions: &[u8], code: &[u8]) -> i32 {
    if code.len() < 2 {
        return 255;
    }
    for (idx, pair) in regions.as_chunks::<2>().0.iter().enumerate() {
        if pair[0] == 0 {
            return 255;
        }
        if pair[0] == code[0] && pair[1] == code[1] {
            return idx as i32;
        }
    }
    255
}

/// Pure Safe Rust check for whether `(left_pat, right_pat)` matches across `word[..split]` / `word[split..]`.
pub fn compound_pair_matches(word: &[u8], split: usize, left_pat: &[u8], right_pat: &[u8]) -> bool {
    split <= word.len()
        && word[split..].starts_with(right_pat)
        && left_pat.len() <= split
        && word[split - left_pat.len()..split] == *left_pat
}

/// Return the longest matching syllable item prefix length for `remaining`.
pub(crate) fn longest_syllable_prefix_len(remaining: &[u8], items: &[Syllable]) -> usize {
    let mut best = 0usize;
    for syl in items {
        let syl_len = (syl.sy_len.max(0) as usize).min(syl.sy_chars.len());
        if syl_len > best && remaining.starts_with(&syl.sy_chars[..syl_len]) {
            best = syl_len;
        }
    }
    best
}

/// Pure Safe Rust O(N) syllable counter for `word` using `slang`'s syllable items and chars.
pub(crate) fn count_syllables_bytes(slang: &Slang, mut word: &[u8], arabic: bool) -> i32 {
    let Some(syl_bytes) = slang.sl_syllable.as_deref() else {
        return 0;
    };
    let mut count = 0;
    let mut skip = false;
    while !word.is_empty() {
        if word[0] == b' ' {
            word = &word[1..];
            count = 0;
            continue;
        }
        let length = longest_syllable_prefix_len(word, &slang.sl_syl_items);
        if length != 0 {
            count += 1;
            skip = false;
            word = &word[length..];
        } else {
            let (c, len) = decode_cluster_slice(word, arabic);
            if !characters::utf8_contains_codepoint(syl_bytes, c) {
                skip = false;
            } else if !skip {
                count += 1;
                skip = true;
            }
            word = &word[len..];
        }
    }
    count
}

unsafe fn syllables(p: *mut Slang, word: *const u8) -> i32 {
    // SAFETY: Caller passes a live `Slang` and NUL-terminated `word`.
    let (slang, bytes) = unsafe { (&*p, core::ffi::CStr::from_ptr(word.cast()).to_bytes()) };
    count_syllables_bytes(slang, bytes, arabic_shaping())
}
unsafe fn clear_midword(w: *mut c_void) {
    unsafe {
        let s = characters::syntax(w);
        ptr::write_bytes(field::<bool>(s, OFF_B_SPELL_ISMW), false as u8, 256);
        let mb_slot = field::<*mut u8>(s, OFF_B_SPELL_ISMW_MB);
        allocation::xfree((*mb_slot).cast());
        *mb_slot = ptr::null_mut();
    }
}

/// Partition `mid` into single-byte/Latin-1 flags (`code < 256 && len <= 2`) and multibyte bytes.
pub(crate) fn partition_midword_bytes(
    mut mid: &[u8],
    arabic: bool,
    ascii: &mut [bool; 256],
    mb_out: &mut Vec<u8>,
) {
    while let Some(&first) = mid.first() {
        if first == 0 {
            break;
        }
        let (code, len) = decode_cluster_slice(mid, arabic);
        if code < 256 && len <= 2 {
            ascii[code as usize] = true;
        } else {
            mb_out.extend_from_slice(&mid[..len]);
        }
        mid = &mid[len..];
    }
}

unsafe fn midword(p: *mut Slang, w: *mut c_void) {
    // SAFETY: Caller passes a live `Slang` and window pointer `w`.
    unsafe {
        let Some(mid) = (*p).sl_midword.as_deref() else {
            return;
        };
        let syntax = characters::syntax(w);
        let ascii = &mut *field::<[bool; 256]>(syntax, OFF_B_SPELL_ISMW);
        let mut added_mb = Vec::new();
        partition_midword_bytes(mid, arabic_shaping(), ascii, &mut added_mb);
        if !added_mb.is_empty() {
            let slot = field::<*mut u8>(syntax, OFF_B_SPELL_ISMW_MB);
            if (*slot).is_null() {
                *slot =
                    allocation::reovim_xmemdupz(added_mb.as_ptr().cast(), added_mb.len()).cast();
            } else {
                let existing = core::ffi::CStr::from_ptr((*slot).cast()).to_bytes();
                let mut combined = Vec::with_capacity(existing.len() + added_mb.len());
                combined.extend_from_slice(existing);
                combined.extend_from_slice(&added_mb);
                allocation::xfree((*slot).cast());
                *slot =
                    allocation::reovim_xmemdupz(combined.as_ptr().cast(), combined.len()).cast();
            }
        }
    }
}
unsafe fn region(r: *const u8, name: *const u8) -> i32 {
    unsafe {
        let regions = core::ffi::CStr::from_ptr(r.cast()).to_bytes();
        let code = core::slice::from_raw_parts(name, 2);
        match_region_code(regions, code)
    }
}
/// Pure Safe Rust check for whether `(word, split)` matches any adjacent pair of patterns in `patterns`.
pub fn matches_compound_pattern(word: &[u8], split: usize, patterns: &[Vec<u8>]) -> bool {
    patterns
        .as_chunks::<2>()
        .0
        .iter()
        .any(|[left, right]| compound_pair_matches(word, split, left, right))
}

pub unsafe fn reovim_spell_dictionary_compound_pattern(
    p: *mut u8,
    length: i32,
    patterns: &[Vec<u8>],
) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated `p`.
    let word = unsafe { core::ffi::CStr::from_ptr(p.cast()).to_bytes() };
    matches_compound_pattern(word, length.max(0) as usize, patterns)
}
/// Encode each Latin-1 spell compound flag byte (`0x01..=0xFF`) as UTF-8 into `out`,
/// always writing a trailing NUL byte when `out` is non-empty. Returns the byte length
/// written (excluding the trailing NUL).
pub(crate) fn encode_latin1_flags_utf8(flags: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    for &b in flags {
        if b < 0x80 {
            if pos >= limit {
                break;
            }
            out[pos] = b;
            pos += 1;
        } else {
            if pos + 2 > limit {
                break;
            }
            out[pos] = 0xC0 | (b >> 6);
            out[pos + 1] = 0x80 | (b & 0x3F);
            pos += 2;
        }
    }
    out[pos] = 0;
    pos
}

fn can_compound_safe(slang: &mut Slang, word: &[u8], flag_bytes: &[u8]) -> bool {
    if slang.sl_compprog.is_null() {
        return false;
    }
    let mut encoded = [0u8; 508];
    let _ = encode_latin1_flags_utf8(flag_bytes, &mut encoded);
    // SAFETY: `sl_compprog` is a live compiled regex and `encoded` is NUL-terminated.
    if !unsafe { regex_exec_program(&mut slang.sl_compprog, false, encoded.as_ptr(), 0) } {
        return false;
    }
    if slang.sl_compsylmax < 254
        && count_syllables_bytes(slang, word, arabic_shaping()) > slang.sl_compsylmax
    {
        return (flag_bytes.len() as i32) < slang.sl_compmax;
    }
    true
}
/// Pure Safe Rust matcher for Vim spell compound rules (`sl_comprules`) against a flag sequence.
/// Rules are `/`-separated patterns where `[abc]` matches any listed flag byte and other bytes
/// match literally.
pub fn matches_compound_rule(comprules: &[u8], flags: &[u8]) -> bool {
    if flags.is_empty() {
        return !comprules.is_empty();
    }
    for rule in comprules.split(|&b| b == b'/') {
        let mut p = 0usize;
        let mut i = 0usize;
        loop {
            let Some(&c) = flags.get(i) else {
                return true;
            };
            if p >= rule.len() {
                break;
            }
            if rule[p] == b'[' {
                let mut matched = false;
                p += 1;
                while p < rule.len() && rule[p] != b']' {
                    if rule[p] == c {
                        matched = true;
                    }
                    p += 1;
                }
                if !matched {
                    break;
                }
                if p < rule.len() {
                    p += 1;
                }
            } else {
                if rule[p] != c {
                    break;
                }
                p += 1;
            }
            i += 1;
        }
    }
    false
}
/// Pure Safe Rust wrapper matching `slang.sl_comprules` against `flag_bytes`.
pub(crate) fn compound_rule_safe(slang: &Slang, flag_bytes: &[u8]) -> bool {
    let Some(comprules) = slang.sl_comprules.as_deref() else {
        return false;
    };
    matches_compound_rule(comprules, flag_bytes)
}
unsafe fn prefix(
    total: i32,
    index: i32,
    flags: i32,
    word: *mut u8,
    p: *mut Slang,
    required: bool,
) -> i32 {
    // SAFETY: Caller passes a live `Slang`, valid `sl_pidxs` range, and NUL-terminated `word`.
    unsafe {
        let slang = &mut *p;
        let id = ((flags as u32) >> 24) as i32;
        let mut count = total - 1;
        while count >= 0 {
            let value = slang.sl_ptrie.idxs[(index + count) as usize];
            count -= 1;
            if id != value & 255 || (flags & 0x100 != 0 && value & 0x0200_0000 != 0) {
                continue;
            }
            let prog = &mut slang.sl_prefprog[(((value as u32) >> 8) & 0xffff) as usize];
            if !(*prog).is_null() {
                if !regex_exec_program(prog, false, word, 0) {
                    continue;
                }
            } else if required {
                continue;
            }
            return value;
        }
        0
    }
}
unsafe fn open_buffer() -> *mut c_void {
    unsafe {
        let b = allocation::reovim_xcalloc(1, BUF_SIZE);
        *field::<bool>(b, OFF_B_SPELL) = true;
        *field::<i32>(b, OFF_B_P_SWF) = 1;
        if storage_open(b) == 0 {
            log_open_memline_err(line!());
        }
        storage_open_file(b);
        b
    }
}
/// Pure Safe Rust formatter for `<base>.<encoding>.spl\0`, truncated to fit `out`.
pub(crate) fn format_wordlist_filename(base: &[u8], encoding: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut used = 0usize;
    for part in [base, b".", encoding, b".spl"] {
        let n = part.len().min(limit - used);
        out[used..used + n].copy_from_slice(&part[..n]);
        used += n;
    }
    out[used] = 0;
    used
}

unsafe fn wordlist_filename(out: *mut u8) {
    let wl = clone_int_wordlist();
    let base = wl
        .as_deref()
        .map_or(&[][..], |b| b.strip_suffix(&[0]).unwrap_or(b));
    // SAFETY: Caller supplies a 4096-byte writable buffer and valid NUL-terminated encoding pointer.
    unsafe {
        let enc_ptr = characters::encoding();
        let enc = if enc_ptr.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(enc_ptr.cast()).to_bytes()
        };
        let dst = core::slice::from_raw_parts_mut(out, 4096);
        let _ = format_wordlist_filename(base, enc, dst);
    }
}
unsafe fn delete_wordlist() {
    let Some(wl) = clone_int_wordlist() else {
        return;
    };
    let mut file = [0u8; 4096];
    // SAFETY: `wl` is NUL-terminated and `file` is a 4096-byte writable buffer.
    unsafe {
        os_remove(wl.as_ptr());
        wordlist_filename(file.as_mut_ptr());
        os_remove(file.as_ptr());
    }
    let _ = take_int_wordlist();
}
unsafe fn free_all() {
    // SAFETY: Traverses live buffer list and loaded `first_lang` chain during dictionary teardown.
    unsafe {
        let mut b =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(22).cast::<*mut core::ffi::c_void>();
        while !b.is_null() {
            garray::ga_clear(field(b, OFF_BUF_LANGP));
            b = *field(b, OFF_B_NEXT);
        }
        while !first_lang_get().is_null() {
            let p = first_lang_get();
            first_lang_set((*p).sl_next);
            free(p);
        }
        delete_wordlist();
        clear_repl_pair();
    }
}
unsafe fn reload() {
    unsafe {
        characters::reovim_spell_table_init();
        free_all();
        let mut w =
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(23).cast::<*mut core::ffi::c_void>();
        while !w.is_null() {
            let s = characters::syntax(w);
            if **field::<*const u8>(s, OFF_B_P_SPL) != 0 && *field::<i32>(w, OFF_W_P_SPELL) != 0 {
                reovim_spell_language_parse_direct(w);
                break;
            }
            w = *field(w, OFF_W_NEXT);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native supplies live dictionary/window records and original allocation, regex and storage contracts.
pub unsafe extern "C-unwind" fn $name($($a:$t),*)->$r{unsafe{$inner($($a),*)}}
};}
export!(reovim_spell_dictionary_alloc,alloc,(p:*mut u8)->*mut Slang);
export!(reovim_spell_dictionary_free,free,(p:*mut Slang)->());

/// # Safety
/// Native supplies a live `Slang` pointer on the main editor thread.
pub unsafe extern "C-unwind" fn reovim_spell_dictionary_clear(p: *mut Slang) {
    // SAFETY: Caller passes a live exclusively mutable `Slang`.
    clear_safe(unsafe { &mut *p });
}

/// # Safety
/// Native supplies a live `Slang` pointer on the main editor thread.
pub unsafe extern "C-unwind" fn reovim_spell_dictionary_suggestion_clear(p: *mut Slang) {
    // SAFETY: Caller passes a live exclusively mutable `Slang`.
    clear_suggestion_safe(unsafe { &mut *p });
}

export!(reovim_spell_dictionary_count_word,count_word,(p:*mut Slang,w:*mut u8,n:i32,c:u8)->());
export!(reovim_spell_dictionary_syllable_init,init_syllables,(p:*mut Slang)->i32);
export!(reovim_spell_dictionary_syllables,syllables,(p:*mut Slang,w:*const u8)->i32);
export!(reovim_spell_dictionary_midword_clear,clear_midword,(w:*mut c_void)->());
export!(reovim_spell_dictionary_midword,midword,(p:*mut Slang,w:*mut c_void)->());
export!(reovim_spell_dictionary_region,region,(r:*const u8,n:*const u8)->i32);

/// # Safety
/// Native supplies a live `Slang` and NUL-terminated `w` and `f` C strings.
pub unsafe extern "C-unwind" fn reovim_spell_dictionary_compound(
    p: *mut Slang,
    w: *const u8,
    f: *const u8,
) -> bool {
    // SAFETY: Caller passes a live `Slang` and NUL-terminated `w` and `f`.
    let (slang, word, flags) = unsafe {
        (
            &mut *p,
            core::ffi::CStr::from_ptr(w.cast()).to_bytes(),
            core::ffi::CStr::from_ptr(f.cast()).to_bytes(),
        )
    };
    can_compound_safe(slang, word, flags)
}

/// # Safety
/// Native supplies a live `Slang` and NUL-terminated `f` C string.
pub unsafe extern "C-unwind" fn reovim_spell_dictionary_compound_rule(
    p: *mut Slang,
    f: *const u8,
) -> bool {
    // SAFETY: Caller passes a live `Slang` and NUL-terminated `f`.
    let (slang, flags) = unsafe { (&*p, core::ffi::CStr::from_ptr(f.cast()).to_bytes()) };
    compound_rule_safe(slang, flags)
}
export!(reovim_spell_dictionary_prefix,prefix,(n:i32,i:i32,f:i32,w:*mut u8,p:*mut Slang,r:bool)->i32);
export!(reovim_spell_dictionary_open,open_buffer,()->*mut c_void);
export!(reovim_spell_dictionary_close,close_buffer,(b:*mut c_void)->());
export!(reovim_spell_dictionary_wordlist_name,wordlist_filename,(b:*mut u8)->());
export!(reovim_spell_dictionary_wordlist_delete,delete_wordlist,()->());
export!(reovim_spell_dictionary_free_all,free_all,()->());
export!(reovim_spell_dictionary_reload,reload,()->());

#[cfg(test)]
mod spell_safe_helper_tests {
    use super::{
        SyllableTooLong, compound_pair_matches, encode_latin1_flags_utf8, match_region_code,
        matches_compound_rule, parse_syllable_items,
    };
    use crate::spell_affix::parse_c_atoi_bytes;
    use crate::spell_characters::byte_in_cstr_bytes;
    use crate::spell_file_read::is_spell_add_filename;
    use crate::spell_lookup::cstr_prefix_eq;
    use crate::spell_phonetic::contains_double_caret;
    use crate::spell_wordlist::matches_wordlist_entry;
    use crate::spell_wordtree::cmp_cstr_bytes;

    #[test]
    fn spell_safe_string_and_pattern_helpers() {
        assert!(is_spell_add_filename(b"en.utf-8.add.spl"));
        assert!(!is_spell_add_filename(b"en.utf-8.spl"));
        assert!(!is_spell_add_filename(b"short"));

        assert!(byte_in_cstr_bytes(b"abc", i32::from(b'a')));
        assert!(byte_in_cstr_bytes(b"abc", i32::from(b'c')));
        assert!(!byte_in_cstr_bytes(b"abc", 0));
        assert!(!byte_in_cstr_bytes(b"abc", 256));
        assert!(!byte_in_cstr_bytes(b"", i32::from(b'a')));

        assert!(matches_wordlist_entry(b"hello\n", b"hello"));
        assert!(matches_wordlist_entry(b"hello/!\n", b"hello"));
        assert!(!matches_wordlist_entry(b"hello world\n", b"hello"));
        assert!(!matches_wordlist_entry(b"hell\n", b"hello"));

        assert_eq!(match_region_code(b"usgbcauz", b"us"), 0);
        assert_eq!(match_region_code(b"usgbcauz", b"ca"), 2);
        assert_eq!(match_region_code(b"usgbcauz", b"fr"), 255);
        assert_eq!(match_region_code(b"us", b"u"), 255);

        assert!(compound_pair_matches(b"foobar", 3, b"oo", b"ba"));
        assert!(!compound_pair_matches(b"foobar", 3, b"xx", b"ba"));
        assert!(!compound_pair_matches(b"foobar", 1, b"foo", b"oo"));
        assert!(!compound_pair_matches(b"foobar", 9, b"o", b""));

        assert_eq!(cmp_cstr_bytes(b"abc", b"abd"), -1);
        assert_eq!(cmp_cstr_bytes(b"abc", b"abc"), 0);
        assert_eq!(cmp_cstr_bytes(b"abd", b"abc"), 1);

        assert!(cstr_prefix_eq(b"en_US", b"en_GB", 2));
        assert!(!cstr_prefix_eq(b"en_US", b"fr_FR", 2));
        assert!(cstr_prefix_eq(b"a", b"a", 5));
        assert!(!cstr_prefix_eq(b"a", b"ab", 2));

        assert!(contains_double_caret(b"ab^^cd"));
        assert!(!contains_double_caret(b"a^b^c"));
        assert!(!contains_double_caret(b"^"));

        assert_eq!(parse_c_atoi_bytes(b"  -15x"), -15);
        assert_eq!(parse_c_atoi_bytes(b"+42"), 42);
        assert_eq!(parse_c_atoi_bytes(b"abc"), 0);

        assert!(matches_compound_rule(b"ab/[cd]e", b"a"));
        assert!(matches_compound_rule(b"ab/[cd]e", b"ce"));
        assert!(matches_compound_rule(b"ab/[cd]e", b"de"));
        assert!(!matches_compound_rule(b"ab/[cd]e", b"fe"));
        assert!(!matches_compound_rule(b"ab/[cd]e", b"abc"));
        assert!(matches_compound_rule(b"ab", b""));
        assert!(!matches_compound_rule(b"", b""));
        assert!(matches_compound_rule(b"[ab", b"a"));

        assert_eq!(parse_syllable_items(b"aeiou"), Ok((None, vec![])));
        assert_eq!(
            parse_syllable_items(b"aeiou/ch/sh/"),
            Ok((Some(5), vec![b"ch".as_slice(), b"sh".as_slice()]))
        );
        assert_eq!(
            parse_syllable_items(b"a/012345678901234567890123456789"),
            Err(SyllableTooLong)
        );

        let mut buf = [0xAAu8; 16];
        let n = encode_latin1_flags_utf8(&[b'A', 0x80, 0xFF, b'z'], &mut buf);
        assert_eq!(n, 6);
        assert_eq!(&buf[..n], &[b'A', 0xC2, 0x80, 0xC3, 0xBF, b'z']);
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 3];
        let n_tiny = encode_latin1_flags_utf8(&[b'A', 0xFF], &mut tiny);
        assert_eq!(n_tiny, 1);
        assert_eq!(&tiny[..2], &[b'A', 0]);

        let mut s1 = super::Syllable {
            sy_chars: [0u8; 30],
            sy_len: 2,
        };
        s1.sy_chars[..2].copy_from_slice(b"ch");
        let mut s2 = super::Syllable {
            sy_chars: [0u8; 30],
            sy_len: 3,
        };
        s2.sy_chars[..3].copy_from_slice(b"chr");
        let syls = [s1, s2];
        assert_eq!(super::longest_syllable_prefix_len(b"chrome", &syls), 3);
        assert_eq!(super::longest_syllable_prefix_len(b"chat", &syls), 2);
        assert_eq!(super::longest_syllable_prefix_len(b"dog", &syls), 0);

        let mut fname = [0xAAu8; 32];
        let n = super::format_wordlist_filename(b"/tmp/wl", b"utf-8", &mut fname);
        assert_eq!(&fname[..n], b"/tmp/wl.utf-8.spl");
        assert_eq!(fname[n], 0);
        let mut small = [0xAAu8; 8];
        let ns = super::format_wordlist_filename(b"/tmp/wl", b"utf-8", &mut small);
        assert_eq!(&small[..ns], b"/tmp/wl");
        assert_eq!(small[ns], 0);

        super::clear_repl_pair();
        assert!(super::clone_repl_pair().is_none());
        super::set_repl_pair(b"teh", b"the");
        let (from, to) = super::clone_repl_pair().expect("repl pair set");
        assert_eq!(from, b"teh\0");
        assert_eq!(to, b"the\0");
        super::clear_repl_pair();
        assert!(super::clone_repl_pair().is_none());
    }

    #[test]
    fn syllables_and_midword_partition_work_safely() {
        let mut slang = super::Slang::new();
        slang.sl_syllable = Some(b"aeiou/ch/qu".to_vec());
        assert_eq!(super::init_syllables_safe(&mut slang), 1);
        assert_eq!(slang.sl_syllable.as_deref(), Some(&b"aeiou"[..]));
        assert_eq!(slang.sl_syl_items.len(), 2);
        assert_eq!(super::count_syllables_bytes(&slang, b"quick", false), 2);
        assert_eq!(
            super::count_syllables_bytes(&slang, b"hello world", false),
            1
        );

        let mut ascii = [false; 256];
        let mut mb = Vec::new();
        super::partition_midword_bytes("'-é한\0".as_bytes(), false, &mut ascii, &mut mb);
        assert!(ascii[b'\'' as usize]);
        assert!(ascii[b'-' as usize]);
        assert!(ascii[0xe9]); // 'é' is U+00E9 < 256, 2 bytes in UTF-8
        assert_eq!(mb, "한".as_bytes());
    }

    #[test]
    fn clear_safe_compound_rule_and_zeroed_free_defaults() {
        let mut slang = super::Slang::new();
        slang.sl_comprules = Some(b"ab/[cd]e".to_vec());
        assert!(super::compound_rule_safe(&slang, b"ab"));
        assert!(super::compound_rule_safe(&slang, b"ce"));
        assert!(!super::compound_rule_safe(&slang, b"zz"));

        slang.sl_compmax = 5;
        slang.sl_compminlen = 3;
        slang.sl_compsylmax = 4;
        slang.sl_regions[0] = b'u';
        slang.sl_sugloaded = true;
        slang.sl_sugtime = 42;
        super::reset_rust_fields(&mut slang);
        assert_eq!(slang.sl_compmax, 254);
        assert_eq!(slang.sl_compminlen, 0);
        assert_eq!(slang.sl_compsylmax, 254);
        assert_eq!(slang.sl_regions[0], 0);
        assert!(!slang.sl_sugloaded);
        assert_eq!(slang.sl_sugtime, 0);
        assert!(slang.sl_comprules.is_none());

        let m = crate::regex_types::Match::default();
        assert!(m.prog.is_null());
        assert!(!m.ic);
        let ls = crate::spell_language::LoadState::default();
        assert!(ls.sl_slang.is_null());
        assert_eq!(ls.sl_lang[0], 0);
        let mi = crate::spell_lookup::MatchInfo::default();
        assert!(mi.mi_lp.is_null());
        assert_eq!(mi.mi_fword[0], 0);
    }
}
