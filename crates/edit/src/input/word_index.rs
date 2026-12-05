//! Per-buffer keyword token index for insert-mode `<C-n>` / `<C-p>` / `autocomplete` (`WS-M3`).
//!
//! Indexes unmodified non-current open buffers (`current == false`) so completion across many open
//! buffers avoids rescanning them on every keystroke. The actively edited current buffer
//! (`current == true`) is intentionally left on the zero-allocation native scanner so rapid Insert
//! typing never triggers per-keystroke full-buffer index rebuilds or RSS churn.
//!
//! Keyed by `(buf_ptr, b_fnum, changedtick, b_chartab, line_count)` so any edit, undo/redo,
//! `:bwipeout!` pointer reuse, or `'iskeyword'` change automatically invalidates the affected
//! buffer's index while all other unchanged buffers remain warm.

use core::ffi::c_void;
use core::hash::{BuildHasher, Hasher};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock, mpsc};

const MAX_CACHED_BUFFERS: usize = 64;
const MAX_ENTRY_BYTES: usize = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
/// Buffers with at least this many lines are indexed asynchronously on a background worker
/// thread on first access so cold autocomplete never stalls the main thread (`WS-R2`).
const BG_INDEX_MIN_LINES: i32 = 512;

#[inline]
fn chartab_hash(chartab: &[u64; 4]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &w in chartab {
        for b in w.to_ne_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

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
    /// First column on `last_lnum` where this word appears (used for `fuzzy_collect && dir < 0`,
    /// where upstream scans lines backwards but scans left-to-right within each line).
    pub(crate) last_lnum_first_col: i32,
}

pub(crate) struct BufferWordIndex {
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
    line_count: i32,
    last_used: u64,
    has_non_ascii: bool,
    /// NUL-terminated word bytes packed contiguously.
    pub(crate) arena: Vec<u8>,
    /// Unique words in ascending first-occurrence order.
    pub(crate) entries: Vec<WordEntry>,
    /// Entry indices bucketed by `first_byte.to_ascii_lowercase()` (0..127), plus bucket 128 for non-ASCII.
    by_first_byte: [Vec<u32>; 129],
}

impl BufferWordIndex {
    #[inline]
    fn approx_bytes(&self) -> usize {
        let bucket_bytes: usize = self
            .by_first_byte
            .iter()
            .map(|v| v.capacity() * core::mem::size_of::<u32>())
            .sum();
        self.arena.capacity()
            + self.entries.capacity() * core::mem::size_of::<WordEntry>()
            + bucket_bytes
    }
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

struct BgJob {
    key: usize,
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
    line_count: i32,
    /// NUL-terminated lines packed sequentially in 1-based line order (ASCII-only snapshot).
    packed_lines: Vec<u8>,
}

static BG_READY: OnceLock<Mutex<Vec<(usize, BufferWordIndex)>>> = OnceLock::new();
static BG_TX: OnceLock<mpsc::Sender<BgJob>> = OnceLock::new();

fn bg_ready() -> &'static Mutex<Vec<(usize, BufferWordIndex)>> {
    BG_READY.get_or_init(|| Mutex::new(Vec::new()))
}

fn bg_sender() -> &'static mpsc::Sender<BgJob> {
    BG_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<BgJob>();
        let _ = std::thread::Builder::new()
            .name("rvi-word-index".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let idx = build_index_from_ascii_snapshot(job);
                    if let Ok(mut guard) = bg_ready().lock() {
                        guard.push(idx);
                    }
                }
            });
        tx
    })
}

/// Pure-Rust, lock-free ASCII word indexer executed on the background worker thread (`WS-R2`).
fn build_index_from_ascii_snapshot(job: BgJob) -> (usize, BufferWordIndex) {
    let line_count = job.line_count;
    let chartab = job.chartab;
    let mut arena: Vec<u8> = Vec::with_capacity((line_count as usize * 8).clamp(256, 131_072));
    let mut entries: Vec<WordEntry> = Vec::with_capacity((line_count as usize / 2).clamp(32, 4096));
    let mut hash_buckets: HashMap<u64, u32, FnvBuildHasher> = HashMap::with_capacity_and_hasher(
        (line_count as usize / 2).clamp(64, 4096),
        FnvBuildHasher,
    );
    let mut next_in_bucket: Vec<u32> = Vec::with_capacity(entries.capacity());

    let mut record_word = |word: &[u8], lnum: i32, col: i32| {
        let h = fnv64(word);
        let mut found_idx = u32::MAX;
        if let Some(&head) = hash_buckets.get(&h) {
            let mut cur = head;
            while cur != u32::MAX {
                let e = &entries[cur as usize];
                if e.len as usize == word.len()
                    && &arena[e.off as usize..e.off as usize + e.len as usize] == word
                {
                    found_idx = cur;
                    break;
                }
                cur = next_in_bucket[cur as usize];
            }
        }
        if found_idx != u32::MAX {
            let e = &mut entries[found_idx as usize];
            if lnum != e.last_lnum {
                e.last_lnum = lnum;
                e.last_lnum_first_col = col;
            }
            e.last_col = col;
        } else {
            let idx = entries.len() as u32;
            let off = arena.len() as u32;
            arena.extend_from_slice(word);
            arena.push(0);
            entries.push(WordEntry {
                off,
                len: word.len() as u32,
                first_lnum: lnum,
                first_col: col,
                last_lnum: lnum,
                last_col: col,
                last_lnum_first_col: col,
            });
            let prev = hash_buckets.insert(h, idx).unwrap_or(u32::MAX);
            next_in_bucket.push(prev);
        }
    };

    for (lnum, line) in (1i32..).zip(job.packed_lines.split(|&b| b == 0)) {
        if lnum > line_count {
            break;
        }
        let line_len = line.len();
        let mut i = 0usize;
        while i < line_len {
            if is_ascii_word(line[i], &chartab) {
                let w_start = i;
                i += 1;
                while i < line_len && is_ascii_word(line[i], &chartab) {
                    i += 1;
                }
                record_word(&line[w_start..i], lnum, w_start as i32);
            } else {
                i += 1;
            }
        }
    }

    arena.shrink_to_fit();
    entries.shrink_to_fit();

    let mut by_first_byte: [Vec<u32>; 129] = core::array::from_fn(|_| Vec::new());
    for (ei, e) in entries.iter().enumerate() {
        let b0 = arena[e.off as usize];
        let bucket = if b0 < 0x80 {
            b0.to_ascii_lowercase() as usize
        } else {
            128
        };
        by_first_byte[bucket].push(ei as u32);
    }

    (
        job.key,
        BufferWordIndex {
            fnum: job.fnum,
            changedtick: job.changedtick,
            chartab,
            line_count,
            last_used: 0,
            has_non_ascii: false,
            arena,
            entries,
            by_first_byte,
        },
    )
}

/// Fast main-thread read-only byte snapshot of an ASCII-only buffer for background indexing.
/// Returns `None` if the buffer contains any non-ASCII byte (so caller uses main-thread `build_index`).
unsafe fn snapshot_ascii_lines(
    buf: *mut c_void,
    line_count: i32,
    ml: *const crate::storage::memline::Host,
) -> Option<Vec<u8>> {
    use crate::storage::memline::{self, DataBlock, MASK};
    // SAFETY: Caller guarantees live main-thread `buf` and `ml`.
    unsafe {
        let l = memline::lines(buf, &*ml);
        if (*l).file.is_null() {
            return None;
        }
        memline::reovim_ml_flush(buf, false, ml);
        let mut packed =
            Vec::with_capacity((line_count as usize * 48).clamp(4096, 2 * 1024 * 1024));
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
            let base = d.cast::<u8>();
            let idxs = memline::indices(d);
            for lnum in cur_lnum..=high.min(line_count) {
                let index = (lnum - low) as usize;
                let start = (*idxs.add(index) & MASK) as usize;
                let end = if index == 0 {
                    (*d).end as usize
                } else {
                    (*idxs.add(index - 1) & MASK) as usize
                };
                if start >= end || *base.add(start) == 0 {
                    packed.push(0);
                    continue;
                }
                let line_len = (end - start).saturating_sub(1);
                let line = core::slice::from_raw_parts(base.add(start), line_len);
                if !line.is_ascii() {
                    return None;
                }
                packed.extend_from_slice(line);
                packed.push(0);
            }
            cur_lnum = high.saturating_add(1);
        }
        Some(packed)
    }
}

struct Cache {
    clock: u64,
    total_bytes: usize,
    by_buf: HashMap<usize, BufferWordIndex, FnvBuildHasher>,
    inflight: HashSet<(usize, i32, i64, u64)>,
}

impl Cache {
    fn new() -> Self {
        Self {
            clock: 0,
            total_bytes: 0,
            by_buf: HashMap::with_hasher(FnvBuildHasher),
            inflight: HashSet::new(),
        }
    }

    fn insert_bounded(&mut self, key: usize, idx: BufferWordIndex) -> bool {
        let bytes = idx.approx_bytes();
        if bytes > MAX_ENTRY_BYTES {
            return false;
        }
        if let Some(old) = self.by_buf.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.approx_bytes());
        }
        self.evict_for(bytes);
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        self.by_buf.insert(key, idx);
        true
    }

    fn drain_bg(&mut self) {
        if let Ok(mut guard) = bg_ready().try_lock()
            && !guard.is_empty()
        {
            for (key, idx) in guard.drain(..) {
                self.inflight
                    .remove(&(key, idx.fnum, idx.changedtick, chartab_hash(&idx.chartab)));
                if let Some(cur) = self.by_buf.get(&key)
                    && cur.fnum == idx.fnum
                    && cur.changedtick > idx.changedtick
                {
                    continue;
                }
                self.insert_bounded(key, idx);
            }
        }
    }

    fn evict_for(&mut self, incoming_bytes: usize) {
        while self.by_buf.len() >= MAX_CACHED_BUFFERS
            || (self.total_bytes.saturating_add(incoming_bytes) > MAX_TOTAL_BYTES
                && !self.by_buf.is_empty())
        {
            let Some((&oldest_key, _)) = self.by_buf.iter().min_by_key(|(_, v)| v.last_used) else {
                break;
            };
            if let Some(removed) = self.by_buf.remove(&oldest_key) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.approx_bytes());
            }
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

#[inline]
fn utf8_char_len(bytes: &[u8]) -> usize {
    let lead = bytes[0];
    if lead < 0x80 {
        1
    } else if (0xC2..=0xDF).contains(&lead) && bytes.len() >= 2 && (bytes[1] & 0xC0) == 0x80 {
        2
    } else if (0xE0..=0xEF).contains(&lead)
        && bytes.len() >= 3
        && (bytes[1] & 0xC0) == 0x80
        && (bytes[2] & 0xC0) == 0x80
    {
        3
    } else if (0xF0..=0xF4).contains(&lead)
        && bytes.len() >= 4
        && (bytes[1] & 0xC0) == 0x80
        && (bytes[2] & 0xC0) == 0x80
        && (bytes[3] & 0xC0) == 0x80
    {
        4
    } else {
        1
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

/// Builds a compact `BufferWordIndex` (zero per-word heap allocations) by scanning `buf`'s
/// `memline` `DataBlock`s directly.
unsafe fn build_index(
    buf: *mut c_void,
    curbuf: *mut c_void,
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

        let mut arena: Vec<u8> = Vec::with_capacity((line_count as usize * 8).clamp(256, 131_072));
        let mut entries: Vec<WordEntry> =
            Vec::with_capacity((line_count as usize / 2).clamp(32, 4096));
        let mut hash_buckets: HashMap<u64, u32, FnvBuildHasher> = HashMap::with_capacity_and_hasher(
            (line_count as usize / 2).clamp(64, 4096),
            FnvBuildHasher,
        );
        let mut next_in_bucket: Vec<u32> = Vec::with_capacity(entries.capacity());

        let mut record_word = |word: &[u8], lnum: i32, col: i32| {
            let h = fnv64(word);
            let mut found_idx = u32::MAX;
            if let Some(&head) = hash_buckets.get(&h) {
                let mut cur = head;
                while cur != u32::MAX {
                    let e = &entries[cur as usize];
                    if e.len as usize == word.len()
                        && &arena[e.off as usize..e.off as usize + e.len as usize] == word
                    {
                        found_idx = cur;
                        break;
                    }
                    cur = next_in_bucket[cur as usize];
                }
            }
            if found_idx != u32::MAX {
                let e = &mut entries[found_idx as usize];
                if lnum != e.last_lnum {
                    e.last_lnum = lnum;
                    e.last_lnum_first_col = col;
                }
                e.last_col = col;
            } else {
                let idx = entries.len() as u32;
                let off = arena.len() as u32;
                arena.extend_from_slice(word);
                arena.push(0);
                entries.push(WordEntry {
                    off,
                    len: word.len() as u32,
                    first_lnum: lnum,
                    first_col: col,
                    last_lnum: lnum,
                    last_col: col,
                    last_lnum_first_col: col,
                });
                let prev = hash_buckets.insert(h, idx).unwrap_or(u32::MAX);
                next_in_bucket.push(prev);
            }
        };

        let mut has_non_ascii = false;
        let compose = crate::value::mbyte::retired::utf_composinglike;
        let mut cur_lnum = 1i32;
        while cur_lnum <= line_count {
            let block = memline::reovim_ml_find(buf, cur_lnum, 0x13, ml);
            if block.is_null() {
                return None;
            }
            let low = (*l).low;
            let high = (*l).high.min(line_count);
            let d = (*block).data.cast::<DataBlock>();
            let base = d.cast::<u8>();
            let idx_ptr = memline::indices(d);
            let block_end = (*d).end;

            for lnum in cur_lnum..=high {
                let index = (lnum - low) as usize;
                let start = (*idx_ptr.add(index) & MASK) as usize;
                let end = if index == 0 {
                    block_end as usize
                } else {
                    (*idx_ptr.add(index - 1) & MASK) as usize
                };
                if end <= start + 1 {
                    continue;
                }
                let line_len = end - start - 1;
                let line_ptr = base.add(start);
                let line = core::slice::from_raw_parts(line_ptr, line_len);

                let mut line_has_combining = false;
                if !line.is_ascii() {
                    has_non_ascii = true;
                    let mut ci = 0usize;
                    while ci < line_len {
                        let base_len = utf8_char_len(&line[ci..]);
                        if ci + base_len < line_len && line[ci + base_len] >= 0x80 {
                            let cluster_len =
                                crate::grapheme::reovim_utfc_ptr2len(line_ptr.add(ci), compose)
                                    as usize;
                            if cluster_len > base_len {
                                line_has_combining = true;
                                break;
                            }
                        }
                        ci += base_len;
                    }
                }

                if line_has_combining {
                    let mut i = 0usize;
                    while i < line_len {
                        let clen = (crate::grapheme::reovim_utfc_ptr2len(line_ptr.add(i), compose)
                            as usize)
                            .clamp(1, line_len - i);
                        let is_word = if line[i] < 0x80 {
                            is_ascii_word(line[i], &chartab)
                        } else {
                            crate::value::expression::text::reovim_vim_iswordp_buf(
                                text_host,
                                line_ptr.add(i),
                                curbuf,
                            )
                        };
                        if !is_word {
                            i += clen;
                            continue;
                        }
                        let w_start = i;
                        i += clen;
                        while i < line_len {
                            let nclen =
                                (crate::grapheme::reovim_utfc_ptr2len(line_ptr.add(i), compose)
                                    as usize)
                                    .clamp(1, line_len - i);
                            let next_is_word = if line[i] < 0x80 {
                                is_ascii_word(line[i], &chartab)
                            } else {
                                crate::value::expression::text::reovim_vim_iswordp_buf(
                                    text_host,
                                    line_ptr.add(i),
                                    curbuf,
                                )
                            };
                            if next_is_word {
                                i += nclen;
                            } else {
                                break;
                            }
                        }
                        record_word(&line[w_start..i], lnum, w_start as i32);
                    }
                    continue;
                }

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
                            } else if crate::value::expression::text::reovim_vim_iswordp_buf(
                                text_host,
                                line_ptr.add(i),
                                curbuf,
                            ) {
                                let clen = utf8_char_len(&line[i..]);
                                i += clen;
                            } else {
                                break;
                            }
                        }
                        record_word(&line[w_start..i], lnum, w_start as i32);
                    } else if crate::value::expression::text::reovim_vim_iswordp_buf(
                        text_host,
                        line_ptr.add(i),
                        curbuf,
                    ) {
                        let w_start = i;
                        i += utf8_char_len(&line[i..]);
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
                                curbuf,
                            ) {
                                i += utf8_char_len(&line[i..]);
                            } else {
                                break;
                            }
                        }
                        record_word(&line[w_start..i], lnum, w_start as i32);
                    } else {
                        i += utf8_char_len(&line[i..]);
                    }
                }
            }
            cur_lnum = high + 1;
        }

        arena.shrink_to_fit();
        entries.shrink_to_fit();

        let mut by_first_byte: [Vec<u32>; 129] = core::array::from_fn(|_| Vec::new());
        for (ei, e) in entries.iter().enumerate() {
            let b0 = arena[e.off as usize];
            let bucket = if b0 < 0x80 {
                b0.to_ascii_lowercase() as usize
            } else {
                128
            };
            by_first_byte[bucket].push(ei as u32);
        }

        Some(BufferWordIndex {
            fnum,
            changedtick,
            chartab,
            line_count,
            last_used: 0,
            has_non_ascii,
            arena,
            entries,
            by_first_byte,
        })
    }
}

#[inline]
fn has_at_least_chars(bytes: &[u8], min_chars: usize) -> bool {
    if bytes.len() < min_chars {
        return false;
    }
    if bytes.is_ascii() {
        return true;
    }
    let mut count = 0usize;
    for &b in bytes {
        if (b & 0xC0) != 0x80 {
            count += 1;
            if count >= min_chars {
                return true;
            }
        }
    }
    false
}

/// Queries the cached `BufferWordIndex` for `buf` and invokes `cb` with all matching hits in
/// exact Neovim directional scan order.
///
/// Returns `true` if handled via the index, or `false` to fall back to the standard scanner.
#[allow(clippy::too_many_arguments)]
pub(crate) fn with_buffer_matches<S, F>(
    h: &super::complete::CompleteHost,
    buf: *mut c_void,
    curbuf: *mut c_void,
    ml: *const crate::storage::memline::Host,
    text_host: *const crate::value::expression::text::TextHost,
    prefix: &[u8],
    min_word_len: usize,
    min_word_chars: usize,
    ignore_case: bool,
    fuzzy_collect: bool,
    mut fuzzy_scorer: Option<S>,
    current: bool,
    _start_pos: (i32, i32),
    dir: i32,
    _wrap: bool,
    _skip_cursor: Option<(i32, i32)>,
    mut cb: F,
) -> bool
where
    S: FnMut(*const u8) -> i32,
    F: FnMut(&BufferWordIndex, &[QueryHit]),
{
    // Leave `current == true` (the actively edited buffer) on the zero-allocation native scanner:
    // during Insert mode with `autocomplete = true`, `changedtick` bumps on every keystroke, so
    // rebuilding `curbuf` per key causes p95/max spikes. All other open buffers (`current == false`)
    // stay unmodified during Insert mode and get 100% cache hits.
    if buf.is_null() || curbuf.is_null() || current || (ignore_case && !prefix.is_ascii()) {
        return false;
    }
    // SAFETY: `buf` and `curbuf` are live `buf_T` pointers on the main editor thread.
    // Fall back to native scanner when `curbuf` and `buf` have different `'iskeyword'` tables.
    let (fnum, changedtick, chartab, line_count) = unsafe {
        let l = crate::storage::memline::lines(buf, &*ml);
        if (*l).file.is_null() {
            return false;
        }
        let fnum = h.buffer_fnum(buf);
        let tick = h.buffer_changedtick(buf);
        let cur_ctab = h.buffer_chartab(curbuf);
        let buf_ctab = h.buffer_chartab(buf);
        if cur_ctab != buf_ctab {
            return false;
        }
        (fnum, tick, cur_ctab, (*l).count)
    };

    WORD_CACHE.with_borrow_mut(|cache| {
        cache.drain_bg();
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
            if line_count >= BG_INDEX_MIN_LINES {
                let job_key = (key, fnum, changedtick, chartab_hash(&chartab));
                if !cache.inflight.contains(&job_key) {
                    // SAFETY: main-thread read-only snapshot of `buf`'s `DataBlock`s.
                    if let Some(packed_lines) = unsafe { snapshot_ascii_lines(buf, line_count, ml) }
                    {
                        cache.inflight.insert(job_key);
                        let _ = bg_sender().send(BgJob {
                            key,
                            fnum,
                            changedtick,
                            chartab,
                            line_count,
                            packed_lines,
                        });
                        return false;
                    }
                } else {
                    return false;
                }
            }
            // SAFETY: main-thread `buf`, `curbuf`, `ml`, `text_host`.
            let Some(new_idx) =
                (unsafe { build_index(buf, curbuf, fnum, changedtick, chartab, ml, text_host) })
            else {
                return false;
            };
            if !cache.insert_bounded(key, new_idx) {
                return false;
            }
        }
        cache.clock = cache.clock.wrapping_add(1);
        let clock = cache.clock;
        let idx = cache.by_buf.get_mut(&key).unwrap();
        idx.last_used = clock;
        if ignore_case && idx.has_non_ascii {
            return false;
        }

        let mut hits: Vec<QueryHit> = Vec::new();

        if fuzzy_collect {
            let Some(ref mut scorer) = fuzzy_scorer else {
                return false;
            };
            for (ei, entry) in idx.entries.iter().enumerate() {
                if (entry.len as usize) < min_word_len {
                    continue;
                }
                if min_word_chars > 1 && !has_at_least_chars(idx.word_bytes(entry), min_word_chars)
                {
                    continue;
                }
                let score = scorer(idx.word_ptr(entry));
                if score == i32::MIN {
                    continue;
                }
                let (lnum, col) = if dir >= 0 {
                    (entry.first_lnum, entry.first_col)
                } else {
                    (entry.last_lnum, entry.last_lnum_first_col)
                };
                hits.push(QueryHit {
                    entry_idx: ei as u32,
                    lnum,
                    col,
                    wrapped: false,
                    score,
                });
            }
        } else {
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
                let wb = idx.word_bytes(entry);
                if min_word_chars > 1 && !has_at_least_chars(wb, min_word_chars) {
                    return;
                }
                if !prefix.is_empty() {
                    if wb.len() < prefix.len() {
                        return;
                    }
                    if ignore_case {
                        if !wb[..prefix.len()].eq_ignore_ascii_case(prefix) {
                            return;
                        }
                    } else if !wb.starts_with(prefix) {
                        return;
                    }
                }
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

        if dir >= 0 {
            hits.sort_unstable_by_key(|h| (h.lnum, h.col));
        } else if fuzzy_collect {
            // Upstream `reovim_search_for_fuzzy_match` walks lines backwards (`line -= 1`)
            // while scanning each line left-to-right (`col` ascending).
            hits.sort_unstable_by(|a, b| b.lnum.cmp(&a.lnum).then_with(|| a.col.cmp(&b.col)));
        } else {
            hits.sort_unstable_by(|a, b| b.lnum.cmp(&a.lnum).then_with(|| b.col.cmp(&a.col)));
        }

        cb(idx, &hits);
        true
    })
}
