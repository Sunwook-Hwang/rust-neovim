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

use crate::garray::GArray;
use core::{
    ffi::{CStr, c_void},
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
impl MatchState {
    fn new_zeroed() -> Self {
        Self {
            needle_length: 0,
            haystack_length: 0,
            lower_needle: [0; MAX],
            lower_haystack: [0; MAX],
            bonus: [0.0; MAX],
        }
    }
}
#[repr(C)]
pub struct StringMatch {
    pub index: i32,
    pub string: *mut u8,
    pub score: i32,
}
#[inline(always)]
fn property() -> crate::unicode::Property {
    crate::value::mbyte::retired::reovim_unicode_property
}

/// Host character-classification and case-mapping operations for fuzzy matching.
trait FuzzyCharOps {
    fn arabic_shaping(&self) -> bool;
    fn to_lower(&self, ch: i32) -> i32;
    fn to_upper(&self, ch: i32) -> i32;
    fn is_word(&self, ch: i32) -> bool;
    fn is_upper(&self, ch: i32) -> bool;
    fn is_lower(&self, ch: i32) -> bool;
    /// Cache key for `NEEDLE_CACHE`: every option `to_lower` and cluster boundaries depend on.
    /// `None` when the lowered needle must not be cached.
    fn cache_key(&self) -> Option<(bool, u32)> {
        None
    }
}

struct EditorFuzzyEnv {
    cmp_flags: u32,
    ascii_cmp: bool,
    arabic: bool,
    chartab: [u64; 4],
}

impl EditorFuzzyEnv {
    fn capture() -> Self {
        let cmp_flags = crate::value::mbyte::cmp_flags();
        let chartab = crate::value::window::host::curbuf_live()
            .expect("live curbuf")
            .read(reovim_state::typed_refs::buf::CHARTAB);
        Self {
            cmp_flags,
            ascii_cmp: (cmp_flags & 2) != 0,
            arabic: crate::value::mbyte::arabic_shaping(),
            chartab,
        }
    }
}

impl FuzzyCharOps for EditorFuzzyEnv {
    #[inline]
    fn arabic_shaping(&self) -> bool {
        self.arabic
    }
    #[inline]
    fn to_lower(&self, ch: i32) -> i32 {
        if ch < 128 && self.ascii_cmp {
            if (65..=90).contains(&ch) { ch + 32 } else { ch }
        } else {
            crate::value::mbyte::reovim_mb_tolower(ch)
        }
    }
    #[inline]
    fn to_upper(&self, ch: i32) -> i32 {
        crate::value::mbyte::reovim_mb_toupper(ch)
    }
    #[inline]
    fn is_word(&self, ch: i32) -> bool {
        if matches!(ch, 48..=57 | 65..=90 | 97..=122) {
            return true;
        }
        crate::unicode::isword_with(ch, &self.chartab, |c| {
            // SAFETY: property() returns the registered utf_class function pointer.
            unsafe { property()(c) }
        })
    }
    #[inline]
    fn is_upper(&self, ch: i32) -> bool {
        if ch < 128 && self.ascii_cmp {
            (65..=90).contains(&ch)
        } else {
            crate::value::mbyte::reovim_mb_isupper(ch)
        }
    }
    #[inline]
    fn is_lower(&self, ch: i32) -> bool {
        if ch < 128 && self.ascii_cmp {
            (97..=122).contains(&ch)
        } else {
            crate::value::mbyte::reovim_mb_islower(ch)
        }
    }
    #[inline]
    fn cache_key(&self) -> Option<(bool, u32)> {
        // Without the internal tables, case mapping follows the C locale (`:language`).
        (self.cmp_flags & crate::value::mbyte::CMP_INTERNAL != 0)
            .then_some((self.arabic, self.cmp_flags))
    }
}

#[inline]
fn cluster_len(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first < 128 && (bytes.len() == 1 || bytes[1] < 128) {
        return 1;
    }
    crate::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .max(1)
}

#[inline]
fn maximum(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}

fn decode_fuzzy_char(bytes: &[u8]) -> Option<(usize, i32)> {
    let &first = bytes.first()?;
    if first < 0x80 {
        Some((1, i32::from(first)))
    } else {
        let (len, ch) = crate::render::decode_bounded_slice(bytes).unwrap_or((1, i32::from(first)));
        Some((len.max(1), ch))
    }
}

/// Decodes the base codepoint of the next grapheme cluster and returns `(base_codepoint, rest)`.
/// Shared by `has_match_with`, `prepare_match_state`, and word scanning so grapheme boundaries
/// (combining marks, ZWJ sequences, Arabic shaping) are always interpreted identically.
#[inline]
fn next_cluster_char(bytes: &[u8], arabic: bool) -> Option<(i32, &[u8])> {
    let (_, ch) = decode_fuzzy_char(bytes)?;
    let step = cluster_len(bytes, arabic);
    Some((ch, &bytes[step..]))
}

/// Returns `true` if every grapheme cluster base codepoint in `needle` appears in `haystack`
/// in order, matching either exact codepoint or `to_upper(needle_char)`.
pub fn has_match_with(
    needle: &[u8],
    haystack: &[u8],
    arabic: bool,
    to_upper: impl Fn(i32) -> i32,
) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut n = needle;
    let mut h = haystack;
    while let Some((character, n_rest)) = next_cluster_char(n, arabic) {
        let mut found = false;
        let mut uppercase = None;
        while let Some((current, h_rest)) = next_cluster_char(h, arabic) {
            h = h_rest;
            if character == current
                || *uppercase.get_or_insert_with(|| to_upper(character)) == current
            {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
        n = n_rest;
    }
    true
}

fn compute_bonus_codepoint_with(previous: i32, character: i32, env: &impl FuzzyCharOps) -> f64 {
    if env.is_word(character) {
        if previous == b'/' as i32 {
            return 0.9;
        }
        if matches!(previous, 45 | 95 | 32) {
            return 0.8;
        }
        if previous == b'.' as i32 {
            return 0.6;
        }
        if env.is_upper(character) && env.is_lower(previous) {
            return 0.7;
        }
    }
    0.0
}

fn prepare_match_state(
    state: &mut MatchState,
    needle: &[u8],
    haystack: &[u8],
    env: &impl FuzzyCharOps,
) {
    let arabic = env.arabic_shaping();
    let cache_key = env.cache_key();
    let cached = cache_key.is_some_and(|flags| {
        NEEDLE_CACHE.with_borrow(|entries| {
            let Some(entry) = entries
                .iter()
                .find(|e| e.flags == flags && e.raw.as_slice() == needle)
            else {
                return false;
            };
            state.lower_needle[..entry.lowered.len()].copy_from_slice(&entry.lowered);
            state.needle_length = entry.lowered.len() as i32;
            true
        })
    });
    if !cached {
        let mut i = 0;
        let mut rest = needle;
        while let Some((character, next)) = next_cluster_char(rest, arabic) {
            if i >= MAX {
                break;
            }
            state.lower_needle[i] = env.to_lower(character);
            i += 1;
            rest = next;
        }
        state.needle_length = i as i32;
        if let Some(flags) = cache_key {
            NEEDLE_CACHE.with_borrow_mut(|entries| {
                // A multi-word query alternates its words per candidate; keep a few.
                if entries.len() >= NEEDLE_CACHE_ENTRIES {
                    entries.clear();
                }
                entries.push(NeedleCacheEntry {
                    flags,
                    raw: needle.to_vec(),
                    lowered: state.lower_needle[..i].to_vec(),
                });
            });
        }
    }
    let mut i = 0;
    let mut rest = haystack;
    let mut previous = b'/' as i32;
    while let Some((character, next)) = next_cluster_char(rest, arabic) {
        if i >= MAX {
            break;
        }
        state.lower_haystack[i] = env.to_lower(character);
        state.bonus[i] = compute_bonus_codepoint_with(previous, character, env);
        previous = character;
        rest = next;
        i += 1;
    }
    state.haystack_length = i as i32;
}

fn match_row<const FIRST: bool, I: Iterator<Item = (f64, f64)>>(
    needle: i32,
    gap: f64,
    haystack: &[i32],
    bonus: &[f64],
    current_d: &mut [f64],
    current_m: &mut [f64],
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
        *output_d = score;
        previous_score = if matched {
            maximum(score, previous_score + gap)
        } else {
            previous_score + gap
        };
        *output_m = previous_score;
    }
}

fn match_row_slice(
    state: &MatchState,
    row: usize,
    current_d: &mut [f64],
    current_m: &mut [f64],
    last: Option<(&[f64], &[f64])>,
) {
    let count = state.haystack_length as usize;
    let needle = state.lower_needle[row];
    let haystack = &state.lower_haystack[..count];
    let bonus = &state.bonus[..count];
    let gap = if row + 1 == state.needle_length as usize {
        -0.005
    } else {
        -0.01
    };
    match last {
        None => match_row::<true, _>(
            needle,
            gap,
            haystack,
            bonus,
            &mut current_d[..count],
            &mut current_m[..count],
            core::iter::repeat((f64::NEG_INFINITY, f64::NEG_INFINITY)),
        ),
        Some((last_d, last_m)) => match_row::<false, _>(
            needle,
            gap,
            haystack,
            bonus,
            &mut current_d[..count],
            &mut current_m[..count],
            last_d[..count]
                .iter()
                .copied()
                .zip(last_m[..count].iter().copied()),
        ),
    }
}

fn match_positions_with(
    needle: &[u8],
    haystack: &[u8],
    positions: Option<&mut [u32]>,
    env: &impl FuzzyCharOps,
) -> f64 {
    if needle.is_empty() {
        return f64::NEG_INFINITY;
    }
    let mut state = MatchState::new_zeroed();
    prepare_match_state(&mut state, needle, haystack, env);
    let n = state.needle_length as usize;
    let m = state.haystack_length as usize;
    if m > MAX || n > MAX || n > m {
        return f64::NEG_INFINITY;
    }
    if n == m {
        if let Some(pos) = positions {
            for (i, slot) in pos.iter_mut().take(n).enumerate() {
                *slot = i as u32;
            }
        }
        return f64::INFINITY;
    }
    if n > (usize::MAX / core::mem::size_of::<f64>()) / m / 2 {
        return f64::NEG_INFINITY;
    }
    if positions.is_some() {
        match_rows::<true>(&state, n, m, positions)
    } else {
        match_rows::<false>(&state, n, m, None)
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
fn match_rows<const POSITIONS: bool>(
    state: &MatchState,
    n: usize,
    m: usize,
    positions: Option<&mut [u32]>,
) -> f64 {
    let rows = if POSITIONS { n } else { n.min(2) };
    let need = m * rows * 2;
    // Reuse one growable DP block across candidates; the DP never calls back into
    // the editor, so the thread-local is not re-entered while borrowed.
    DP_SCRATCH.with_borrow_mut(|scratch| {
        if scratch.len() < need {
            FUZZY_PER_CALL_ALLOCS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            scratch.resize(need, 0.0);
        }
        match_rows_in::<POSITIONS>(state, n, m, rows, positions, &mut scratch[..need])
    })
}

struct NeedleCacheEntry {
    flags: (bool, u32),
    raw: Vec<u8>,
    lowered: Vec<i32>,
}

thread_local! {
    static DP_SCRATCH: core::cell::RefCell<Vec<f64>> = const { core::cell::RefCell::new(Vec::new()) };
    static NEEDLE_CACHE: core::cell::RefCell<Vec<NeedleCacheEntry>> =
        const { core::cell::RefCell::new(Vec::new()) };
}

const NEEDLE_CACHE_ENTRIES: usize = 16;

fn backtrack_positions(d: &[f64], scores: &[f64], n: usize, m: usize, positions: &mut [u32]) {
    let mut required = false;
    let mut j = m as isize - 1;
    for i in (0..n).rev() {
        while j >= 0 {
            let column = j as usize;
            let end = d[i * m + column];
            let best = scores[i * m + column];
            if end != f64::NEG_INFINITY && (required || end == best) {
                required = i != 0 && column != 0 && best == d[(i - 1) * m + column - 1] + 1.0;
                positions[i] = column as u32;
                j -= 1;
                break;
            }
            j -= 1;
        }
    }
}

fn match_rows_in<const POSITIONS: bool>(
    state: &MatchState,
    n: usize,
    m: usize,
    rows: usize,
    positions: Option<&mut [u32]>,
    block: &mut [f64],
) -> f64 {
    let (d, scores) = block.split_at_mut(m * rows);
    match_row_slice(state, 0, &mut d[..m], &mut scores[..m], None);
    for i in 1..n {
        let current = if POSITIONS { i } else { i & 1 };
        let previous = if POSITIONS { i - 1 } else { (i - 1) & 1 };
        let (prev_d, cur_d) = split_two_rows(d, m, previous, current);
        let (prev_m, cur_m) = split_two_rows(scores, m, previous, current);
        match_row_slice(state, i, cur_d, cur_m, Some((prev_d, prev_m)));
    }
    if POSITIONS && let Some(pos) = positions {
        backtrack_positions(d, scores, n, m, pos);
    }
    let last = if POSITIONS { n - 1 } else { (n - 1) & 1 };
    scores[last * m + m - 1]
}

#[inline]
fn split_two_rows(
    buf: &mut [f64],
    m: usize,
    previous: usize,
    current: usize,
) -> (&[f64], &mut [f64]) {
    debug_assert_ne!(previous, current);
    if previous < current {
        let (left, right) = buf.split_at_mut(current * m);
        (&left[previous * m..(previous + 1) * m], &mut right[..m])
    } else {
        let (left, right) = buf.split_at_mut(previous * m);
        (&right[..m], &mut left[current * m..(current + 1) * m])
    }
}

fn weight_to_score(weight: f64) -> i32 {
    if weight == f64::NEG_INFINITY {
        i32::MIN + 1
    } else if weight == f64::INFINITY {
        i32::MAX
    } else if weight < 0.0 {
        (weight * 1000.0 - 0.5).ceil() as i32
    } else {
        (weight * 1000.0 + 0.5).floor() as i32
    }
}

/// Core Safe Rust fuzzy matcher on UTF-8 byte slices.
///
/// Returns `(matched, score, matched_positions_count)`.
fn fuzzy_match_bytes(
    text: &[u8],
    pattern: &[u8],
    sequence: bool,
    mut matches: Option<&mut [u32]>,
    maximum_matches: usize,
    env: &impl FuzzyCharOps,
) -> (bool, i32, usize) {
    let arabic = env.arabic_shaping();
    let mut score = 0i32;
    let mut matched = 0usize;
    let mut rest = pattern;
    loop {
        let (word, word_length, complete) = if sequence {
            let mut len = 0usize;
            let mut cursor = rest;
            while !cursor.is_empty() {
                len += 1;
                let step = cluster_len(cursor, arabic);
                cursor = &cursor[step..];
            }
            (rest, len, true)
        } else {
            while let Some(&b) = rest.first() {
                if matches!(b, b' ' | b'\t') {
                    rest = &rest[1..];
                } else {
                    break;
                }
            }
            if rest.is_empty() {
                break;
            }
            let word_start = rest;
            let mut word_bytes = 0usize;
            let mut len = 0usize;
            while let Some(&b) = rest.first() {
                if matches!(b, b' ' | b'\t') {
                    break;
                }
                len += 1;
                let step = cluster_len(rest, arabic);
                word_bytes += step;
                rest = &rest[step..];
            }
            let done = rest.is_empty();
            (&word_start[..word_bytes], len, done)
        };
        // fzy's setup_match_struct scores only the first MAX chars of a word.
        let word_length = word_length.min(MAX);
        let current = if has_match_with(word, text, arabic, |c| env.to_upper(c)) {
            let score = match matches.as_deref_mut().map(|m| &mut m[matched..]) {
                // The words together may be longer than `matches`: every word is still scored,
                // the positions that do not fit are dropped.
                Some(room) if room.len() < word_length => {
                    let mut all = vec![0; word_length];
                    let score = match_positions_with(word, text, Some(&mut all), env);
                    room.copy_from_slice(&all[..room.len()]);
                    score
                }
                Some(room) => match_positions_with(word, text, Some(&mut room[..word_length]), env),
                None => match_positions_with(word, text, None, env),
            };
            weight_to_score(score)
        } else {
            i32::MIN
        };
        if current == i32::MIN {
            return (false, i32::MIN, 0);
        }
        score = accumulate_fuzzy_score(score, current);
        matched = (matched + word_length).min(maximum_matches);
        if complete || matched >= maximum_matches {
            break;
        }
    }
    (matched != 0, score, matched)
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
) -> bool {
    // SAFETY: Caller passes valid NUL-terminated `text`/`pattern`, writable `score`, and
    // if `matches` is non-null, space for `maximum_matches.max(0)` `u32` positions.
    unsafe {
        let max_matches = maximum_matches.max(0) as usize;
        let text_bytes = CStr::from_ptr(text.cast()).to_bytes();
        let pattern_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        let matches_slice = if matches.is_null() {
            None
        } else {
            Some(core::slice::from_raw_parts_mut(matches, max_matches))
        };
        let env = EditorFuzzyEnv::capture();
        let (ok, total, _) = fuzzy_match_bytes(
            text_bytes,
            pattern_bytes,
            sequence,
            matches_slice,
            max_matches,
            &env,
        );
        *score = total;
        ok
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzy_match_str(text: *mut u8, pattern: *const u8) -> i32 {
    if text.is_null() || pattern.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid NUL-terminated `text` and `pattern` C strings.
    unsafe {
        let text_bytes = CStr::from_ptr(text.cast()).to_bytes();
        let pattern_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        let env = EditorFuzzyEnv::capture();
        let (ok, score, _) = fuzzy_match_bytes(text_bytes, pattern_bytes, true, None, MAX, &env);
        if ok { score } else { i32::MIN }
    }
}
#[inline]
fn accumulate_fuzzy_score(total: i32, current: i32) -> i32 {
    if current > 0 && total > i32::MAX - current {
        i32::MAX
    } else if current < 0 && total < i32::MIN + 1 - current {
        i32::MIN + 1
    } else {
        total + current
    }
}

#[inline]
fn compare_string_match_keys(
    functions: bool,
    a_special: bool,
    a_score: i32,
    a_index: i32,
    b_special: bool,
    b_score: i32,
    b_index: i32,
) -> core::cmp::Ordering {
    if functions && a_special != b_special {
        return a_special.cmp(&b_special);
    }
    b_score.cmp(&a_score).then_with(|| a_index.cmp(&b_index))
}

fn string_order<const FUNCTIONS: bool>(a: &StringMatch, b: &StringMatch) -> core::cmp::Ordering {
    let (a_special, b_special) = if FUNCTIONS {
        // SAFETY: `StringMatch::string` is a valid NUL-terminated string pointer.
        unsafe { (*a.string == b'<', *b.string == b'<') }
    } else {
        (false, false)
    };
    compare_string_match_keys(
        FUNCTIONS, a_special, a.score, a.index, b_special, b.score, b.index,
    )
}
fn sort_string_matches(slice: &mut [StringMatch], functions: bool) {
    if slice.len() > 1 {
        if functions {
            slice.sort_unstable_by(string_order::<true>);
        } else {
            slice.sort_unstable_by(string_order::<false>);
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzzymatches_to_strmatches(
    fuzzy: *mut StringMatch,
    matches: *mut *mut *mut u8,
    count: i32,
    functions: bool,
) {
    // SAFETY: Caller passes an owned `fuzzy` array of `count` `StringMatch` items and writable `matches`.
    unsafe {
        if count > 0 {
            let n = count as usize;
            let dst = crate::codec::allocate(n * core::mem::size_of::<*mut u8>()).cast::<*mut u8>();
            *matches = dst;
            let src = core::slice::from_raw_parts_mut(fuzzy, n);
            sort_string_matches(src, functions);
            for (i, item) in src.iter().enumerate() {
                *dst.add(i) = item.string;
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
) -> *mut GArray {
    if text.is_null() || pattern.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes valid NUL-terminated `text` and `pattern` C strings.
    let (text_bytes, pattern_bytes) = unsafe {
        (
            CStr::from_ptr(text.cast()).to_bytes(),
            CStr::from_ptr(pattern.cast()).to_bytes(),
        )
    };
    let Some(positions) = fuzzy_match_str_positions(text_bytes, pattern_bytes) else {
        return ptr::null_mut();
    };
    // SAFETY: `output` is a fresh `GArray` of `u32` grown to hold `positions.len()` more items.
    unsafe {
        let output = crate::codec::allocate(core::mem::size_of::<GArray>()).cast::<GArray>();
        crate::garray::reovim_ga_init(output, core::mem::size_of::<u32>() as i32, 10);
        if !positions.is_empty() {
            crate::garray::reovim_ga_grow(output, positions.len() as i32);
            let dst = core::slice::from_raw_parts_mut(
                (*output).data.cast::<u32>().add((*output).len as usize),
                positions.len(),
            );
            dst.copy_from_slice(&positions);
            (*output).len += positions.len() as i32;
        }
        output
    }
}

/// Safe `fuzzy_match_str_with_pos`: byte-character positions of `pattern` matched in
/// `text`, or `None` when `pattern` does not fuzzy-match `text`.
pub fn fuzzy_match_str_positions(text: &[u8], pattern: &[u8]) -> Option<Vec<u32>> {
    let mut matches = [0u32; MAX];
    let env = EditorFuzzyEnv::capture();
    let (ok, score, matched) =
        fuzzy_match_bytes(text, pattern, false, Some(&mut matches), MAX, &env);
    (ok && score != i32::MIN).then(|| matches[..matched].to_vec())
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
fn compare_fuzzy_items(
    score_a: i32,
    index_a: i32,
    exact_a: bool,
    score_b: i32,
    index_b: i32,
    exact_b: bool,
) -> core::cmp::Ordering {
    if score_a != score_b {
        return score_b.cmp(&score_a);
    }
    exact_b.cmp(&exact_a).then_with(|| index_a.cmp(&index_b))
}

pub(super) fn item_order(a: &Item, b: &Item, length: usize) -> core::cmp::Ordering {
    // SAFETY: `a.pattern` has `length` readable bytes and non-negative `start` points within NUL-terminated `text`.
    let (exact_a, exact_b) = unsafe {
        let pattern = core::slice::from_raw_parts(a.pattern, length);
        let exact_a = a.start >= 0
            && CStr::from_ptr(a.text.add(a.start as usize).cast())
                .to_bytes()
                .starts_with(pattern);
        let exact_b = b.start >= 0
            && CStr::from_ptr(b.text.add(b.start as usize).cast())
                .to_bytes()
                .starts_with(pattern);
        (exact_a, exact_b)
    };
    compare_fuzzy_items(a.score, a.index, exact_a, b.score, b.index, exact_b)
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_fuzmatch_str_free(matches: *mut StringMatch, count: i32) {
    // SAFETY: Caller passes null or an owned `matches` array of `count` heap-allocated `StringMatch` items.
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
) -> bool {
    // SAFETY: Caller passes valid out pointers and NUL-terminated `*text` and `pattern`.
    unsafe {
        let begin = *text;
        if begin.is_null() || pattern.is_null() {
            return false;
        }
        let pattern_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        let env = EditorFuzzyEnv::capture();
        let end = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_line_end(begin);
        let mut cursor = begin;
        while cursor < end {
            let start = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_start(cursor);
            if *start == 0 {
                break;
            }
            let stop = crate::upcalls_l5_input::reovim_upcall_l5i_compl_find_word_end(start);
            let word_len = stop.offset_from(start).max(0) as usize;
            let word_slice = core::slice::from_raw_parts(start, word_len);
            let (ok, word_score, _) =
                fuzzy_match_bytes(word_slice, pattern_bytes, true, None, MAX, &env);
            *score = if ok { word_score } else { i32::MIN };
            if *score != i32::MIN {
                *length = word_len as i32;
                *text = start;
                if !position.is_null() {
                    (*position).col += stop.offset_from(begin) as i32;
                }
                return true;
            }
            cursor = stop;
            let mut rem = CStr::from_ptr(cursor.cast()).to_bytes();
            while let Some((_, ch)) = decode_fuzzy_char(rem) {
                if crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_iswordc(ch) {
                    break;
                }
                let step = cluster_len(rem, env.arabic_shaping());
                cursor = cursor.add(step);
                rem = &rem[step..];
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
) -> bool {
    // SAFETY: Caller passes a live `buffer`, valid `Position`/`length`/`text`/`score` pointers, and NUL-terminated `pattern`.
    unsafe {
        let mut current = *position;
        let mut looped = false;
        let whole = crate::upcalls_l5_input::reovim_upcall_l5i_compl_ctrl_x_mode() == 3;
        let line_count =
            reovim_state::typed_refs::LiveBuffer::from_raw(buffer).map_or(0, |b| b.line_count());
        let end = if crate::value::window::host::curbuf_live().is_some_and(|b| b.as_ptr() == buffer)
        {
            *start
        } else {
            crate::value::mbyte::Position {
                line: line_count,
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
            if current.line >= 1 && current.line <= line_count {
                *text = crate::storage::memline::reovim_ml_get_impl(buffer, current.line, false);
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
                        ) {
                            *position = current;
                            return true;
                        }
                        if looped && current.line == end.line {
                            break;
                        }
                    } else if reovim_fuzzy_match_str(*text, pattern) != i32::MIN {
                        *position = current;
                        *length =
                            crate::storage::memline::reovim_ml_get_length(buffer, current.line);
                        return true;
                    }
                }
            }
            if direction == 1 {
                current.line += 1;
                if current.line > line_count {
                    if reovim_base::option_values::WRAPSCAN.get() {
                        current.line = 1;
                        looped = true;
                    } else {
                        break;
                    }
                }
            } else {
                current.line -= 1;
                if current.line < 1 {
                    if reovim_base::option_values::WRAPSCAN.get() {
                        current.line = line_count;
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
) {
    // SAFETY: Caller provides valid Vim list/pattern/callback/result pointers.
    unsafe {
        use crate::value::*;
        if list.is_null() || (*list).len == 0 {
            return;
        }
        let mut capacity = (*list).len as usize;
        if maximum_matches > 0 {
            capacity = capacity.min(maximum_matches as usize);
        }
        let pattern_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
        let mut items: Vec<Item> = Vec::with_capacity(capacity);
        let mut item = (*list).first;
        let mut matches = [0u32; MAX];
        while !item.is_null() {
            if maximum_matches > 0 && items.len() >= maximum_matches as usize {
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
                    if let Some(dictionary) = dictionary.as_mut() {
                        dictionary.refs += 1;
                    }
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
                    if crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                        callback,
                        1,
                        args.as_mut_ptr(),
                        &mut returned,
                    ) && returned.kind == 2
                    {
                        text = returned.data.string;
                        allocated = true;
                    }
                    reovim_tv_dict_unref((*value).data.dict);
                }
            }
            if !text.is_null() {
                let text_bytes = CStr::from_ptr(text.cast()).to_bytes();
                let env = EditorFuzzyEnv::capture();
                let (ok, score, matched) = fuzzy_match_bytes(
                    text_bytes,
                    pattern_bytes,
                    sequence,
                    Some(&mut matches),
                    MAX,
                    &env,
                );
                if ok {
                    let copy = if allocated {
                        crate::allocation::xstrdup(text)
                    } else {
                        text
                    };
                    let mut matched_positions = ptr::null_mut();
                    if positions {
                        matched_positions = reovim_tv_list_alloc(-3);
                        for &pos in &matches[..matched] {
                            reovim_tv_list_append_number(matched_positions, pos as i64);
                        }
                    }
                    items.push(Item {
                        index: items.len() as i32,
                        item,
                        score,
                        positions: matched_positions,
                        pattern,
                        text: copy,
                        allocated,
                        start: matches[0] as i32,
                    });
                }
            }
            crate::value::typval_retired::entry_tv_clear(&mut returned);
            item = (*item).next;
        }
        if !items.is_empty() {
            let length = pattern_bytes.len();
            items.sort_unstable_by(|a, b| item_order(a, b, length));
            let output = if positions {
                (*reovim_tv_list_find(result, 0)).value.data.list
            } else {
                result
            };
            for entry in &items {
                reovim_tv_list_append_tv(output, ptr::addr_of!((*entry.item).value));
            }
            if positions {
                let output = (*reovim_tv_list_find(result, -2)).value.data.list;
                for entry in &mut items {
                    reovim_tv_list_append_list(output, entry.positions);
                    entry.positions = ptr::null_mut();
                }
                let output = (*reovim_tv_list_find(result, -1)).value.data.list;
                for entry in &items {
                    reovim_tv_list_append_number(output, entry.score as i64);
                }
            }
        }
        for entry in &items {
            if entry.allocated {
                crate::codec::free(entry.text.cast());
            }
            debug_assert!(entry.positions.is_null());
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_do_fuzzymatch(
    arguments: *const crate::value::Value,
    result: *mut crate::value::Value,
    positions: bool,
) {
    // SAFETY: Caller passes valid Vimscript `arguments` array and writable `result` value.
    unsafe {
        use crate::value::*;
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
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_tv_check_nonnull_dict(arguments, 2) == 0
            {
                return;
            }
            let dictionary = (*arguments.add(2)).data.dict;
            let entry = reovim_tv_dict_find(dictionary, c"key".as_ptr().cast(), -1);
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
                dictionary,
                c"text_cb".as_ptr().cast(),
                -1,
                &mut callback,
            ) {
                retired::reovim_fuzzy_native_error(3, c"text_cb".as_ptr().cast(), ptr::null());
                return;
            }
            let entry = reovim_tv_dict_find(dictionary, c"limit".as_ptr().cast(), -1);
            if !entry.is_null() {
                if (*entry).value.kind != 1 {
                    retired::reovim_fuzzy_native_error(3, c"limit".as_ptr().cast(), ptr::null());
                    crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut callback);
                    return;
                }
                maximum_matches =
                    reovim_tv_get_number_chk(ptr::addr_of!((*entry).value), ptr::null_mut()) as i32;
            }
            sequence = !reovim_tv_dict_find(dictionary, c"matchseq".as_ptr().cast(), -1).is_null();
        }
        let output = reovim_tv_list_alloc_ret(result, if positions { 3 } else { -1 });
        if positions {
            for _ in 0..3 {
                reovim_tv_list_append_list(output, reovim_tv_list_alloc(-1));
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
        );
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(&mut callback);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_f_matchfuzzy(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: *mut c_void,
) {
    // SAFETY: Caller forwards valid Vimscript builtin `arguments` and `result` pointers.
    unsafe {
        reovim_do_fuzzymatch(arguments, result, false);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_f_matchfuzzypos(
    arguments: *mut crate::value::Value,
    result: *mut crate::value::Value,
    _data: *mut c_void,
) {
    // SAFETY: Caller forwards valid Vimscript builtin `arguments` and `result` pointers.
    unsafe {
        reovim_do_fuzzymatch(arguments, result, true);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backtrack_positions_recovers_consecutive_match() {
        // 2-char needle matched at columns 1, 2 in a 4-char haystack.
        let neg = f64::NEG_INFINITY;
        let d = [
            neg, 0.8, neg, neg, // row 0: match at col 1
            neg, neg, 1.8, neg, // row 1: consecutive match at col 2 (0.8 + 1.0)
        ];
        let scores = [
            neg, 0.8, 0.79, 0.78, // row 0 best
            neg, neg, 1.8, 1.795, // row 1 best
        ];
        let mut positions = [0u32; 2];
        backtrack_positions(&d, &scores, 2, 4, &mut positions);
        assert_eq!(positions, [1, 2]);
    }

    #[test]
    fn backtrack_positions_prefers_best_non_consecutive_match() {
        let neg = f64::NEG_INFINITY;
        let d = [
            0.9, neg, 0.2, neg, // row 0: match at col 0 or col 2
            neg, neg, neg, 1.5, // row 1: match at col 3 (not consecutive with col 2)
        ];
        let scores = [
            0.9, 0.89, 0.88, 0.87, // row 0 best stays 0.9 from col 0
            neg, neg, neg, 1.5, // row 1 best at col 3
        ];
        let mut positions = [0u32; 2];
        backtrack_positions(&d, &scores, 2, 4, &mut positions);
        assert_eq!(positions, [0, 3]);
    }

    #[test]
    fn compare_fuzzy_items_orders_by_score_then_exact_then_index() {
        use core::cmp::Ordering;
        assert_eq!(
            compare_fuzzy_items(100, 1, false, 50, 0, true),
            Ordering::Less
        );
        assert_eq!(
            compare_fuzzy_items(50, 0, true, 100, 1, false),
            Ordering::Greater
        );
        // Same score: exact prefix match wins.
        assert_eq!(
            compare_fuzzy_items(80, 5, true, 80, 1, false),
            Ordering::Less
        );
        assert_eq!(
            compare_fuzzy_items(80, 1, false, 80, 5, true),
            Ordering::Greater
        );
        // Same score and exactness: lower index wins.
        assert_eq!(
            compare_fuzzy_items(80, 1, true, 80, 5, true),
            Ordering::Less
        );
        assert_eq!(
            compare_fuzzy_items(80, 3, false, 80, 3, false),
            Ordering::Equal
        );
    }

    #[test]
    fn accumulate_fuzzy_score_saturates_within_neovim_bounds() {
        assert_eq!(accumulate_fuzzy_score(10, 25), 35);
        assert_eq!(accumulate_fuzzy_score(i32::MAX - 5, 10), i32::MAX);
        assert_eq!(accumulate_fuzzy_score(i32::MIN + 5, -10), i32::MIN + 1);
        assert_eq!(accumulate_fuzzy_score(0, -100), -100);
    }

    #[test]
    fn compare_string_match_keys_sorts_special_functions_last() {
        use core::cmp::Ordering;
        assert_eq!(
            compare_string_match_keys(true, false, 10, 1, true, 999, 0),
            Ordering::Less
        );
        assert_eq!(
            compare_string_match_keys(true, true, 999, 0, false, 10, 1),
            Ordering::Greater
        );
        // Non-function mode ignores special `<...>` prefix.
        assert_eq!(
            compare_string_match_keys(false, true, 999, 0, false, 10, 1),
            Ordering::Less
        );
        // Tie-breaker by ascending index.
        assert_eq!(
            compare_string_match_keys(false, false, 50, 2, false, 50, 7),
            Ordering::Less
        );
    }

    #[test]
    fn has_match_with_handles_case_order_and_utf8() {
        let to_upper = |c: i32| {
            char::from_u32(c as u32)
                .and_then(|ch| ch.to_uppercase().next())
                .map_or(c, |ch| ch as i32)
        };
        assert!(!super::has_match_with(b"", b"abc", false, to_upper));
        assert!(super::has_match_with(b"fb", b"FooBar", false, to_upper));
        assert!(super::has_match_with(b"FB", b"FooBar", false, to_upper));
        assert!(!super::has_match_with(b"FB", b"foobar", false, to_upper));
        assert!(!super::has_match_with(b"bf", b"FooBar", false, to_upper));
        assert!(super::has_match_with(
            "한글".as_bytes(),
            "a한b글c".as_bytes(),
            false,
            to_upper
        ));
        // Bug #45: grapheme-cluster consistency for combining marks and ZWJ sequences.
        assert!(!super::has_match_with(
            "\u{0301}".as_bytes(),
            "a\u{0301}b".as_bytes(),
            false,
            to_upper
        ));
        assert!(super::has_match_with(
            "\u{0301}".as_bytes(),
            "\u{0301}b".as_bytes(),
            false,
            to_upper
        ));
        assert!(super::has_match_with(
            "a\u{0301}".as_bytes(),
            "ab".as_bytes(),
            false,
            to_upper
        ));
        assert!(super::has_match_with(
            "a\u{0302}b".as_bytes(),
            "a\u{0301}b".as_bytes(),
            false,
            to_upper
        ));
        assert!(!super::has_match_with(
            "\u{0300}".as_bytes(),
            "a\u{0301}\u{0300}b".as_bytes(),
            false,
            to_upper
        ));
        assert!(!super::has_match_with(
            "👩".as_bytes(),
            "a👨\u{200d}👩b".as_bytes(),
            false,
            to_upper
        ));
    }

    #[test]
    fn fuzzy_match_bytes_combining_marks_and_zwj_bug45() {
        let env = TestFuzzyEnv;
        let mut pos = [0u32; 8];
        // Bug #45: combining mark alone must not match base+combining or leak i32::MIN+1
        let (ok, score, count) = fuzzy_match_bytes(
            "a\u{0301}b".as_bytes(),
            "\u{0301}".as_bytes(),
            false,
            Some(&mut pos),
            8,
            &env,
        );
        assert!(!ok);
        assert_eq!(score, i32::MIN);
        assert_eq!(count, 0);

        // Leading standalone combining mark matches at cluster 0
        let (ok, score, count) = fuzzy_match_bytes(
            "\u{0301}b".as_bytes(),
            "\u{0301}".as_bytes(),
            false,
            Some(&mut pos),
            8,
            &env,
        );
        assert!(ok);
        assert_eq!(count, 1);
        assert_eq!(pos[0], 0);
        assert!(score > i32::MIN + 1);

        // Combining mark in needle matches plain base in haystack
        let (ok, _, count) = fuzzy_match_bytes(
            b"ab",
            "a\u{0301}".as_bytes(),
            false,
            Some(&mut pos),
            8,
            &env,
        );
        assert!(ok);
        assert_eq!(count, 1);
        assert_eq!(pos[0], 0);

        // Different combining marks on same base match as full exact-length match
        let (ok, score, count) = fuzzy_match_bytes(
            "a\u{0301}b".as_bytes(),
            "a\u{0302}b".as_bytes(),
            false,
            Some(&mut pos),
            8,
            &env,
        );
        assert!(ok);
        assert_eq!(score, i32::MAX);
        assert_eq!(count, 2);
        assert_eq!(&pos[..2], &[0, 1]);
    }

    struct TestFuzzyEnv;
    impl FuzzyCharOps for TestFuzzyEnv {
        fn arabic_shaping(&self) -> bool {
            false
        }
        fn to_lower(&self, ch: i32) -> i32 {
            char::from_u32(ch as u32)
                .and_then(|c| c.to_lowercase().next())
                .map_or(ch, |c| c as i32)
        }
        fn to_upper(&self, ch: i32) -> i32 {
            char::from_u32(ch as u32)
                .and_then(|c| c.to_uppercase().next())
                .map_or(ch, |c| c as i32)
        }
        fn is_word(&self, ch: i32) -> bool {
            char::from_u32(ch as u32).is_some_and(|c| c.is_alphanumeric() || c == '_')
        }
        fn is_upper(&self, ch: i32) -> bool {
            char::from_u32(ch as u32).is_some_and(char::is_uppercase)
        }
        fn is_lower(&self, ch: i32) -> bool {
            char::from_u32(ch as u32).is_some_and(char::is_lowercase)
        }
    }

    #[test]
    fn compute_bonus_codepoint_scores_boundaries_and_camel_case() {
        let env = TestFuzzyEnv;
        assert_eq!(
            compute_bonus_codepoint_with(b'/' as i32, b'a' as i32, &env),
            0.9
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'-' as i32, b'a' as i32, &env),
            0.8
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'_' as i32, b'a' as i32, &env),
            0.8
        );
        assert_eq!(
            compute_bonus_codepoint_with(b' ' as i32, b'a' as i32, &env),
            0.8
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'.' as i32, b'a' as i32, &env),
            0.6
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'a' as i32, b'B' as i32, &env),
            0.7
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'a' as i32, b'b' as i32, &env),
            0.0
        );
        assert_eq!(
            compute_bonus_codepoint_with(b'/' as i32, b'!' as i32, &env),
            0.0
        );
    }

    #[test]
    fn match_positions_with_exact_consecutive_and_boundary_scores() {
        let env = TestFuzzyEnv;
        let mut pos = [0u32; 8];
        // Exact length match returns INFINITY and sequential positions.
        assert_eq!(
            match_positions_with(b"abc", b"abc", Some(&mut pos[..3]), &env),
            f64::INFINITY
        );
        assert_eq!(&pos[..3], &[0, 1, 2]);
        // Empty needle or needle longer than haystack returns NEG_INFINITY.
        assert_eq!(
            match_positions_with(b"", b"abc", None, &env),
            f64::NEG_INFINITY
        );
        assert_eq!(
            match_positions_with(b"abcd", b"abc", None, &env),
            f64::NEG_INFINITY
        );
        // Word boundary match prefers "foo_bar" at [0, 4] over earlier non-boundary.
        let score_boundary = match_positions_with(b"fb", b"foo_bar", Some(&mut pos[..2]), &env);
        assert!(score_boundary.is_finite());
        assert_eq!(&pos[..2], &[0, 4]);
        let score_mid = match_positions_with(b"fb", b"afxbz", None, &env);
        assert!(score_boundary > score_mid);
    }

    #[test]
    fn fuzzy_match_bytes_handles_multiword_sequence_and_limits() {
        let env = TestFuzzyEnv;
        let mut pos = [0u32; 16];
        // Multi-word (sequence = false) matches each space/tab-separated word.
        let (ok, score, count) = fuzzy_match_bytes(
            b"src/fuzzy_match.rs",
            b"fuzz  rs",
            false,
            Some(&mut pos),
            16,
            &env,
        );
        assert!(ok);
        assert!(score > 0);
        assert_eq!(count, 6);
        assert_eq!(&pos[..6], &[4, 5, 6, 7, 16, 17]);

        // Whitespace-only pattern in multi-word mode does not match.
        let (ok_ws, score_ws, count_ws) =
            fuzzy_match_bytes(b"abc", b"  \t ", false, None, 16, &env);
        assert!(!ok_ws);
        assert_eq!(score_ws, 0);
        assert_eq!(count_ws, 0);

        // Sequence mode requires literal space to appear in haystack.
        let (ok_seq, score_seq, _) =
            fuzzy_match_bytes(b"foo_bar", b"foo bar", true, None, 16, &env);
        assert!(!ok_seq);
        assert_eq!(score_seq, i32::MIN);

        // Exceeding maximum_matches fails cleanly.
        let (ok_cap, score_cap, count_cap) =
            fuzzy_match_bytes(b"abcdef", b"abc", false, Some(&mut pos[..2]), 2, &env);
        assert!(!ok_cap);
        assert_eq!(score_cap, i32::MIN);
        assert_eq!(count_cap, 0);

        // Combining grapheme cluster counts as one cluster position.
        let text = "a\u{0301}b".as_bytes();
        let (ok_u, _, count_u) = fuzzy_match_bytes(text, b"b", false, Some(&mut pos), 16, &env);
        assert!(ok_u);
        assert_eq!(count_u, 1);
        assert_eq!(pos[0], 1);
    }
}
