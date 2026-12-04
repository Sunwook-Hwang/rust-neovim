//! Per-buffer keyword token index for insert-mode `<C-n>` / `<C-p>` / `autocomplete` (`WS-M3`).
//!
//! Eliminates full-buffer regex/fuzzy rescans across open buffers on every completion keystroke.
//! Keyed by `(buf_ptr, changedtick, b_chartab, line_count)` so any edit, undo/redo, or
//! `'iskeyword'` change automatically invalidates the affected buffer's index while all other
//! unchanged buffers remain warm.

use core::ffi::c_void;
use core::hash::{BuildHasher, Hasher};
use std::cell::RefCell;
use std::collections::HashMap;

const OFF_B_FNUM: usize = 0;
const OFF_B_CHANGEDTICK: usize = 224;
const OFF_B_CHARTAB: usize = 5592;
const MAX_CACHED_BUFFERS: usize = 64;

#[derive(Default)]
struct FnvHasher(u64);

impl Hasher for FnvHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

#[derive(Default, Clone, Copy)]
struct FnvBuildHasher;

impl BuildHasher for FnvBuildHasher {
    type Hasher = FnvHasher;
    #[inline]
    fn build_hasher(&self) -> FnvHasher {
        FnvHasher(0xcbf2_9ce4_8422_2325)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct WordEntry {
    pub(crate) off: u32,
    pub(crate) len: u32,
    pub(crate) first_lnum: i32,
    pub(crate) first_col: i32,
    pub(crate) last_lnum: i32,
    pub(crate) last_col: i32,
    pub(crate) occ_start: u32,
    pub(crate) occ_len: u32,
}

pub(crate) struct BufferWordIndex {
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
    line_count: i32,
    last_used: u64,
    /// NUL-terminated word bytes packed contiguously.
    pub(crate) arena: Vec<u8>,
    /// ASCII-lowercased copy of `arena` (same offsets/lengths).
    pub(crate) lower_arena: Vec<u8>,
    /// Unique words in ascending first-occurrence order.
    pub(crate) entries: Vec<WordEntry>,
    /// Flat per-word occurrence lists `(lnum, col)` in ascending order.
    pub(crate) occ: Vec<(i32, i32)>,
    /// Entry indices bucketed by `first_byte.to_ascii_lowercase()` (0..127), plus bucket 128 for non-ASCII.
    by_first_byte: [Vec<u32>; 129],
}

impl BufferWordIndex {
    #[inline]
    pub(crate) fn word_bytes(&self, e: &WordEntry) -> &[u8] {
        let s = e.off as usize;
        &self.arena[s..s + e.len as usize]
    }

    #[inline]
    pub(crate) fn word_ptr(&self, e: &WordEntry) -> *const u8 {
        // SAFETY: `e.off` is within `self.arena` and every word is NUL-terminated.
        unsafe { self.arena.as_ptr().add(e.off as usize) }
    }

    #[inline]
    pub(crate) fn lower_bytes(&self, e: &WordEntry) -> &[u8] {
        let s = e.off as usize;
        &self.lower_arena[s..s + e.len as usize]
    }

    #[inline]
    pub(crate) fn occurrences(&self, e: &WordEntry) -> &[(i32, i32)] {
        let s = e.occ_start as usize;
        &self.occ[s..s + e.occ_len as usize]
    }

    #[inline]
    pub(crate) fn bucket_for_prefix(&self, prefix: &[u8]) -> Option<&[u32]> {
        let &b0 = prefix.first()?;
        let idx = if b0 < 0x80 {
            b0.to_ascii_lowercase() as usize
        } else {
            128
        };
        Some(&self.by_first_byte[idx])
    }
}

/// Candidate returned by querying a `BufferWordIndex`.
pub(crate) struct QueryHit {
    pub(crate) entry_idx: u32,
    /// Match position `(lnum, col)` in this buffer (used for ordering & `nearest` score).
    pub(crate) lnum: i32,
    pub(crate) col: i32,
    /// Whether this match was reached only after wrapping around EOF/BOF.
    pub(crate) wrapped: bool,
    /// Fuzzy score (`i32::MIN` for non-fuzzy queries).
    pub(crate) score: i32,
}

struct Cache {
    clock: u64,
    by_buf: HashMap<usize, BufferWordIndex, FnvBuildHasher>,
}

impl Cache {
    fn new() -> Self {
        Self {
            clock: 0,
            by_buf: HashMap::with_hasher(FnvBuildHasher),
        }
    }

    fn evict_if_full(&mut self) {
        if self.by_buf.len() < MAX_CACHED_BUFFERS {
            return;
        }
        if let Some((&oldest_key, _)) = self.by_buf.iter().min_by_key(|(_, v)| v.last_used) {
            self.by_buf.remove(&oldest_key);
        }
    }
}

thread_local! {
    static WORD_CACHE: RefCell<Cache> = RefCell::new(Cache::new());
}

#[inline]
fn is_ascii_word(b: u8, chartab: &[u64; 4]) -> bool {
    (chartab[(b >> 6) as usize] & (1u64 << (b & 63))) != 0
}

/// Builds a fresh `BufferWordIndex` by scanning `buf`'s `memline` `DataBlock`s directly.
///
/// Returns `None` if the buffer is unloaded or contains non-ASCII keyword bytes that
/// require full multibyte `utf_class` classification.
unsafe fn build_index(
    buf: *mut c_void,
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
    ml: *const crate::storage::memline::Host,
    text_host: *const crate::value::expression::text::TextHost,
) -> Option<BufferWordIndex> {
    use crate::storage::memline::{self, DataBlock, MASK};
    // SAFETY: Caller guarantees live main-thread `buf`, `ml`, and `text_host`.
    unsafe {
        let l = memline::lines(buf, &*ml);
        if (*l).file.is_null() {
            return None;
        }
        let line_count = (*l).count;
        memline::reovim_ml_flush(buf, false, ml);

        let mut arena: Vec<u8> = Vec::with_capacity((line_count as usize * 8).clamp(256, 262_144));
        let mut lower_arena: Vec<u8> = Vec::with_capacity(arena.capacity());
        let mut word_map: HashMap<(u32, u32), u32, FnvBuildHasher> =
            HashMap::with_hasher(FnvBuildHasher);
        // Temporary key slice map: map word bytes -> entry_idx via raw slice into `arena`?
        // Instead, use a clean `HashMap<Vec<u8>, u32>`? Even faster: index by `(hash, entry_idx)`
        // or `HashMap<Box<[u8]>, u32>` — actually `arena` reallocates, so let's keep a
        // lightweight open-addressing or `HashMap<u64, SmallBuckets>`? Simpler & zero-overhead:
        // collect `(off, len)` with a `HashMap<u64, Vec<u32>>` or just hash-lookup into `arena`!
        let _ = &mut word_map;

        struct RawWord {
            off: u32,
            len: u32,
            occs: Vec<(i32, i32)>,
        }
        let mut raw_words: Vec<RawWord> =
            Vec::with_capacity((line_count as usize / 2).clamp(32, 8192));
        // Hash table mapping 64-bit FNV hash -> first entry index (chain via `next_in_bucket`).
        let mut hash_buckets: HashMap<u64, u32, FnvBuildHasher> = HashMap::with_capacity_and_hasher(
            (line_count as usize / 2).clamp(64, 8192),
            FnvBuildHasher,
        );
        let mut next_in_bucket: Vec<u32> = Vec::new();

        let mut cur_lnum = 1i32;
        while cur_lnum <= line_count {
            let block = memline::reovim_ml_find(buf, cur_lnum, 0x13, ml);
            if block.is_null() {
                return None;
            }
            let low = (*l).low;
            let high = (*l).high;
            if high < cur_lnum || low > cur_lnum {
                return None;
            }
            let d = (*block).data.cast::<DataBlock>();
            if d.is_null() || (*d).start > (*d).end {
                return None;
            }
            let idxs = memline::indices(d);
            let base = d.cast::<u8>();

            for lnum in cur_lnum..=high.min(line_count) {
                let bi = (lnum - low) as usize;
                let start = (*idxs.add(bi) & MASK) as usize;
                let end = if bi == 0 {
                    (*d).end as usize
                } else {
                    (*idxs.add(bi - 1) & MASK) as usize
                };
                if start >= end {
                    continue;
                }
                let raw_len = end - start;
                let line_len = if *base.add(start) == 0 {
                    0
                } else {
                    raw_len.saturating_sub(1)
                };
                if line_len == 0 {
                    continue;
                }
                let line_ptr = base.add(start);
                let line = core::slice::from_raw_parts(line_ptr, line_len);

                let mut i = 0usize;
                while i < line_len {
                    let b = line[i];
                    if b < 0x80 {
                        if !is_ascii_word(b, &chartab) {
                            i += 1;
                            continue;
                        }
                        let w_start = i;
                        i += 1;
                        while i < line_len {
                            let nb = line[i];
                            if nb < 0x80 {
                                if is_ascii_word(nb, &chartab) {
                                    i += 1;
                                } else {
                                    break;
                                }
                            } else {
                                // Non-ASCII byte inside/adjacent to an ASCII word: check native `vim_iswordp_buf`.
                                if crate::value::expression::text::reovim_vim_iswordp_buf(
                                    text_host,
                                    line_ptr.add(i),
                                    buf,
                                ) {
                                    // Multibyte word token: advance full UTF-8 char.
                                    let clen = utf8_char_len(nb).min(line_len - i);
                                    i += clen;
                                } else {
                                    break;
                                }
                            }
                        }
                        let word = &line[w_start..i];
                        let h = fnv64(word);
                        let mut found_idx = u32::MAX;
                        if let Some(&head) = hash_buckets.get(&h) {
                            let mut cur = head;
                            while cur != u32::MAX {
                                let rw = &raw_words[cur as usize];
                                if rw.len as usize == word.len()
                                    && &arena[rw.off as usize..rw.off as usize + rw.len as usize]
                                        == word
                                {
                                    found_idx = cur;
                                    break;
                                }
                                cur = next_in_bucket[cur as usize];
                            }
                        }
                        if found_idx != u32::MAX {
                            raw_words[found_idx as usize]
                                .occs
                                .push((lnum, w_start as i32));
                        } else {
                            let idx = raw_words.len() as u32;
                            let off = arena.len() as u32;
                            arena.extend_from_slice(word);
                            arena.push(0);
                            lower_arena.extend(word.iter().map(|c| c.to_ascii_lowercase()));
                            lower_arena.push(0);
                            raw_words.push(RawWord {
                                off,
                                len: word.len() as u32,
                                occs: vec![(lnum, w_start as i32)],
                            });
                            let prev = hash_buckets.insert(h, idx).unwrap_or(u32::MAX);
                            next_in_bucket.push(prev);
                        }
                    } else {
                        // Non-ASCII start byte: check `vim_iswordp_buf` and advance UTF-8 char.
                        if crate::value::expression::text::reovim_vim_iswordp_buf(
                            text_host,
                            line_ptr.add(i),
                            buf,
                        ) {
                            let w_start = i;
                            let clen = utf8_char_len(b).min(line_len - i);
                            i += clen;
                            while i < line_len {
                                let nb = line[i];
                                if nb < 0x80 {
                                    if is_ascii_word(nb, &chartab) {
                                        i += 1;
                                    } else {
                                        break;
                                    }
                                } else if crate::value::expression::text::reovim_vim_iswordp_buf(
                                    text_host,
                                    line_ptr.add(i),
                                    buf,
                                ) {
                                    let nlen = utf8_char_len(nb).min(line_len - i);
                                    i += nlen;
                                } else {
                                    break;
                                }
                            }
                            let word = &line[w_start..i];
                            let h = fnv64(word);
                            let mut found_idx = u32::MAX;
                            if let Some(&head) = hash_buckets.get(&h) {
                                let mut cur = head;
                                while cur != u32::MAX {
                                    let rw = &raw_words[cur as usize];
                                    if rw.len as usize == word.len()
                                        && &arena
                                            [rw.off as usize..rw.off as usize + rw.len as usize]
                                            == word
                                    {
                                        found_idx = cur;
                                        break;
                                    }
                                    cur = next_in_bucket[cur as usize];
                                }
                            }
                            if found_idx != u32::MAX {
                                raw_words[found_idx as usize]
                                    .occs
                                    .push((lnum, w_start as i32));
                            } else {
                                let idx = raw_words.len() as u32;
                                let off = arena.len() as u32;
                                arena.extend_from_slice(word);
                                arena.push(0);
                                lower_arena.extend(word.iter().map(|c| c.to_ascii_lowercase()));
                                lower_arena.push(0);
                                raw_words.push(RawWord {
                                    off,
                                    len: word.len() as u32,
                                    occs: vec![(lnum, w_start as i32)],
                                });
                                let prev = hash_buckets.insert(h, idx).unwrap_or(u32::MAX);
                                next_in_bucket.push(prev);
                            }
                        } else {
                            let clen = utf8_char_len(b).min(line_len - i);
                            i += clen;
                        }
                    }
                }
            }
            cur_lnum = high.saturating_add(1);
        }

        let total_occs: usize = raw_words.iter().map(|rw| rw.occs.len()).sum();
        let mut entries = Vec::with_capacity(raw_words.len());
        let mut occ = Vec::with_capacity(total_occs);
        let mut by_first_byte: [Vec<u32>; 129] = core::array::from_fn(|_| Vec::new());

        for (i, rw) in raw_words.into_iter().enumerate() {
            let occ_start = occ.len() as u32;
            let occ_len = rw.occs.len() as u32;
            let (first_lnum, first_col) = rw.occs[0];
            let (last_lnum, last_col) = *rw.occs.last().unwrap();
            occ.extend_from_slice(&rw.occs);
            let b0 = arena[rw.off as usize];
            let b_idx = if b0 < 0x80 {
                b0.to_ascii_lowercase() as usize
            } else {
                128
            };
            by_first_byte[b_idx].push(i as u32);
            entries.push(WordEntry {
                off: rw.off,
                len: rw.len,
                first_lnum,
                first_col,
                last_lnum,
                last_col,
                occ_start,
                occ_len,
            });
        }

        Some(BufferWordIndex {
            fnum,
            changedtick,
            chartab,
            line_count,
            last_used: 0,
            arena,
            lower_arena,
            entries,
            occ,
            by_first_byte,
        })
    }
}

#[inline]
fn utf8_char_len(lead: u8) -> usize {
    if lead < 0x80 {
        1
    } else if lead < 0xE0 {
        2
    } else if lead < 0xF0 {
        3
    } else {
        4
    }
}

#[inline]
fn fnv64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Finds the first occurrence of a word in `occs` starting from `start_pos` in `dir` order,
/// optionally wrapping around BOF/EOF and excluding `skip_cursor`.
#[inline]
fn pick_occurrence(
    occs: &[(i32, i32)],
    start_pos: (i32, i32),
    dir: i32,
    wrap: bool,
    skip_cursor: Option<(i32, i32)>,
) -> Option<(i32, i32, bool)> {
    if occs.is_empty() {
        return None;
    }
    if dir >= 0 {
        // Forward: first occurrence strictly > start_pos (for non-current start=(1,0) use >=)
        let idx = occs.partition_point(|&p| p <= start_pos);
        for &p in &occs[idx..] {
            if Some(p) != skip_cursor {
                return Some((p.0, p.1, false));
            }
        }
        if wrap {
            for &p in &occs[..idx] {
                if Some(p) != skip_cursor {
                    return Some((p.0, p.1, true));
                }
            }
        }
        None
    } else {
        // Backward: last occurrence strictly < start_pos
        let idx = occs.partition_point(|&p| p < start_pos);
        for &p in occs[..idx].iter().rev() {
            if Some(p) != skip_cursor {
                return Some((p.0, p.1, false));
            }
        }
        if wrap {
            for &p in occs[idx..].iter().rev() {
                if Some(p) != skip_cursor {
                    return Some((p.0, p.1, true));
                }
            }
        }
        None
    }
}

/// Queries the cached `BufferWordIndex` for `buf` (building/rebuilding if stale) and invokes
/// `cb` with the index and ordered `QueryHit`s.
///
/// Returns `true` if the index handled the buffer, or `false` if the caller should fall back
/// to the standard regex/fuzzy scan.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn with_buffer_matches<F>(
    buf: *mut c_void,
    ml: *const crate::storage::memline::Host,
    text_host: *const crate::value::expression::text::TextHost,
    prefix: &[u8],
    min_word_len: usize,
    ignore_case: bool,
    fuzzy_collect: bool,
    fuzzy_scorer: Option<impl Fn(*const u8) -> i32>,
    current: bool,
    start_pos: (i32, i32),
    dir: i32,
    wrap: bool,
    skip_cursor: Option<(i32, i32)>,
    mut cb: F,
) -> bool
where
    F: FnMut(&BufferWordIndex, &[QueryHit]),
{
    if buf.is_null() {
        return false;
    }
    // SAFETY: `buf` is a live `buf_T` with `changedtick` at 224 and `b_chartab` at 5592.
    let (fnum, changedtick, chartab, line_count) = unsafe {
        let l = crate::storage::memline::lines(buf, &*ml);
        if (*l).file.is_null() {
            return false;
        }
        let fnum = *buf.byte_add(OFF_B_FNUM).cast::<i32>();
        let tick = *buf.byte_add(OFF_B_CHANGEDTICK).cast::<i64>();
        let ctab = *buf.byte_add(OFF_B_CHARTAB).cast::<[u64; 4]>();
        (fnum, tick, ctab, (*l).count)
    };

    WORD_CACHE.with_borrow_mut(|cache| {
        let key = buf as usize;
        let need_rebuild = match cache.by_buf.get(&key) {
            Some(idx) => {
                idx.fnum != fnum
                    || idx.changedtick != changedtick
                    || idx.chartab != chartab
                    || idx.line_count != line_count
            }
            None => true,
        };
        if need_rebuild {
            // SAFETY: main-thread `buf`, `ml`, `text_host`.
            let Some(new_idx) =
                (unsafe { build_index(buf, fnum, changedtick, chartab, ml, text_host) })
            else {
                return false;
            };
            cache.evict_if_full();
            cache.by_buf.insert(key, new_idx);
        }
        cache.clock = cache.clock.wrapping_add(1);
        let clock = cache.clock;
        let idx = cache.by_buf.get_mut(&key).unwrap();
        idx.last_used = clock;

        let mut hits: Vec<QueryHit> = Vec::new();

        if fuzzy_collect {
            let Some(scorer) = fuzzy_scorer else {
                return false;
            };
            for (ei, entry) in idx.entries.iter().enumerate() {
                if (entry.len as usize) < min_word_len {
                    continue;
                }
                let score = scorer(idx.word_ptr(entry));
                if score == i32::MIN {
                    continue;
                }
                if current {
                    let Some((lnum, col, wrapped)) =
                        pick_occurrence(idx.occurrences(entry), start_pos, dir, wrap, skip_cursor)
                    else {
                        continue;
                    };
                    hits.push(QueryHit {
                        entry_idx: ei as u32,
                        lnum,
                        col,
                        wrapped,
                        score,
                    });
                } else {
                    let (lnum, col) = if dir >= 0 {
                        (entry.first_lnum, entry.first_col)
                    } else {
                        (entry.last_lnum, entry.last_col)
                    };
                    hits.push(QueryHit {
                        entry_idx: ei as u32,
                        lnum,
                        col,
                        wrapped: false,
                        score,
                    });
                }
            }
        } else {
            let prefix_lower: Vec<u8> = if ignore_case {
                prefix.iter().map(|b| b.to_ascii_lowercase()).collect()
            } else {
                Vec::new()
            };
            let candidate_indices: Option<&[u32]> = if !prefix.is_empty() {
                idx.bucket_for_prefix(prefix)
            } else {
                None
            };

            let mut consider = |ei: u32| {
                let entry = &idx.entries[ei as usize];
                if (entry.len as usize) < min_word_len {
                    return;
                }
                if !prefix.is_empty() {
                    if ignore_case {
                        if !idx.lower_bytes(entry).starts_with(&prefix_lower) {
                            return;
                        }
                    } else if !idx.word_bytes(entry).starts_with(prefix) {
                        return;
                    }
                }
                if current {
                    if let Some((lnum, col, wrapped)) =
                        pick_occurrence(idx.occurrences(entry), start_pos, dir, wrap, skip_cursor)
                    {
                        hits.push(QueryHit {
                            entry_idx: ei,
                            lnum,
                            col,
                            wrapped,
                            score: i32::MIN,
                        });
                    }
                } else {
                    let (lnum, col) = if dir >= 0 {
                        (entry.first_lnum, entry.first_col)
                    } else {
                        (entry.last_lnum, entry.last_col)
                    };
                    hits.push(QueryHit {
                        entry_idx: ei,
                        lnum,
                        col,
                        wrapped: false,
                        score: i32::MIN,
                    });
                }
            };

            if let Some(bucket) = candidate_indices {
                for &ei in bucket {
                    consider(ei);
                }
            } else {
                for ei in 0..idx.entries.len() as u32 {
                    consider(ei);
                }
            }
        }

        // Order hits identically to Neovim's directional scan:
        // - Forward (`dir >= 0`): non-wrapped ascending `(lnum, col)`, then wrapped ascending `(lnum, col)`.
        // - Backward (`dir < 0`): non-wrapped descending `(lnum, col)`, then wrapped descending `(lnum, col)`.
        if dir >= 0 {
            hits.sort_unstable_by_key(|h| (h.wrapped, h.lnum, h.col));
        } else {
            hits.sort_unstable_by(|a, b| {
                a.wrapped
                    .cmp(&b.wrapped)
                    .then_with(|| b.lnum.cmp(&a.lnum))
                    .then_with(|| b.col.cmp(&a.col))
            });
        }

        cb(idx, &hits);
        true
    })
}
