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

use crate::message::{FormatArg, semsg_fmt};
use crate::value::list_walk::ListWalk;
use crate::value::mbyte::CharacterKey;
use crate::value::{Callback, DICT, Value, ValueRef, ValueView};
use core::ffi::CStr;
use reovim_base::errors;
const MAX: usize = 1024;
struct MatchState {
    needle_length: i32,
    haystack_length: i32,
    lower_needle: [i32; MAX],
    lower_haystack: [i32; MAX],
    bonus: [f64; MAX],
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
    fn cache_key(&self) -> Option<CharacterKey> {
        None
    }
}

struct EditorFuzzyEnv {
    characters: Option<CharacterKey>,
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
            characters: CharacterKey::now(),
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
        crate::unicode::isword_with(ch, &self.chartab, crate::utf8proc::unicode_property_bits)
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
    fn cache_key(&self) -> Option<CharacterKey> {
        self.characters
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

/// `(j * SCORE_GAP_LEADING) + match_bonus[j]`. The compiler of nvim makes one instruction of it that
/// rounds once where the processor has one, always on arm64. The last bit decides which of two equally
/// good places is taken, so this has to round as often.
#[inline]
fn gap_and_bonus(leading: f64, bonus: f64) -> f64 {
    if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
        leading.mul_add(-0.005, bonus)
    } else {
        leading * -0.005 + bonus
    }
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
            gap_and_bonus(j as f64, bonus)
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
    flags: CharacterKey,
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

/// How well `text` matches `pattern`; `None` when it does not.
pub fn fuzzy_score(text: &[u8], pattern: &[u8]) -> Option<i32> {
    let env = EditorFuzzyEnv::capture();
    let (ok, score, _) = fuzzy_match_bytes(text, pattern, true, None, MAX, &env);
    (ok && score != i32::MIN).then_some(score)
}
/// Whether each word of `pattern` matches `text`. The places of the matched characters go to
/// `positions`, as many as it has room for.
pub fn fuzzy_match_words(text: &[u8], pattern: &[u8], positions: &mut [u32]) -> bool {
    let room = positions.len();
    let env = EditorFuzzyEnv::capture();
    fuzzy_match_bytes(text, pattern, false, Some(positions), room, &env).0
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

/// What the places of a fuzzy match depend on besides the two texts: the characters, and which of
/// them are in words of the current buffer. `None`: they must not be kept.
pub fn match_key() -> Option<(CharacterKey, [u64; 4])> {
    let chartab =
        crate::value::window::host::curbuf_live()?.read(reovim_state::typed_refs::buf::CHARTAB);
    Some((CharacterKey::now()?, chartab))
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
/// How well one text matched, and where its positions are among those of all matches.
struct Matched {
    score: i32,
    exact: bool,
    positions: core::ops::Range<usize>,
}
struct ListMatchItem {
    index: i32,
    /// A copy, because the callback may change the list; it goes to the result.
    value: Value,
    matched: Matched,
}

/// The matches found so far, and what they are matched with.
struct ListMatcher<'a> {
    pattern: &'a [u8],
    sequence: bool,
    items: Vec<ListMatchItem>,
    positions: Vec<u32>,
    /// The positions of the last text. As in nvim, a match behind the first 1024 characters of a text
    /// sets none, so those of the text before it are given again.
    places: [u32; MAX],
}
impl ListMatcher<'_> {
    fn score(&mut self, text: &[u8]) -> Option<Matched> {
        let env = EditorFuzzyEnv::capture();
        let (ok, score, count) = fuzzy_match_bytes(
            text,
            self.pattern,
            self.sequence,
            Some(&mut self.places),
            MAX,
            &env,
        );
        ok.then(|| {
            let from = self.positions.len();
            self.positions.extend_from_slice(&self.places[..count]);
            Matched {
                score,
                exact: text
                    .get(self.places[0] as usize..)
                    .is_some_and(|tail| tail.starts_with(self.pattern)),
                positions: from..self.positions.len(),
            }
        })
    }

    fn keep(&mut self, value: Value, matched: Matched) {
        let index = self.items.len() as i32;
        self.items.push(ListMatchItem {
            index,
            value,
            matched,
        });
    }
}

/// Where the text of a Dictionary comes from.
enum TextOf {
    Key(Vec<u8>),
    Callback(Callback),
    /// Only the Strings of the list are matched.
    Nothing,
}

/// Matches the items of `list`, until there are `limit` matches when that is positive.
fn match_items(matcher: &mut ListMatcher<'_>, list: &Value, text_of: &TextOf, limit: i32) {
    // The callback may change the list.
    let Some(mut walk) = ListWalk::new(list) else {
        return;
    };
    while limit <= 0 || matcher.items.len() < limit as usize {
        let Some(value) = walk.step_to_new() else {
            break;
        };
        if let Value::Text(..) = value {
            let score = |text: &CStr| matcher.score(text.to_bytes());
            if let Some(matched) = value.as_text().and_then(score) {
                matcher.keep(value, matched);
            }
            continue;
        }
        if value.kind() != DICT {
            continue;
        }
        match text_of {
            TextOf::Key(key) => {
                let text = value.as_dict().and_then(|dict| dict.find_value(key));
                let matched = text.and_then(|text| {
                    matcher.score(text.str_bytes(&mut [0; 65]).unwrap_or_default())
                });
                if let Some(matched) = matched {
                    matcher.keep(value, matched);
                }
            }
            TextOf::Callback(callback) => {
                let mut arguments = [value, Value::unknown()];
                let mut returned = Value::unknown();
                let called = crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                    callback,
                    &mut arguments,
                    &mut returned,
                );
                let matched = match returned.view() {
                    ValueView::Text(_) if called => returned
                        .as_text()
                        .and_then(|text| matcher.score(text.to_bytes())),
                    _ => None,
                };
                if let Some(matched) = matched {
                    let [value, _] = arguments;
                    matcher.keep(value, matched);
                }
            }
            _ => {}
        }
    }
}

/// The third argument of matchfuzzy(): where the texts are, 'limit', and whether 'matchseq' is there.
/// `None` after an error message.
fn match_options(options: &Value) -> Option<(TextOf, i32, bool)> {
    if !crate::value::arg_check::ArgType::NonNullDict.check(options, 2) {
        return None;
    }
    let invalid = |name: &CStr| {
        semsg_fmt(errors::E_INVARGVAL, &[FormatArg::Str(name)]);
    };
    // The callback counts a reference on the dictionary when it takes it as `self`.
    let callback = match options.as_dict()? {
        dictionary if dictionary.contains_key(b"key") => Callback::None,
        dictionary => {
            let Some(callback) = dictionary.callback(b"text_cb") else {
                invalid(c"text_cb");
                return None;
            };
            callback
        }
    };
    let dictionary = options.as_dict()?;
    let mut text_of = match dictionary.find_value(b"key") {
        Some(key) => {
            let name = matches!(key.view(), ValueView::Text(_))
                .then(|| key.as_text())
                .flatten()
                .filter(|name| !name.is_empty());
            let Some(name) = name else {
                let mut number = [0; 65];
                let shown = key.str_bytes(&mut number);
                semsg_fmt(
                    errors::E_INVARGNVAL,
                    &[
                        FormatArg::Str(c"key"),
                        FormatArg::Bytes(shown.unwrap_or_default()),
                    ],
                );
                return None;
            };
            TextOf::Key(name.to_bytes().to_vec())
        }
        None if callback.is_none() => TextOf::Nothing,
        None => TextOf::Callback(callback),
    };
    let mut limit = 0;
    if let Some(value) = dictionary.find_value(b"limit") {
        let Some(number) = value.as_number() else {
            invalid(c"limit");
            free_callback(&mut text_of);
            return None;
        };
        limit = number as i32;
    }
    let sequence = dictionary.contains_key(b"matchseq");
    Some((text_of, limit, sequence))
}

fn free_callback(text_of: &mut TextOf) {
    if let TextOf::Callback(callback) = text_of {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(callback);
    }
}

fn do_fuzzymatch(args: &mut [Value], result: &mut Value, positions: bool) {
    let (needed, options) = args.split_at_mut(2);
    if needed[0].as_list().is_none() {
        let name = if positions {
            c"matchfuzzypos()"
        } else {
            c"matchfuzzy()"
        };
        semsg_fmt(errors::E_LISTARG, &[FormatArg::Str(name)]);
        return;
    }
    let pattern = matches!(needed[1].view(), ValueView::Text(_))
        .then(|| needed[1].as_text())
        .flatten();
    let Some(pattern) = pattern else {
        let mut number = [0; 65];
        let shown = ValueRef::from_value(&needed[1]).str_bytes(&mut number);
        semsg_fmt(
            errors::E_INVARG2,
            &[FormatArg::Bytes(shown.unwrap_or_default())],
        );
        return;
    };
    let (mut text_of, limit, sequence) = match options.first() {
        Some(options) => {
            let Some(options) = match_options(options) else {
                return;
            };
            options
        }
        None => (TextOf::Nothing, 0, false),
    };
    let mut matcher = ListMatcher {
        pattern: pattern.to_bytes(),
        sequence,
        items: Vec::new(),
        positions: Vec::new(),
        places: [0; MAX],
    };
    match_items(&mut matcher, &needed[0], &text_of, limit);
    free_callback(&mut text_of);

    let ListMatcher {
        mut items,
        positions: places,
        ..
    } = matcher;
    items.sort_unstable_by(|a, b| {
        compare_fuzzy_items(
            a.matched.score,
            a.index,
            a.matched.exact,
            b.matched.score,
            b.index,
            b.matched.exact,
        )
    });
    let Some(output) = result.alloc_list(if positions { 3 } else { -1 }) else {
        return;
    };
    let values = items
        .iter_mut()
        .map(|item| core::mem::take(&mut item.value));
    if !positions {
        output.items.extend(values);
        return;
    }
    output.append_new_list(-1).items.extend(values);
    let found = output.append_new_list(-1);
    for item in &items {
        let places = &places[item.matched.positions.clone()];
        let list = found.append_new_list(-3);
        for &place in places {
            list.append_number(i64::from(place));
        }
    }
    let scores = output.append_new_list(-1);
    for item in &items {
        scores.append_number(i64::from(item.matched.score));
    }
}
pub fn reovim_f_matchfuzzy(args: &mut [Value], result: &mut Value) {
    do_fuzzymatch(args, result, false);
}
pub fn reovim_f_matchfuzzypos(args: &mut [Value], result: &mut Value) {
    do_fuzzymatch(args, result, true);
}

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
