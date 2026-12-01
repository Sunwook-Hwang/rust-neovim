// fuzzy.rs: fuzzy matching algorithm and related functions
//
// Portions of this file are adapted from fzy (https://github.com/jhawthorn/fzy)
// Original code:
//   Copyright (c) 2014 John Hawthorn
//   Licensed under the MIT License.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

pub mod retired;

use crate::{
    garray::{ArrayHost, GArray},
    value::mbyte::MbyteHost,
};
use core::{
    ffi::{CStr, c_void},
    mem::MaybeUninit,
    ptr,
};
const MAX: usize = 1024;
#[repr(C)]
pub struct MatchState {
    pub needle_length: i32,
    pub haystack_length: i32,
    pub lower_needle: [i32; MAX],
    pub lower_haystack: [i32; MAX],
    pub bonus: [f64; MAX],
}
#[repr(C)]
pub struct StringMatch {
    pub index: i32,
    pub string: *mut u8,
    pub score: i32,
}
/// `offsetof(buf_T, b_chartab)`.
pub(crate) const BUFFER_CHARTAB: usize = 5592;

#[repr(C)]
pub struct FuzzyHost(pub u8);

impl FuzzyHost {
    #[inline(always)]
    fn values(&self) -> *const crate::value::ValueHost {
        (&raw const crate::value::typval_retired::reovim_value_host).cast()
    }
    #[inline(always)]
    pub(crate) fn arrays(&self) -> *const ArrayHost {
        &raw const crate::foundations::garray_retired::reovim_array_host
    }
    #[inline(always)]
    fn mbyte(&self) -> *const MbyteHost {
        (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
    }
    #[inline(always)]
    fn property(&self) -> crate::unicode::Property {
        crate::value::mbyte::retired::reovim_unicode_property
    }
    #[inline(always)]
    fn breaks(&self) -> crate::grapheme::Break {
        crate::grapheme::utf8proc_grapheme_break_stateful
    }
}

#[inline]
unsafe fn character_at(p: *const u8) -> i32 {
    unsafe {
        if *p < 128 {
            i32::from(*p)
        } else {
            crate::utf8::reovim_utf_ptr2char(p)
        }
    }
}

#[inline]
unsafe fn lowercase_character(h: &FuzzyHost, character: i32) -> i32 {
    unsafe {
        if character < 128
            && *(&raw const crate::startup::globals_retired::cmp_flags).cast::<u32>() & 2 != 0
        {
            if (65..=90).contains(&character) {
                character + 32
            } else {
                character
            }
        } else {
            crate::value::mbyte::reovim_mb_tolower(character, h.mbyte())
        }
    }
}

#[inline]
unsafe fn advance(h: &FuzzyHost, p: *const u8) -> *const u8 {
    unsafe {
        if *p < 128 && *p.add(1) < 128 {
            return p.add(1);
        }
        p.add(crate::grapheme::reovim_cluster_len(
            p,
            0,
            false,
            h.breaks(),
            crate::value::mbyte::MbyteHost::arabic_shaping(),
        ) as usize)
    }
}
#[inline]
unsafe fn advance_decoded(h: &FuzzyHost, p: *const u8, character: i32) -> *const u8 {
    unsafe {
        if *p < 128 && *p.add(1) < 128 {
            return p.add(1);
        }
        let length = crate::utf8::byte_length(p, usize::MAX);
        p.add(crate::grapheme::decoded_cluster::<false>(
            p,
            usize::MAX,
            (length, character),
            h.breaks(),
            crate::value::mbyte::MbyteHost::arabic_shaping(),
        ))
    }
}

fn maximum(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_has_match(
    needle: *const u8,
    haystack: *const u8,
    host: *const FuzzyHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if needle.is_null() || haystack.is_null() || *needle == 0 {
            return 0;
        }
        let mut n = needle;
        let mut p = haystack;
        while *n != 0 {
            let character = character_at(n);
            let mut found = false;
            let mut uppercase = None;
            while *p != 0 {
                let current = character_at(p);
                if character == current
                    || *uppercase.get_or_insert_with(|| {
                        crate::value::mbyte::reovim_mb_toupper(character, h.mbyte())
                    }) == current
                {
                    found = true;
                    p = advance_decoded(h, p, current);
                    break;
                }
                p = advance_decoded(h, p, current);
            }
            if !found {
                return 0;
            }
            n = advance_decoded(h, n, character);
        }
        1
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_compute_bonus_codepoint(
    previous: i32,
    character: i32,
    host: *const FuzzyHost,
) -> f64 {
    unsafe {
        let h = &*host;
        if matches!(character,48..=57|65..=90|97..=122)
            || crate::unicode::reovim_isword(
                character,
                (*(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>())
                    .byte_add(BUFFER_CHARTAB)
                    .cast(),
                h.property(),
            )
        {
            if previous == 47 {
                return 0.9;
            }
            if matches!(previous, 45 | 95 | 32) {
                return 0.8;
            }
            if previous == 46 {
                return 0.6;
            }
            let camel_case = if character < 128
                && previous < 128
                && *(&raw const crate::startup::globals_retired::cmp_flags).cast::<u32>() & 2 != 0
            {
                (65..=90).contains(&character) && (97..=122).contains(&previous)
            } else {
                crate::value::mbyte::reovim_mb_isupper(character, h.mbyte())
                    && crate::value::mbyte::reovim_mb_islower(previous, h.mbyte())
            };
            if camel_case {
                return 0.7;
            }
        }
        0.0
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_setup_match_struct(
    state: *mut MatchState,
    needle: *const u8,
    haystack: *const u8,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        // The same needle is scored against every candidate of a query; decode and
        // lowercase it once and reuse the result while the needle bytes are unchanged.
        let needle_bytes = core::slice::from_raw_parts(needle, crate::garray::string_len(needle));
        let cached = NEEDLE_CACHE.with_borrow(|entries| {
            let Some((_, lowered)) = entries
                .iter()
                .find(|(key, _)| key.as_slice() == needle_bytes)
            else {
                return false;
            };
            (&mut (*state).lower_needle)[..lowered.len()].copy_from_slice(lowered);
            (*state).needle_length = lowered.len() as i32;
            true
        });
        if !cached {
            let mut i = 0;
            let mut p = needle;
            while *p != 0 && i < MAX {
                let character = character_at(p);
                (*state).lower_needle[i] = lowercase_character(h, character);
                i += 1;
                p = advance_decoded(h, p, character);
            }
            (*state).needle_length = i as i32;
            NEEDLE_CACHE.with_borrow_mut(|entries| {
                // A multi-word query alternates its words per candidate; keep a few.
                if entries.len() >= NEEDLE_CACHE_ENTRIES {
                    entries.clear();
                }
                entries.push((
                    needle_bytes.to_vec(),
                    (&(*state).lower_needle)[..i].to_vec(),
                ));
            });
        }
        let mut i = 0;
        let mut p = haystack;
        let mut previous = 47;
        while *p != 0 && i < MAX {
            let character = character_at(p);
            (*state).lower_haystack[i] = lowercase_character(h, character);
            (*state).bonus[i] = reovim_compute_bonus_codepoint(previous, character, h);
            previous = character;
            p = advance_decoded(h, p, character);
            i += 1;
        }
        (*state).haystack_length = i as i32;
    }
}
fn match_row<const FIRST: bool, I: Iterator<Item = (f64, f64)>>(
    needle: i32,
    gap: f64,
    haystack: &[i32],
    bonus: &[f64],
    current_d: &mut [MaybeUninit<f64>],
    current_m: &mut [MaybeUninit<f64>],
    last: I,
) {
    let mut previous_score = f64::NEG_INFINITY;
    let mut previous_d = f64::NEG_INFINITY;
    let mut previous_m = f64::NEG_INFINITY;
    for (j, ((((&character, &bonus), output_d), output_m), (next_d, next_m))) in haystack
        .iter()
        .zip(bonus)
        .zip(current_d)
        .zip(current_m)
        .zip(last)
        .enumerate()
    {
        let matched = needle == character;
        let score = if !matched {
            f64::NEG_INFINITY
        } else if FIRST {
            j as f64 * -0.005 + bonus
        } else if j != 0 {
            maximum(previous_m + bonus, previous_d + 1.0)
        } else {
            f64::NEG_INFINITY
        };
        if !FIRST {
            previous_d = next_d;
            previous_m = next_m;
        }
        output_d.write(score);
        previous_score = if matched {
            maximum(score, previous_score + gap)
        } else {
            previous_score + gap
        };
        output_m.write(previous_score);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_match_row(
    state: *const MatchState,
    row: i32,
    current_d: *mut f64,
    current_m: *mut f64,
    last_d: *const f64,
    last_m: *const f64,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        let _ = h;
        let row = row as usize;
        let count = (*state).haystack_length as usize;
        let needle = *ptr::addr_of!((*state).lower_needle).cast::<i32>().add(row);
        let haystack = core::slice::from_raw_parts(
            ptr::addr_of!((*state).lower_haystack).cast::<i32>(),
            count,
        );
        let bonus = core::slice::from_raw_parts(ptr::addr_of!((*state).bonus).cast::<f64>(), count);
        let current_d =
            core::slice::from_raw_parts_mut(current_d.cast::<MaybeUninit<f64>>(), count);
        let current_m =
            core::slice::from_raw_parts_mut(current_m.cast::<MaybeUninit<f64>>(), count);
        let gap = if row + 1 == (*state).needle_length as usize {
            -0.005
        } else {
            -0.01
        };
        if row == 0 {
            // The first row can alias its uninitialized "last" outputs. Do not form
            // initialized f64 references to those dead native inputs.
            match_row::<true, _>(
                needle,
                gap,
                haystack,
                bonus,
                current_d,
                current_m,
                core::iter::repeat((f64::NEG_INFINITY, f64::NEG_INFINITY)),
            );
        } else {
            match_row::<false, _>(
                needle,
                gap,
                haystack,
                bonus,
                current_d,
                current_m,
                core::slice::from_raw_parts(last_d, count)
                    .iter()
                    .copied()
                    .zip(core::slice::from_raw_parts(last_m, count).iter().copied()),
            );
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_match_positions(
    needle: *const u8,
    haystack: *const u8,
    positions: *mut u32,
    host: *const FuzzyHost,
) -> f64 {
    unsafe {
        let h = &*host;
        if needle.is_null() || haystack.is_null() || *needle == 0 {
            return f64::NEG_INFINITY;
        }
        let mut storage = MaybeUninit::<MatchState>::uninit();
        let state = storage.as_mut_ptr();
        reovim_setup_match_struct(state, needle, haystack, h);
        let n = (*state).needle_length as usize;
        let m = (*state).haystack_length as usize;
        if m > MAX || n > MAX || n > m {
            return f64::NEG_INFINITY;
        }
        if n == m {
            if !positions.is_null() {
                for i in 0..n {
                    *positions.add(i) = i as u32;
                }
            }
            return f64::INFINITY;
        }
        if n > (usize::MAX / core::mem::size_of::<f64>()) / m / 2 {
            return f64::NEG_INFINITY;
        }
        if positions.is_null() {
            match_rows::<false>(state, n, m, positions, h)
        } else {
            match_rows::<true>(state, n, m, positions, h)
        }
    }
}

static FUZZY_PER_CALL_ALLOCS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump fuzzy per-candidate allocation count if `RVI_FUZZY_STATS_PATH` is set.
pub fn dump_fuzzy_stats() {
    if let Ok(path) = std::env::var("RVI_FUZZY_STATS_PATH")
        && !path.is_empty()
    {
        let count = FUZZY_PER_CALL_ALLOCS.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"per_call_allocs\":{count}}}\n"));
    }
}

// Only position reconstruction needs prior rows. Specialize both storage and
// row addressing so score-only consumers retain two rows without backtracking.
unsafe fn match_rows<const POSITIONS: bool>(
    state: *const MatchState,
    n: usize,
    m: usize,
    positions: *mut u32,
    h: &FuzzyHost,
) -> f64 {
    unsafe {
        let rows = if POSITIONS { n } else { n.min(2) };
        let need = m * rows * 2;
        // Reuse one growable DP block across candidates; the DP never calls back into
        // the editor, so the thread-local is not re-entered while borrowed.
        DP_SCRATCH.with_borrow_mut(|scratch| {
            if scratch.len() < need {
                FUZZY_PER_CALL_ALLOCS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                scratch.resize(need, 0.0);
            }
            match_rows_in::<POSITIONS>(state, n, m, rows, positions, scratch.as_mut_ptr(), h)
        })
    }
}

thread_local! {
    static DP_SCRATCH: core::cell::RefCell<Vec<f64>> = const { core::cell::RefCell::new(Vec::new()) };
    static PATTERN_SCRATCH: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
    static NEEDLE_CACHE: core::cell::RefCell<Vec<(Vec<u8>, Vec<i32>)>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

const NEEDLE_CACHE_ENTRIES: usize = 16;

unsafe fn match_rows_in<const POSITIONS: bool>(
    state: *const MatchState,
    n: usize,
    m: usize,
    rows: usize,
    positions: *mut u32,
    block: *mut f64,
    h: &FuzzyHost,
) -> f64 {
    // SAFETY: `block` holds at least `m * rows * 2` f64 slots owned by the caller.
    unsafe {
        let d = block;
        let scores = block.add(m * rows);
        reovim_match_row(state, 0, d, scores, d, scores, h);
        for i in 1..n {
            let current = if POSITIONS { i } else { i & 1 };
            let previous = if POSITIONS { i - 1 } else { (i - 1) & 1 };
            reovim_match_row(
                state,
                i as i32,
                d.add(current * m),
                scores.add(current * m),
                d.add(previous * m),
                scores.add(previous * m),
                h,
            );
        }
        if POSITIONS {
            let mut required = false;
            let mut j = m as isize - 1;
            for i in (0..n).rev() {
                while j >= 0 {
                    let column = j as usize;
                    let end = *d.add(i * m + column);
                    let best = *scores.add(i * m + column);
                    if end != f64::NEG_INFINITY && (required || end == best) {
                        required =
                            i != 0 && column != 0 && best == *d.add((i - 1) * m + column - 1) + 1.0;
                        *positions.add(i) = column as u32;
                        j -= 1;
                        break;
                    }
                    j -= 1;
                }
            }
        }
        let last = if POSITIONS { n - 1 } else { (n - 1) & 1 };
        *scores.add(last * m + m - 1)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match(
    text: *mut u8,
    pattern: *const u8,
    sequence: bool,
    score: *mut i32,
    matches: *mut u32,
    maximum_matches: i32,
    host: *const FuzzyHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut complete = false;
        let mut matched = 0i32;
        *score = 0;
        // Word splitting writes NULs into a private copy of the pattern. Reuse one
        // buffer across candidates instead of an xstrdup/free per call.
        let mut pattern_copy = if sequence {
            Vec::new()
        } else {
            PATTERN_SCRATCH.with_borrow_mut(core::mem::take)
        };
        let saved = if sequence {
            ptr::null_mut()
        } else {
            let len = crate::garray::string_len(pattern);
            pattern_copy.clear();
            if pattern_copy.capacity() < len + 1 {
                FUZZY_PER_CALL_ALLOCS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            pattern_copy.extend_from_slice(core::slice::from_raw_parts(pattern, len + 1));
            pattern_copy.as_mut_ptr()
        };
        let mut word = pattern;
        let mut p = saved;
        loop {
            let mut word_length = 0usize;
            if sequence {
                complete = true;
                let mut cursor = word;
                while *cursor != 0 {
                    word_length += 1;
                    cursor = advance(h, cursor);
                }
            } else {
                while matches!(*p, 32 | 9) {
                    p = p.add(1);
                }
                if *p == 0 {
                    break;
                }
                word = p;
                while *p != 0 && !matches!(character_at(p), 32 | 9) {
                    word_length += 1;
                    p = advance(h, p).cast_mut();
                }
                if *p == 0 {
                    complete = true;
                }
                *p = 0;
            }
            // The native loop checks capacity after writing a complete word. Reject
            // a word which would overflow the caller's position buffer first.
            if word_length > MAX || matched as usize + word_length > maximum_matches.max(0) as usize
            {
                *score = i32::MIN;
                matched = 0;
                break;
            }
            let mut current = i32::MIN;
            if reovim_has_match(word, text, h) != 0 {
                let positions = if matches.is_null() {
                    ptr::null_mut()
                } else {
                    matches.add(matched as usize)
                };
                let weight = reovim_match_positions(word, text, positions, h);
                current = if weight == f64::NEG_INFINITY {
                    i32::MIN + 1
                } else if weight == f64::INFINITY {
                    i32::MAX
                } else if weight < 0.0 {
                    (weight * 1000.0 - 0.5).ceil() as i32
                } else {
                    (weight * 1000.0 + 0.5).floor() as i32
                };
            }
            if current == i32::MIN {
                matched = 0;
                *score = i32::MIN;
                break;
            }
            if current > 0 && *score > i32::MAX - current {
                *score = i32::MAX;
            } else if current < 0 && *score < i32::MIN + 1 - current {
                *score = i32::MIN + 1;
            } else {
                *score += current;
            }
            matched += word_length as i32;
            if complete || matched >= maximum_matches {
                break;
            }
            p = p.add(1);
        }
        if !sequence {
            PATTERN_SCRATCH.with_borrow_mut(|slot| *slot = pattern_copy);
        }
        matched != 0
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str(
    text: *mut u8,
    pattern: *const u8,
    host: *const FuzzyHost,
) -> i32 {
    unsafe {
        let h = &*host;
        if text.is_null() || pattern.is_null() {
            return 0;
        }
        let mut score = i32::MIN;
        // The score-only caller has no use for position reconstruction or storage.
        reovim_fuzzy_match(
            text,
            pattern,
            true,
            &mut score,
            ptr::null_mut(),
            MAX as i32,
            h,
        );
        score
    }
}
thread_local! {
    static MATCH_SCRATCH: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
}
/// The score `matchfuzzypos([text], pattern)` returns, or `None` when `text` does not match.
pub fn match_score(text: &[u8], pattern: &[u8]) -> Option<i64> {
    MATCH_SCRATCH.with_borrow_mut(|buffer| {
        buffer.clear();
        buffer.extend_from_slice(text);
        buffer.push(0);
        let split = buffer.len();
        buffer.extend_from_slice(pattern);
        buffer.push(0);
        let mut score = 0;
        let base = buffer.as_mut_ptr();
        // SAFETY: `buffer` holds both strings NUL-terminated and outlives the call; the kernel
        // only reads `text` and splits a private copy of `pattern`. Null positions select the
        // score-only rows, which compute the same score as `matchfuzzypos`.
        let matched = unsafe {
            reovim_fuzzy_match(
                base,
                base.add(split),
                false,
                &mut score,
                ptr::null_mut(),
                MAX as i32,
                &retired::reovim_fuzzy_host,
            )
        };
        matched.then_some(i64::from(score))
    })
}
fn string_order<const FUNCTIONS: bool>(a: &StringMatch, b: &StringMatch) -> core::cmp::Ordering {
    if FUNCTIONS {
        unsafe {
            let a_special = *a.string == b'<';
            let b_special = *b.string == b'<';
            if a_special != b_special {
                return a_special.cmp(&b_special);
            }
        }
    }
    b.score.cmp(&a.score).then_with(|| a.index.cmp(&b.index))
}
unsafe fn sort_strings<const FUNCTIONS: bool>(matches: *mut StringMatch, count: i32) {
    unsafe {
        if count > 1 {
            let cmp: fn(&StringMatch, &StringMatch) -> core::cmp::Ordering =
                string_order::<FUNCTIONS>;
            core::slice::from_raw_parts_mut(matches, count as usize).sort_unstable_by(cmp);
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str_compare(
    left: *const c_void,
    right: *const c_void,
    host: *const FuzzyHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let _ = h;
        string_order::<false>(&*left.cast::<StringMatch>(), &*right.cast::<StringMatch>()) as i32
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_func_compare(
    left: *const c_void,
    right: *const c_void,
    host: *const FuzzyHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let _ = h;
        string_order::<true>(&*left.cast::<StringMatch>(), &*right.cast::<StringMatch>()) as i32
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str_sort(
    matches: *mut StringMatch,
    count: i32,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        let _ = h;
        sort_strings::<false>(matches, count);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_func_sort(
    matches: *mut StringMatch,
    count: i32,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        let _ = h;
        sort_strings::<true>(matches, count);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzymatches_to_strmatches(
    fuzzy: *mut StringMatch,
    matches: *mut *mut *mut u8,
    count: i32,
    functions: bool,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        if count > 0 {
            *matches =
                crate::codec::allocate(count as usize * core::mem::size_of::<*mut u8>()).cast();
            if functions {
                reovim_fuzzy_match_func_sort(fuzzy, count, h);
            } else {
                reovim_fuzzy_match_str_sort(fuzzy, count, h);
            }
            for i in 0..count as usize {
                *(*matches).add(i) = (*fuzzy.add(i)).string;
            }
        }
        crate::codec::free(fuzzy.cast());
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str_with_pos(
    text: *mut u8,
    pattern: *const u8,
    host: *const FuzzyHost,
) -> *mut GArray {
    unsafe {
        let h = &*host;
        if text.is_null() || pattern.is_null() {
            return ptr::null_mut();
        }
        let mut score = i32::MIN;
        let mut matches = [0u32; MAX];
        if !reovim_fuzzy_match(
            text,
            pattern,
            false,
            &mut score,
            matches.as_mut_ptr(),
            MAX as i32,
            h,
        ) || score == i32::MIN
        {
            return ptr::null_mut();
        }
        let output = crate::codec::allocate(core::mem::size_of::<GArray>()).cast::<GArray>();
        crate::garray::reovim_ga_init(h.arrays(), output, core::mem::size_of::<u32>() as i32, 10);
        let mut p = pattern;
        let mut j = 0;
        while *p != 0 && j < MAX {
            if !matches!(character_at(p), 32 | 9) {
                crate::garray::reovim_ga_grow(h.arrays(), output, 1);
                *(*output).data.cast::<u32>().add((*output).len as usize) = matches[j];
                (*output).len += 1;
                j += 1;
            }
            p = advance(h, p);
        }
        output
    }
}
#[repr(C)]
pub struct Item {
    pub index: i32,
    pub item: *mut crate::value::ListItem,
    pub score: i32,
    pub positions: *mut crate::value::List,
    pub pattern: *mut u8,
    pub text: *mut u8,
    pub allocated: bool,
    pub start: i32,
}
unsafe fn has_prefix(text: *const u8, pattern: *const u8, length: usize) -> bool {
    unsafe {
        for i in 0..length {
            if *text.add(i) != *pattern.add(i) {
                return false;
            }
        }
        true
    }
}
unsafe fn item_order(a: &Item, b: &Item, length: usize) -> core::cmp::Ordering {
    unsafe {
        if a.score != b.score {
            return b.score.cmp(&a.score);
        }
        let exact_a = a.start >= 0 && has_prefix(a.text.add(a.start as usize), a.pattern, length);
        let exact_b = b.start >= 0 && has_prefix(b.text.add(b.start as usize), a.pattern, length);
        exact_b.cmp(&exact_a).then_with(|| a.index.cmp(&b.index))
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_item_compare(
    left: *const c_void,
    right: *const c_void,
    host: *const FuzzyHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let _ = h;
        let a = &*left.cast::<Item>();
        let b = &*right.cast::<Item>();
        item_order(a, b, CStr::from_ptr(a.pattern.cast()).count_bytes()) as i32
    }
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzmatch_str_free(
    matches: *mut StringMatch,
    count: i32,
    _host: *const FuzzyHost,
) {
    unsafe {
        if matches.is_null() {
            return;
        }
        // The C source accidentally indexes count on every iteration. Each owned
        // string must be released exactly once, within the allocation.
        for i in 0..count.max(0) as usize {
            crate::codec::free((*matches.add(i)).string.cast());
        }
        crate::codec::free(matches.cast());
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str_in_line(
    text: *mut *mut u8,
    pattern: *mut u8,
    length: *mut i32,
    position: *mut crate::value::mbyte::Position,
    score: *mut i32,
    host: *const FuzzyHost,
) -> bool {
    unsafe {
        let h = &*host;
        let begin = *text;
        if begin.is_null() || pattern.is_null() {
            return false;
        }
        let end = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_line_end(begin);
        let mut cursor = begin;
        while cursor < end {
            let start = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(cursor);
            if *start == 0 {
                break;
            }
            let stop = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(start);
            let saved = *stop;
            *stop = 0;
            *score = reovim_fuzzy_match_str(start, pattern, h);
            *stop = saved;
            if *score != i32::MIN {
                *length = stop.offset_from(start) as i32;
                *text = start;
                if !position.is_null() {
                    (*position).col += stop.offset_from(begin) as i32;
                }
                return true;
            }
            cursor = stop;
            while *cursor != 0
                && !crate::value::expression::text::retired::entry_vim_iswordc(
                    crate::utf8::reovim_utf_ptr2char(cursor),
                )
            {
                cursor = advance(h, cursor).cast_mut();
            }
        }
        *text = end;
        false
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_search_for_fuzzy_match(
    buffer: *mut c_void,
    position: *mut crate::value::mbyte::Position,
    pattern: *mut u8,
    direction: i32,
    start: *mut crate::value::mbyte::Position,
    length: *mut i32,
    text: *mut *mut u8,
    score: *mut i32,
    host: *const FuzzyHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut current = *position;
        let mut looped = false;
        let whole = crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_mode() == 3;
        let line_count = || {
            ptr::read_unaligned(
                buffer
                    .cast::<u8>()
                    .add(crate::value::abi_types::LINE_COUNT_OFFSET)
                    .cast::<i32>(),
            )
        };
        let end = if buffer
            == *(&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>()
        {
            *start
        } else {
            crate::value::mbyte::Position {
                line: line_count(),
                col: 0,
                extra: 0,
            }
        };
        if whole && (*start).line != (*position).line {
            current.line += direction;
        }
        loop {
            if looped
                && (if whole {
                    current.line == end.line
                } else {
                    current.line == end.line && current.col == end.col && current.extra == end.extra
                })
            {
                break;
            }
            if current.line >= 1 && current.line <= line_count() {
                *text = crate::storage::memline::reovim_ml_get_impl(
                    buffer,
                    current.line,
                    false,
                    (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST).cast(),
                );
                if !whole {
                    *text = (*text).add(current.col as usize);
                }
                if !(*text).is_null() && **text != 0 {
                    if !whole {
                        if reovim_fuzzy_match_str_in_line(
                            text,
                            pattern,
                            length,
                            &mut current,
                            score,
                            h,
                        ) {
                            *position = current;
                            return true;
                        }
                        if looped && current.line == end.line {
                            break;
                        }
                    } else if reovim_fuzzy_match_str(*text, pattern, h) != i32::MIN {
                        *position = current;
                        *length = crate::storage::memline::reovim_ml_get_length(
                            buffer,
                            current.line,
                            (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                                .cast(),
                        );
                        return true;
                    }
                }
            }
            if direction == 1 {
                current.line += 1;
                if current.line > line_count() {
                    if *(&raw mut crate::startup::globals_retired::p_ws).cast::<i32>() != 0 {
                        current.line = 1;
                        looped = true;
                    } else {
                        break;
                    }
                }
            } else {
                current.line -= 1;
                if current.line < 1 {
                    if *(&raw mut crate::startup::globals_retired::p_ws).cast::<i32>() != 0 {
                        current.line = line_count();
                        looped = true;
                    } else {
                        break;
                    }
                }
            }
            current.col = 0;
        }
        false
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_in_list(
    list: *mut crate::value::List,
    pattern: *mut u8,
    sequence: bool,
    key: *const u8,
    callback: *mut crate::value::Callback,
    positions: bool,
    result: *mut crate::value::List,
    maximum_matches: i32,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        use crate::value::*;
        if list.is_null() || (*list).len == 0 {
            return;
        }
        let v = h.values();
        let mut capacity = (*list).len as usize;
        if maximum_matches > 0 {
            capacity = capacity.min(maximum_matches as usize);
        }
        let mut items =
            crate::codec::allocate(capacity * core::mem::size_of::<Item>()).cast::<Item>();
        let mut count = 0usize;
        let mut item = (*list).first;
        let mut matches = [0u32; MAX];
        while !item.is_null() {
            if maximum_matches > 0 && count >= maximum_matches as usize {
                break;
            }
            let value = ptr::addr_of!((*item).value);
            let mut returned = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            let mut text = ptr::null_mut();
            let mut allocated = false;
            if (*value).kind == 2 {
                text = (*value).data.string;
            } else if (*value).kind == 5 && (!key.is_null() || (*callback).kind != 0) {
                if !key.is_null() {
                    text = crate::value::typval_retired::entry_tv_dict_get_string(
                        (*value).data.dict,
                        key,
                        false,
                    );
                } else {
                    let dictionary = (*value).data.dict;
                    (*dictionary).refs += 1;
                    let mut args = [
                        Value {
                            kind: 5,
                            lock: 0,
                            data: Payload { dict: dictionary },
                        },
                        Value {
                            kind: 0,
                            lock: 0,
                            data: Payload { number: 0 },
                        },
                    ];
                    if crate::value::expression::evaluator::reovim_callback_call(
                        crate::host_tables::evaluator(),
                        callback,
                        1,
                        args.as_mut_ptr(),
                        &mut returned,
                    ) && returned.kind == 2
                    {
                        text = returned.data.string;
                        allocated = true;
                    }
                    reovim_tv_dict_unref(v, (*value).data.dict);
                }
            }
            let mut score = 0;
            if !text.is_null()
                && reovim_fuzzy_match(
                    text,
                    pattern,
                    sequence,
                    &mut score,
                    matches.as_mut_ptr(),
                    MAX as i32,
                    h,
                )
            {
                let copy = if allocated {
                    crate::allocation::xstrdup(text)
                } else {
                    text
                };
                let mut matched_positions = ptr::null_mut();
                if positions {
                    matched_positions = reovim_tv_list_alloc(v, -3);
                    let mut p = pattern;
                    let mut j = 0;
                    while *p != 0 && j < MAX {
                        if !matches!(character_at(p), 32 | 9) || sequence {
                            reovim_tv_list_append_number(v, matched_positions, matches[j] as i64);
                            j += 1;
                        }
                        p = advance(h, p).cast_mut();
                    }
                }
                // A text callback can append to the input list. Grow only when the
                // newly visited items exceed the allocation made from its old length.
                if count == capacity {
                    let new_capacity = capacity.saturating_mul(2).max(1);
                    let new_items =
                        crate::codec::allocate(new_capacity * core::mem::size_of::<Item>())
                            .cast::<Item>();
                    ptr::copy_nonoverlapping(items, new_items, count);
                    crate::codec::free(items.cast());
                    items = new_items;
                    capacity = new_capacity;
                }
                items.add(count).write(Item {
                    index: count as i32,
                    item,
                    score,
                    positions: matched_positions,
                    pattern,
                    text: copy,
                    allocated,
                    start: matches[0] as i32,
                });
                count += 1;
            }
            crate::value::typval_retired::entry_tv_clear(&mut returned);
            item = (*item).next;
        }
        if count != 0 {
            let length = CStr::from_ptr(pattern.cast()).count_bytes();
            core::slice::from_raw_parts_mut(items, count)
                .sort_unstable_by(|a, b| item_order(a, b, length));
            let output = if positions {
                (*reovim_tv_list_find(v, result, 0)).value.data.list
            } else {
                result
            };
            for i in 0..count {
                reovim_tv_list_append_tv(v, output, ptr::addr_of!((*(*items.add(i)).item).value));
            }
            if positions {
                let output = (*reovim_tv_list_find(v, result, -2)).value.data.list;
                for i in 0..count {
                    reovim_tv_list_append_list(v, output, (*items.add(i)).positions);
                    (*items.add(i)).positions = ptr::null_mut();
                }
                let output = (*reovim_tv_list_find(v, result, -1)).value.data.list;
                for i in 0..count {
                    reovim_tv_list_append_number(v, output, (*items.add(i)).score as i64);
                }
            }
        }
        for i in 0..count {
            if (*items.add(i)).allocated {
                crate::codec::free((*items.add(i)).text.cast());
            }
            debug_assert!((*items.add(i)).positions.is_null());
        }
        crate::codec::free(items.cast());
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_do_fuzzymatch(
    arguments: *const crate::value::Value,
    result: *mut crate::value::Value,
    positions: bool,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        use crate::value::*;
        let v = h.values();
        if (*arguments).kind != 4 || (*arguments).data.list.is_null() {
            retired::reovim_fuzzy_native_error(
                0,
                if positions {
                    c"matchfuzzypos()".as_ptr().cast()
                } else {
                    c"matchfuzzy()".as_ptr().cast()
                },
                ptr::null(),
            );
            return;
        }
        if (*arguments.add(1)).kind != 2 || (*arguments.add(1)).data.string.is_null() {
            retired::reovim_fuzzy_native_error(
                1,
                crate::value::typval_retired::reovim_value_string(
                    arguments.add(1),
                    ptr::null_mut(),
                    false,
                ),
                ptr::null(),
            );
            return;
        }
        let mut callback = Callback {
            kind: 0,
            data: CallbackPayload {
                pointer: ptr::null_mut(),
            },
        };
        let mut key = ptr::null();
        let mut sequence = false;
        let mut maximum_matches = 0;
        if (*arguments.add(2)).kind != 0 {
            if crate::value::typval_retired::entry_tv_check_for_nonnull_dict_arg(arguments, 2) == 0
            {
                return;
            }
            let dictionary = (*arguments.add(2)).data.dict;
            let entry = reovim_tv_dict_find(v, dictionary, c"key".as_ptr().cast(), -1);
            if !entry.is_null() {
                let value = ptr::addr_of!((*entry).value);
                if (*value).kind != 2
                    || (*value).data.string.is_null()
                    || *(*value).data.string == 0
                {
                    retired::reovim_fuzzy_native_error(
                        2,
                        c"key".as_ptr().cast(),
                        crate::value::typval_retired::reovim_value_string(
                            value,
                            ptr::null_mut(),
                            false,
                        ),
                    );
                    return;
                }
                key = (*value).data.string;
            } else if !reovim_tv_dict_get_callback(
                v,
                dictionary,
                c"text_cb".as_ptr().cast(),
                -1,
                &mut callback,
            ) {
                retired::reovim_fuzzy_native_error(3, c"text_cb".as_ptr().cast(), ptr::null());
                return;
            }
            let entry = reovim_tv_dict_find(v, dictionary, c"limit".as_ptr().cast(), -1);
            if !entry.is_null() {
                if (*entry).value.kind != 1 {
                    retired::reovim_fuzzy_native_error(3, c"limit".as_ptr().cast(), ptr::null());
                    crate::value::typval_retired::entry_callback_free(&mut callback);
                    return;
                }
                maximum_matches =
                    reovim_tv_get_number_chk(v, ptr::addr_of!((*entry).value), ptr::null_mut())
                        as i32;
            }
            sequence =
                !reovim_tv_dict_find(v, dictionary, c"matchseq".as_ptr().cast(), -1).is_null();
        }
        let output = reovim_tv_list_alloc_ret(v, result, if positions { 3 } else { -1 });
        if positions {
            for _ in 0..3 {
                reovim_tv_list_append_list(v, output, reovim_tv_list_alloc(v, -1));
            }
        }
        reovim_fuzzy_match_in_list(
            (*arguments).data.list,
            (*arguments.add(1)).data.string,
            sequence,
            key,
            &mut callback,
            positions,
            output,
            maximum_matches,
            h,
        );
        crate::value::typval_retired::entry_callback_free(&mut callback);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_f_matchfuzzy(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: *mut c_void,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        reovim_do_fuzzymatch(arguments, result, false, h);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_f_matchfuzzypos(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: *mut c_void,
    host: *const FuzzyHost,
) {
    unsafe {
        let h = &*host;
        reovim_do_fuzzymatch(arguments, result, true, h);
    }
}

crate::foundations::layout!(
    reovim_foundations_fuzzy_layout,
    StringMatch {
        index,
        string,
        score
    },
    Item {
        index,
        item,
        score,
        positions,
        pattern,
        text,
        allocated,
        start
    },
    MatchState {
        needle_length,
        haystack_length,
        lower_needle,
        lower_haystack,
        bonus
    }
);
