//! Per-buffer keyword token index for insert-mode `<C-n>` / `<C-p>` / `autocomplete` (`WS-M3`).
//!
//! Indexes every word occurrence of non-current open buffers (`current == false`) so
//! completion across many open buffers avoids rescanning them on every keystroke. The actively edited current buffer
//! (`current == true`) is intentionally left on the zero-allocation native scanner so rapid Insert
//! typing never triggers per-keystroke full-buffer index rebuilds or RSS churn.
//!
//! Keyed by `(buf_ptr, b_fnum, changedtick, b_chartab, line_count)` so any edit, undo/redo,
//! `:bwipeout!` pointer reuse, or `'iskeyword'` change automatically invalidates the affected
//! buffer's index while all other unchanged buffers remain warm.

use core::hash::{BuildHasher, Hasher};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock, mpsc};

use reovim_state::typed_refs::BufferRef;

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
}

/// Where a word starts in the buffer.
#[derive(Clone, Copy)]
struct Occurrence {
    lnum: i32,
    col: i32,
}

pub(crate) struct BufferWordIndex {
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
    line_count: i32,
    last_used: u64,
    has_non_ascii: bool,
    has_cross_class_boundary: bool,
    /// NUL-terminated word bytes packed contiguously.
    pub(crate) arena: Vec<u8>,
    /// Unique words in ascending first-occurrence order.
    pub(crate) entries: Vec<WordEntry>,
    /// Every occurrence of every word, grouped by word and in buffer order within a word: word
    /// `e` occurs at `occurrences[occ_start[e]..occ_start[e + 1]]`.
    occ_start: Vec<u32>,
    occurrences: Vec<Occurrence>,
    /// Entry indices bucketed by `first_byte.to_ascii_lowercase()` (0..127), plus bucket 128 for non-ASCII.
    by_first_byte: [Vec<u32>; 129],
    /// Hits of the last query; dropped with the index when the buffer changes.
    query: Option<CachedQuery>,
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
            + self.occ_start.capacity() * core::mem::size_of::<u32>()
            + self.occurrences.capacity() * core::mem::size_of::<Occurrence>()
            + self.query.as_ref().map_or(0, |q| {
                q.hits.as_ref().map_or(0, Vec::capacity) * core::mem::size_of::<QueryHit>()
            })
    }
    #[inline]
    pub(crate) fn word_bytes(&self, e: &WordEntry) -> &[u8] {
        let s = e.off as usize;
        &self.arena[s..s + e.len as usize]
    }

    #[inline]
    fn occurrences_of(&self, entry_idx: u32) -> &[Occurrence] {
        let e = entry_idx as usize;
        &self.occurrences[self.occ_start[e] as usize..self.occ_start[e + 1] as usize]
    }

    #[inline]
    pub(crate) fn word_ptr(&self, e: &WordEntry) -> *const u8 {
        self.arena[e.off as usize..].as_ptr()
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

/// One occurrence of a word that matches the query.
struct QueryHit {
    entry_idx: u32,
    lnum: i32,
    col: i32,
    /// Fuzzy score (`i32::MIN` for keyword queries).
    score: i32,
}

/// A completion buffer scan that the index answers in place of scanning the lines.
pub(crate) struct ScanQuery<'a> {
    /// Keyword queries: the leader a word starts with. Fuzzy queries: the leader it fuzzy-matches.
    pub(crate) pattern: &'a [u8],
    pub(crate) min_word_len: usize,
    pub(crate) min_word_chars: usize,
    pub(crate) ignore_case: bool,
    pub(crate) fuzzy: bool,
    pub(crate) backward: bool,
}

/// The hits of the last query asked of one index, in the query's scan order.
struct CachedQuery {
    /// 'casemap' and Arabic shaping the scores were computed with.
    char_options: (u32, bool),
    pattern: Vec<u8>,
    min_word_len: usize,
    min_word_chars: usize,
    ignore_case: bool,
    fuzzy: bool,
    backward: bool,
    /// `None` when only the search can tell, see [`BufferWordIndex::query_hits`].
    hits: Option<Vec<QueryHit>>,
}

impl CachedQuery {
    fn answers(&self, q: &ScanQuery<'_>, char_options: (u32, bool)) -> bool {
        self.char_options == char_options
            && self.pattern == q.pattern
            && self.min_word_len == q.min_word_len
            && self.min_word_chars == q.min_word_chars
            && self.ignore_case == q.ignore_case
            && self.fuzzy == q.fuzzy
            && self.backward == q.backward
    }
}

/// A match the index found, at the position the buffer scan would report it.
pub(crate) struct IndexedMatch {
    pub(crate) lnum: i32,
    /// Byte column where the word starts.
    pub(crate) col: i32,
    pub(crate) len: i32,
    /// Fuzzy score (`i32::MIN` for keyword queries).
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

/// Collects the words of a buffer and where each occurs, in buffer order.
struct IndexBuilder {
    arena: Vec<u8>,
    entries: Vec<WordEntry>,
    hash_buckets: HashMap<u64, u32, FnvBuildHasher>,
    next_in_bucket: Vec<u32>,
    /// `(entry index, occurrence)` in buffer order.
    tokens: Vec<(u32, Occurrence)>,
}

impl IndexBuilder {
    fn new(line_count: i32) -> Self {
        let words = (line_count as usize / 2).clamp(32, 4096);
        Self {
            arena: Vec::with_capacity((line_count as usize * 8).clamp(256, 131_072)),
            entries: Vec::with_capacity(words),
            hash_buckets: HashMap::with_capacity_and_hasher(words.max(64), FnvBuildHasher),
            next_in_bucket: Vec::with_capacity(words),
            tokens: Vec::with_capacity((line_count as usize * 4).clamp(64, 1 << 20)),
        }
    }

    fn record(&mut self, word: &[u8], lnum: i32, col: i32) {
        let h = fnv64(word);
        let mut cur = self.hash_buckets.get(&h).copied().unwrap_or(u32::MAX);
        while cur != u32::MAX {
            let e = self.entries[cur as usize];
            if &self.arena[e.off as usize..(e.off + e.len) as usize] == word {
                break;
            }
            cur = self.next_in_bucket[cur as usize];
        }
        if cur == u32::MAX {
            cur = self.entries.len() as u32;
            let off = self.arena.len() as u32;
            self.arena.extend_from_slice(word);
            self.arena.push(0);
            self.entries.push(WordEntry {
                off,
                len: word.len() as u32,
            });
            let prev = self.hash_buckets.insert(h, cur).unwrap_or(u32::MAX);
            self.next_in_bucket.push(prev);
        }
        self.tokens.push((cur, Occurrence { lnum, col }));
    }

    fn finish(
        mut self,
        fnum: i32,
        changedtick: i64,
        chartab: [u64; 4],
        line_count: i32,
        has_non_ascii: bool,
        has_cross_class_boundary: bool,
    ) -> BufferWordIndex {
        self.arena.shrink_to_fit();
        self.entries.shrink_to_fit();
        // Group the occurrences by word (stable, so each word keeps buffer order).
        let mut occ_start = vec![0u32; self.entries.len() + 1];
        for &(e, _) in &self.tokens {
            occ_start[e as usize + 1] += 1;
        }
        for i in 1..occ_start.len() {
            occ_start[i] += occ_start[i - 1];
        }
        let mut fill = occ_start.clone();
        let mut occurrences = vec![Occurrence { lnum: 0, col: 0 }; self.tokens.len()];
        for &(e, occ) in &self.tokens {
            occurrences[fill[e as usize] as usize] = occ;
            fill[e as usize] += 1;
        }
        let mut by_first_byte: [Vec<u32>; 129] = core::array::from_fn(|_| Vec::new());
        for (ei, e) in self.entries.iter().enumerate() {
            let b0 = self.arena[e.off as usize];
            let bucket = if b0 < 0x80 {
                b0.to_ascii_lowercase() as usize
            } else {
                128
            };
            by_first_byte[bucket].push(ei as u32);
        }
        BufferWordIndex {
            fnum,
            changedtick,
            chartab,
            line_count,
            last_used: 0,
            has_non_ascii,
            has_cross_class_boundary,
            arena: self.arena,
            entries: self.entries,
            occ_start,
            occurrences,
            by_first_byte,
            query: None,
        }
    }
}

/// Pure-Rust, lock-free ASCII word indexer executed on the background worker thread (`WS-R2`).
fn build_index_from_ascii_snapshot(job: BgJob) -> (usize, BufferWordIndex) {
    let line_count = job.line_count;
    let chartab = job.chartab;
    let mut builder = IndexBuilder::new(line_count);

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
                builder.record(&line[w_start..i], lnum, w_start as i32);
            } else {
                i += 1;
            }
        }
    }

    (
        job.key,
        builder.finish(job.fnum, job.changedtick, chartab, line_count, false, false),
    )
}

/// Fast main-thread read-only byte snapshot of an ASCII-only buffer for background indexing.
/// Returns `None` if the buffer contains any non-ASCII byte (so caller uses main-thread `build_index`).
fn snapshot_ascii_lines(
    buf: reovim_state::typed_refs::BufferRef,
    line_count: i32,
) -> Option<Vec<u8>> {
    use crate::storage::memline::{self, DataBlock, MASK};
    let buf = buf.as_ptr();
    // SAFETY: `buf` is a live main-thread `BufferRef` and `ml` is initialized.
    unsafe {
        let l = memline::lines(buf);
        if (*l).file.is_null() {
            return None;
        }
        memline::reovim_ml_flush(buf, false);
        let mut packed =
            Vec::with_capacity((line_count as usize * 48).clamp(4096, 2 * 1024 * 1024));
        let mut cur_lnum = 1i32;
        while cur_lnum <= line_count {
            let block = memline::reovim_ml_find(buf, cur_lnum, 0x13);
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
    /// Buffer states whose index is over `MAX_ENTRY_BYTES`:
    /// later scan steps fall back to the regex scan in O(1) instead of rebuilding.
    unindexable: HashSet<(usize, i32, i64, u64)>,
}

impl Cache {
    fn new() -> Self {
        Self {
            clock: 0,
            total_bytes: 0,
            by_buf: HashMap::with_hasher(FnvBuildHasher),
            inflight: HashSet::new(),
            unindexable: HashSet::new(),
        }
    }

    fn mark_unindexable(&mut self, job_key: (usize, i32, i64, u64)) {
        if self.unindexable.len() >= MAX_CACHED_BUFFERS {
            self.unindexable.clear();
        }
        self.unindexable.insert(job_key);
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
                let job_key = (key, idx.fnum, idx.changedtick, chartab_hash(&idx.chartab));
                self.inflight.remove(&job_key);
                if let Some(cur) = self.by_buf.get(&key)
                    && cur.fnum == idx.fnum
                    && cur.changedtick > idx.changedtick
                {
                    continue;
                }
                if !self.insert_bounded(key, idx) {
                    self.mark_unindexable(job_key);
                }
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
fn build_index(
    buf: reovim_state::typed_refs::BufferRef,
    curbuf: reovim_state::typed_refs::BufferRef,
    fnum: i32,
    changedtick: i64,
    chartab: [u64; 4],
) -> Option<BufferWordIndex> {
    use crate::storage::memline::{self, DataBlock, MASK};
    let buf = buf.as_ptr();
    let curbuf = curbuf.as_ptr();
    // SAFETY: `buf` and `curbuf` are live main-thread `BufferRef`s and `ml`/`chartab()` are initialized.
    unsafe {
        let l = memline::lines(buf);
        if (*l).file.is_null() {
            return None;
        }
        let line_count = (*l).count();
        memline::reovim_ml_flush(buf, false);

        let mut builder = IndexBuilder::new(line_count);

        let mut has_non_ascii = false;
        let mut has_cross_class_boundary = false;
        let compose = crate::value::mbyte::retired::utf_composinglike;
        let property = crate::value::mbyte::retired::reovim_unicode_property;
        let mut cur_lnum = 1i32;
        while cur_lnum <= line_count {
            let block = memline::reovim_ml_find(buf, cur_lnum, 0x13);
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

                if line.is_ascii() {
                    let mut i = 0usize;
                    while i < line_len {
                        if !is_ascii_word(line[i], &chartab) {
                            i += 1;
                            continue;
                        }
                        let w_start = i;
                        i += 1;
                        while i < line_len && is_ascii_word(line[i], &chartab) {
                            i += 1;
                        }
                        builder.record(&line[w_start..i], lnum, w_start as i32);
                    }
                    continue;
                }

                has_non_ascii = true;
                // Non-ASCII line: tokenize by grapheme clusters (`utfc_ptr2len`) and
                // Vim's `utf_class` word-class boundaries (splitting Latin/ASCII class 2
                // from Hangul/CJK/Hiragana/Katakana/emoji classes > 2, matching upstream).
                let word_class_at = |pos: usize| -> Option<i32> {
                    let b = line[pos];
                    if b < 0x80 {
                        if is_ascii_word(b, &chartab) {
                            Some(2)
                        } else {
                            None
                        }
                    } else if crate::value::expression::text::reovim_vim_iswordp_buf(
                        line_ptr.add(pos),
                        curbuf,
                    ) {
                        let blen = utf8_char_len(&line[pos..]);
                        let cp = core::str::from_utf8(&line[pos..pos + blen])
                            .ok()
                            .and_then(|s| s.chars().next())
                            .map_or(i32::from(b), |c| c as i32);
                        Some(reovim_base::unicode::reovim_utf_class(
                            cp,
                            chartab.as_ptr(),
                            property,
                        ))
                    } else {
                        None
                    }
                };

                let mut i = 0usize;
                while i < line_len {
                    let clen = (crate::grapheme::reovim_utfc_ptr2len(line_ptr.add(i), compose)
                        as usize)
                        .clamp(1, line_len - i);
                    let Some(cls) = word_class_at(i) else {
                        i += clen;
                        continue;
                    };
                    let w_start = i;
                    i += clen;
                    while i < line_len {
                        let nclen = (crate::grapheme::reovim_utfc_ptr2len(line_ptr.add(i), compose)
                            as usize)
                            .clamp(1, line_len - i);
                        match word_class_at(i) {
                            Some(ncls) if ncls == cls => {
                                i += nclen;
                            }
                            Some(_) => {
                                has_cross_class_boundary = true;
                                break;
                            }
                            None => {
                                break;
                            }
                        }
                    }
                    builder.record(&line[w_start..i], lnum, w_start as i32);
                }
            }
            cur_lnum = high + 1;
        }

        Some(builder.finish(
            fnum,
            changedtick,
            chartab,
            line_count,
            has_non_ascii,
            has_cross_class_boundary,
        ))
    }
}

#[inline]
fn has_at_least_chars(idx: &BufferWordIndex, entry: &WordEntry, min_chars: usize) -> bool {
    let bytes = idx.word_bytes(entry);
    if bytes.len() < min_chars {
        return false;
    }
    if bytes.is_ascii() {
        return true;
    }
    let compose = crate::value::mbyte::retired::utf_composinglike;
    let base = idx.word_ptr(entry);
    let mut i = 0usize;
    let mut count = 0usize;
    while i < bytes.len() {
        // SAFETY: `idx.word_ptr(entry)` is NUL-terminated at `bytes.len()` inside `idx.arena`.
        let clen = (unsafe { crate::grapheme::reovim_utfc_ptr2len(base.add(i), compose) } as usize)
            .clamp(1, bytes.len() - i);
        count += 1;
        if count >= min_chars {
            return true;
        }
        i += clen;
    }
    false
}

impl BufferWordIndex {
    /// Every occurrence of a word matching `q`, in the order the scan of `q` reaches them.
    ///
    /// `None` when a word has the pattern's bytes but not at a character boundary: a composing
    /// character or the rest of a broken sequence follows. Whether that is a match depends on the
    /// length of the pattern and on 'regexpengine', which the index leaves to the search.
    fn query_hits(
        &self,
        q: &ScanQuery<'_>,
        mut fuzzy_score: impl FnMut(&[u8]) -> i32,
    ) -> Option<Vec<QueryHit>> {
        let mut hits = Vec::new();
        let candidates: Box<dyn Iterator<Item = u32> + '_> = match self.bucket_for_prefix(q.pattern)
        {
            Some(bucket) if !q.fuzzy => Box::new(bucket.iter().copied()),
            _ => Box::new(0..self.entries.len() as u32),
        };
        for ei in candidates {
            let entry = &self.entries[ei as usize];
            let word = self.word_bytes(entry);
            if !q.fuzzy {
                let Some((head, rest)) = word.split_at_checked(q.pattern.len()) else {
                    continue;
                };
                let starts = if q.ignore_case {
                    head.eq_ignore_ascii_case(q.pattern)
                } else {
                    head == q.pattern
                };
                if !starts {
                    continue;
                }
                if rest.first().is_some_and(|b| !b.is_ascii())
                    && crate::value::mbyte::utf_head_off_slice(word, head.len()) != 0
                {
                    return None;
                }
            }
            if word.len() < q.min_word_len
                || (q.min_word_chars > 1 && !has_at_least_chars(self, entry, q.min_word_chars))
            {
                continue;
            }
            let score = if q.fuzzy {
                match fuzzy_score(word) {
                    i32::MIN => continue,
                    score => score,
                }
            } else {
                i32::MIN
            };
            hits.extend(self.occurrences_of(ei).iter().map(|o| QueryHit {
                entry_idx: ei,
                lnum: o.lnum,
                col: o.col,
                score,
            }));
        }
        // A backward keyword search walks each line right to left; the fuzzy scan walks lines
        // backwards but each line left to right.
        match (q.backward, q.fuzzy) {
            (false, _) => hits.sort_unstable_by_key(|h| (h.lnum, h.col)),
            (true, true) => {
                hits.sort_unstable_by(|a, b| b.lnum.cmp(&a.lnum).then(a.col.cmp(&b.col)));
            }
            (true, false) => hits.sort_unstable_by_key(|h| core::cmp::Reverse((h.lnum, h.col))),
        }
        Some(hits)
    }
}

/// Whether the scan of `q` that stands at `from` has already passed `hit`.
///
/// `from` is where the previous step left the scan: a keyword search stands on the last match
/// start and skips it, the fuzzy scan stands on the end of the last word and resumes there.
fn scanned_before(hit: &QueryHit, from: (i32, i32), q: &ScanQuery<'_>) -> bool {
    let pos = (hit.lnum, hit.col);
    match (q.backward, q.fuzzy) {
        (false, false) => pos <= from,
        (false, true) => pos < from,
        (true, false) => pos >= from,
        (true, true) => hit.lnum > from.0 || (hit.lnum == from.0 && hit.col < from.1),
    }
}

/// Whether the keyword search for `pattern` finds the words that start with its very bytes. What a
/// broken sequence matches depends on the bytes around it, and composing characters match in any
/// order and among others: both are left to the search.
fn matches_bytewise(pattern: &[u8]) -> bool {
    pattern.is_ascii()
        || core::str::from_utf8(pattern).is_ok_and(|text| {
            !text
                .chars()
                .any(|c| reovim_base::grapheme::utf_iscomposing_legacy(c as i32))
        })
}

/// One step of the completion scan of another buffer, answered from its word index: the first
/// match after `from` in the scan order of `query`.
///
/// The step is the one `searchit` (keywords) or `search_for_fuzzy_match` (fuzzy) would take,
/// repeated occurrences included: the caller's loop decides on them as on scanned matches (a
/// backward fuzzy scan ends early on them, like nvim's). `word` receives the matched word.
///
/// Returns `None` when the index cannot answer (no index yet, `'iskeyword'` differs, a case the
/// tokenizer does not model); the caller then scans the buffer itself. Both give the same steps,
/// so they may alternate within one pass. `Some(None)` means the scan has no match left.
pub(crate) fn next_match(
    buf: BufferRef,
    curbuf: BufferRef,
    query: &ScanQuery<'_>,
    from: (i32, i32),
    fuzzy_score: impl FnMut(&[u8]) -> i32,
    word: impl FnOnce(&[u8]),
) -> Option<Option<IndexedMatch>> {
    // The edited buffer stays on the scanner: its changedtick moves on every key, so an index
    // would be rebuilt per keystroke.
    if buf == curbuf || (query.ignore_case && !query.pattern.is_ascii()) {
        return None;
    }
    if !query.fuzzy && !matches_bytewise(query.pattern) {
        return None;
    }
    // Locale case mapping (`:language`) has no key: its fuzzy scores are never cached.
    let char_options = (
        crate::value::mbyte::cmp_flags(),
        crate::value::mbyte::arabic_shaping(),
    );
    if query.fuzzy && char_options.0 & crate::value::mbyte::CMP_INTERNAL == 0 {
        return None;
    }
    let fnum = super::complete::host::buffer_fnum(buf);
    let changedtick = super::complete::host::buffer_changedtick(buf);
    let chartab = super::complete::host::buffer_chartab(curbuf);
    if super::complete::host::buffer_chartab(buf) != chartab {
        return None;
    }
    let line_count = crate::cursor::buf_line_count(buf);
    let prefix_single_cluster = if query.pattern.is_empty() {
        true
    } else if query.pattern.len() <= 16 {
        let mut stack = [0u8; 17];
        stack[..query.pattern.len()].copy_from_slice(query.pattern);
        let compose = crate::value::mbyte::retired::utf_composinglike;
        // SAFETY: `stack` is NUL-terminated after the copied pattern.
        let len = unsafe { crate::grapheme::reovim_utfc_ptr2len(stack.as_ptr(), compose) };
        len as usize >= query.pattern.len()
    } else {
        false
    };

    WORD_CACHE.with_borrow_mut(|cache| {
        cache.drain_bg();
        let key = buf.as_ptr() as usize;
        let need_rebuild = cache.by_buf.get(&key).is_none_or(|idx| {
            idx.fnum != fnum
                || idx.changedtick != changedtick
                || idx.chartab != chartab
                || idx.line_count != line_count
        });
        if need_rebuild {
            let job_key = (key, fnum, changedtick, chartab_hash(&chartab));
            if cache.unindexable.contains(&job_key) {
                return None;
            }
            if line_count >= BG_INDEX_MIN_LINES {
                if !cache.inflight.contains(&job_key)
                    && let Some(packed_lines) = snapshot_ascii_lines(buf, line_count)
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
                    return None;
                }
                if cache.inflight.contains(&job_key) {
                    return None;
                }
            }
            let new_idx = build_index(buf, curbuf, fnum, changedtick, chartab)?;
            if !cache.insert_bounded(key, new_idx) {
                cache.mark_unindexable(job_key);
                return None;
            }
        }
        cache.clock = cache.clock.wrapping_add(1);
        let clock = cache.clock;
        let total_bytes = &mut cache.total_bytes;
        let idx = cache.by_buf.get_mut(&key)?;
        idx.last_used = clock;
        if (query.ignore_case && idx.has_non_ascii)
            || (idx.has_cross_class_boundary && !query.fuzzy && prefix_single_cluster)
        {
            return None;
        }
        if !idx
            .query
            .as_ref()
            .is_some_and(|q| q.answers(query, char_options))
        {
            // The hits count in approx_bytes: keep total_bytes in step for eviction.
            let before = idx.approx_bytes();
            let hits = idx.query_hits(query, fuzzy_score);
            idx.query = Some(CachedQuery {
                char_options,
                pattern: query.pattern.to_vec(),
                min_word_len: query.min_word_len,
                min_word_chars: query.min_word_chars,
                ignore_case: query.ignore_case,
                fuzzy: query.fuzzy,
                backward: query.backward,
                hits,
            });
            *total_bytes = total_bytes.saturating_sub(before) + idx.approx_bytes();
        }
        let hits = idx.query.as_ref()?.hits.as_ref()?;
        let Some(hit) = hits.get(hits.partition_point(|h| scanned_before(h, from, query))) else {
            return Some(None);
        };
        let entry = &idx.entries[hit.entry_idx as usize];
        word(idx.word_bytes(entry));
        Some(Some(IndexedMatch {
            lnum: hit.lnum,
            col: hit.col,
            len: entry.len as i32,
            score: hit.score,
        }))
    })
}
