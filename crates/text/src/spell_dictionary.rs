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
use core::{ffi::c_void, mem, ptr};
use reovim_base::allocation;
use reovim_base::{
    garray::{self, GArray},
    grapheme::{self, utf8proc_grapheme_break_stateful},
    hash::reovim_hash_hash,
    hashtab, render, text,
};
use std::sync::Mutex;

const BUF_SIZE: usize = 12752;

#[allow(non_upper_case_globals)]
pub static first_lang: AtomicPtr<Slang> = AtomicPtr::new(ptr::null_mut());

#[allow(non_upper_case_globals)]
pub static int_wordlist: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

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
pub(crate) fn int_wordlist_get() -> *mut u8 {
    int_wordlist.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn int_wordlist_set(p: *mut u8) {
    int_wordlist.store(p, Ordering::Relaxed);
}

#[inline]
pub(crate) fn int_wordlist_take() -> *mut u8 {
    int_wordlist.swap(ptr::null_mut(), Ordering::Relaxed)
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

// Reuse the first scalar only within this live cluster; never cache option state.
unsafe fn character_length(p: *const u8) -> (i32, usize) {
    unsafe {
        let decoded = render::decode_bounded(p, usize::MAX).unwrap();
        let length = grapheme::decoded_cluster::<false>(
            p,
            usize::MAX,
            decoded,
            utf8proc_grapheme_break_stateful,
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(25).cast::<i32>() != 0
                && *crate::upcalls::reovim_upcall_l2_undo_global_ptr(26).cast::<i32>() == 0,
        );
        (decoded.1, length)
    }
}
pub unsafe fn field<T>(p: *const c_void, n: usize) -> *mut T {
    // SAFETY: caller supplies a valid struct pointer and known field byte offset.
    unsafe { p.cast::<u8>().add(n).cast_mut().cast() }
}
unsafe fn free_slot<T>(p: *mut *mut T) {
    unsafe {
        allocation::xfree((*p).cast());
        *p = ptr::null_mut();
    }
}
unsafe fn alloc(lang: *mut u8) -> *mut Slang {
    unsafe {
        let p = allocation::reovim_xcalloc(1, mem::size_of::<Slang>()).cast::<Slang>();
        if !lang.is_null() {
            (*p).sl_name = allocation::reovim_xstrdup(lang);
        }
        garray::ga_init(&mut (*p).sl_rep, mem::size_of::<FromTo>() as i32, 10);
        garray::ga_init(&mut (*p).sl_repsal, mem::size_of::<FromTo>() as i32, 10);
        (*p).sl_compmax = 254;
        (*p).sl_compsylmax = 254;
        hashtab::reovim_hash_init(&mut (*p).sl_wordcount);
        p
    }
}
unsafe fn free_fromto(p: *mut FromTo) {
    // SAFETY: caller guarantees `p` points to a valid `FromTo` entry.
    unsafe {
        allocation::xfree((*p).ft_from.cast());
        allocation::xfree((*p).ft_to.cast());
    }
}
unsafe fn free_sal(p: *mut SalItem) {
    // SAFETY: caller guarantees `p` points to a valid `SalItem` entry.
    unsafe {
        let free = allocation::xfree;
        free((*p).sm_lead.cast());
        free((*p).sm_to.cast());
        free((*p).sm_lead_w.cast());
        free((*p).sm_oneof_w.cast());
        free((*p).sm_to_w.cast());
    }
}
unsafe fn clear_deep<T, F: FnMut(*mut T)>(g: *mut GArray, mut free: F) {
    // SAFETY: caller guarantees `g` points to a valid growarray of `T`.
    unsafe {
        if !(*g).data.is_null() {
            let mut i = 0;
            while i < (*g).len {
                free((*g).data.cast::<T>().add(i as usize));
                i += 1;
            }
        }
        garray::ga_clear(g);
    }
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
unsafe fn clear_suggestion(p: *mut Slang) {
    unsafe {
        free_slot(&mut (*p).sl_sbyts);
        free_slot(&mut (*p).sl_sidxs);
        close_buffer((*p).sl_sugbuf);
        (*p).sl_sugbuf = ptr::null_mut();
        (*p).sl_sugloaded = false;
        (*p).sl_sugtime = 0;
    }
}
unsafe fn clear(p: *mut Slang) {
    unsafe {
        free_slot(&mut (*p).sl_fbyts);
        free_slot(&mut (*p).sl_kbyts);
        free_slot(&mut (*p).sl_pbyts);
        free_slot(&mut (*p).sl_fidxs);
        free_slot(&mut (*p).sl_kidxs);
        free_slot(&mut (*p).sl_pidxs);
        clear_deep(&mut (*p).sl_rep, |x| free_fromto(x));
        clear_deep(&mut (*p).sl_repsal, |x| free_fromto(x));
        if (*p).sl_sofo {
            clear_deep::<*mut c_void, _>(&mut (*p).sl_sal, |x| allocation::xfree(*x));
        } else {
            clear_deep(&mut (*p).sl_sal, |x| free_sal(x));
        }
        let mut i = 0;
        while i < (*p).sl_prefixcnt {
            regex_free_program(*(*p).sl_prefprog.add(i as usize));
            i += 1;
        }
        (*p).sl_prefixcnt = 0;
        free_slot(&mut (*p).sl_prefprog);
        free_slot(&mut (*p).sl_info);
        free_slot(&mut (*p).sl_midword);
        regex_free_program((*p).sl_compprog);
        (*p).sl_compprog = ptr::null_mut();
        free_slot(&mut (*p).sl_comprules);
        free_slot(&mut (*p).sl_compstartflags);
        free_slot(&mut (*p).sl_compallflags);
        free_slot(&mut (*p).sl_syllable);
        garray::ga_clear(&mut (*p).sl_syl_items);
        garray::ga_clear_strings(&mut (*p).sl_comppat);
        hashtab::reovim_hash_clear_all(&mut (*p).sl_wordcount, 2);
        hashtab::reovim_hash_init(&mut (*p).sl_wordcount);
        hashtab::reovim_hash_clear_all(&mut (*p).sl_map_hash, 0);
        clear_suggestion(p);
        (*p).sl_compmax = 254;
        (*p).sl_compminlen = 0;
        (*p).sl_compsylmax = 254;
        (*p).sl_regions[0] = 0;
    }
}
unsafe fn free(p: *mut Slang) {
    unsafe {
        allocation::xfree((*p).sl_name.cast());
        allocation::xfree((*p).sl_fname.cast());
        clear(p);
        allocation::xfree(p.cast());
    }
}
unsafe fn count_word(p: *mut Slang, word: *mut u8, len: i32, count: u8) {
    unsafe {
        let mut bytes = [0; 254];
        let key = if len == -1 {
            word
        } else if len >= 254 {
            return;
        } else {
            ptr::copy_nonoverlapping(word, bytes.as_mut_ptr(), len as usize);
            bytes[len as usize] = 0;
            bytes.as_mut_ptr()
        };
        let hash = reovim_hash_hash(key);
        let size = text::length(key);
        let table = &mut (*p).sl_wordcount;
        let item = hashtab::reovim_hash_lookup_host(table.array, table.mask, key, size, hash);
        if (*item).key.is_null() || (*item).key == hashtab::removed() {
            let record = allocation::reovim_xmalloc(2 + size + 1).cast::<u8>();
            ptr::copy_nonoverlapping(key, record.add(2), size + 1);
            *record.cast::<u16>() = count.into();
            hashtab::reovim_hash_add_item_full(table, item, record.add(2), hash);
        } else {
            let c = (*item).key.sub(2).cast_mut().cast::<u16>();
            *c = (*c).wrapping_add(count.into());
            if *c < u16::from(count) {
                *c = u16::MAX;
            }
        }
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
unsafe fn init_syllables(p: *mut Slang) -> i32 {
    unsafe {
        garray::ga_init(&mut (*p).sl_syl_items, mem::size_of::<Syllable>() as i32, 4);
        let raw = core::ffi::CStr::from_ptr((*p).sl_syllable.cast()).to_bytes();
        let Ok((first_slash, items)) = parse_syllable_items(raw) else {
            return -2;
        };
        for item in items {
            let a = &mut (*p).sl_syl_items;
            garray::ga_grow(a, 1);
            let syl = a.data.cast::<Syllable>().add(a.len as usize);
            a.len += 1;
            ptr::copy_nonoverlapping(item.as_ptr(), (*syl).sy_chars.as_mut_ptr(), item.len());
            (*syl).sy_chars[item.len()] = 0;
            (*syl).sy_len = item.len() as i32;
        }
        if let Some(slash) = first_slash {
            *(*p).sl_syllable.add(slash) = 0;
        }
        1
    }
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

unsafe fn syllables(p: *mut Slang, word: *const u8) -> i32 {
    unsafe {
        if (*p).sl_syllable.is_null() {
            return 0;
        }
        let mut count = 0;
        let mut skip = false;
        let mut s = word;
        while *s != 0 {
            if *s == b' ' {
                s = s.add(1);
                count = 0;
                continue;
            }
            let remaining = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
            let syl_items = if (*p).sl_syl_items.len > 0 && !(*p).sl_syl_items.data.is_null() {
                core::slice::from_raw_parts(
                    (*p).sl_syl_items.data.cast::<Syllable>(),
                    (*p).sl_syl_items.len as usize,
                )
            } else {
                &[]
            };
            let mut length = longest_syllable_prefix_len(remaining, syl_items) as i32;
            if length != 0 {
                count += 1;
                skip = false;
            } else {
                let (c, len) = character_length(s);
                length = len as i32;
                if !characters::utf8_contains_codepoint(
                    core::ffi::CStr::from_ptr((*p).sl_syllable.cast()).to_bytes(),
                    c,
                ) {
                    skip = false;
                } else if !skip {
                    count += 1;
                    skip = true;
                }
            }
            s = s.add(length as usize);
        }
        count
    }
}
unsafe fn clear_midword(w: *mut c_void) {
    unsafe {
        let s = characters::syntax(w);
        ptr::write_bytes(field::<bool>(s, OFF_B_SPELL_ISMW), false as u8, 256);
        free_slot::<u8>(field(s, OFF_B_SPELL_ISMW_MB));
    }
}
unsafe fn midword(p: *mut Slang, w: *mut c_void) {
    unsafe {
        if (*p).sl_midword.is_null() {
            return;
        }
        let mut s = (*p).sl_midword;
        while *s != 0 {
            let (code, len) = character_length(s);
            let end = s.add(len);
            let syntax = characters::syntax(w);
            if code < 256 && len <= 2 {
                *field::<bool>(syntax, OFF_B_SPELL_ISMW).add(code as usize) = true;
            } else {
                let slot = field::<*mut u8>(syntax, OFF_B_SPELL_ISMW_MB);
                if (*slot).is_null() {
                    *slot = allocation::reovim_xmemdupz(s.cast(), len).cast();
                } else {
                    let n = text::length(*slot);
                    let new = allocation::reovim_xstrnsave(*slot, n + len);
                    allocation::xfree((*slot).cast());
                    *slot = new;
                    ptr::copy_nonoverlapping(s, new.add(n), len);
                    *new.add(n + len) = 0;
                }
            }
            s = end;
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
unsafe fn compound_pattern(p: *mut u8, length: i32, a: *mut GArray) -> bool {
    unsafe {
        let word = core::ffi::CStr::from_ptr(p.cast()).to_bytes();
        let split = length as usize;
        let mut i = 0;
        while i + 1 < (*a).len {
            let strings = (*a).data.cast::<*mut u8>();
            let left_pat = core::ffi::CStr::from_ptr((*strings.add(i as usize)).cast()).to_bytes();
            let right_pat =
                core::ffi::CStr::from_ptr((*strings.add(i as usize + 1)).cast()).to_bytes();
            if compound_pair_matches(word, split, left_pat, right_pat) {
                return true;
            }
            i += 2;
        }
        false
    }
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

unsafe fn can_compound(p: *mut Slang, word: *const u8, flags: *const u8) -> bool {
    unsafe {
        if (*p).sl_compprog.is_null() {
            return false;
        }
        let flag_bytes = core::ffi::CStr::from_ptr(flags.cast()).to_bytes();
        let mut encoded = [0u8; 508];
        let _ = encode_latin1_flags_utf8(flag_bytes, &mut encoded);
        if !regex_exec_program(&mut (*p).sl_compprog, false, encoded.as_ptr(), 0) {
            return false;
        }
        if (*p).sl_compsylmax < 254 && syllables(p, word) > (*p).sl_compsylmax {
            return (flag_bytes.len() as i32) < (*p).sl_compmax;
        }
        true
    }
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
unsafe fn compound_rule(slang: *mut Slang, flags: *const u8) -> bool {
    unsafe {
        let comprules = core::ffi::CStr::from_ptr((*slang).sl_comprules.cast()).to_bytes();
        let flag_bytes = core::ffi::CStr::from_ptr(flags.cast()).to_bytes();
        matches_compound_rule(comprules, flag_bytes)
    }
}
unsafe fn prefix(
    total: i32,
    index: i32,
    flags: i32,
    word: *mut u8,
    p: *mut Slang,
    required: bool,
) -> i32 {
    unsafe {
        let id = ((flags as u32) >> 24) as i32;
        let mut count = total - 1;
        while count >= 0 {
            let value = *(*p).sl_pidxs.add((index + count) as usize);
            count -= 1;
            if id != value & 255 || (flags & 0x100 != 0 && value & 0x0200_0000 != 0) {
                continue;
            }
            let prog = (*p)
                .sl_prefprog
                .add((((value as u32) >> 8) & 0xffff) as usize);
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
    // SAFETY: Caller supplies a 4096-byte writable buffer and valid NUL-terminated wordlist/encoding pointers.
    unsafe {
        let base_ptr = int_wordlist_get();
        let base = if base_ptr.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(base_ptr.cast()).to_bytes()
        };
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
    // SAFETY: `int_wordlist` holds an `xmalloc`-allocated NUL-terminated path or null.
    unsafe {
        let wl = int_wordlist_get();
        if wl.is_null() {
            return;
        }
        let mut file = [0; 4096];
        os_remove(wl);
        wordlist_filename(file.as_mut_ptr());
        os_remove(file.as_ptr());
        let old = int_wordlist_take();
        allocation::xfree(old.cast());
    }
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
export!(reovim_spell_dictionary_fromto_free,free_fromto,(p:*mut FromTo)->());
export!(reovim_spell_dictionary_sal_free,free_sal,(p:*mut SalItem)->());
export!(reovim_spell_dictionary_clear,clear,(p:*mut Slang)->());
export!(reovim_spell_dictionary_suggestion_clear,clear_suggestion,(p:*mut Slang)->());
export!(reovim_spell_dictionary_count_word,count_word,(p:*mut Slang,w:*mut u8,n:i32,c:u8)->());
export!(reovim_spell_dictionary_syllable_init,init_syllables,(p:*mut Slang)->i32);
export!(reovim_spell_dictionary_syllables,syllables,(p:*mut Slang,w:*const u8)->i32);
export!(reovim_spell_dictionary_midword_clear,clear_midword,(w:*mut c_void)->());
export!(reovim_spell_dictionary_midword,midword,(p:*mut Slang,w:*mut c_void)->());
export!(reovim_spell_dictionary_region,region,(r:*const u8,n:*const u8)->i32);
export!(reovim_spell_dictionary_compound_pattern,compound_pattern,(p:*mut u8,n:i32,a:*mut GArray)->bool);
export!(reovim_spell_dictionary_compound,can_compound,(p:*mut Slang,w:*const u8,f:*const u8)->bool);
export!(reovim_spell_dictionary_compound_rule,compound_rule,(p:*mut Slang,f:*const u8)->bool);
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
}
