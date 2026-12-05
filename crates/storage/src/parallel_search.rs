//! Multi-threaded SIMD literal/anchored search over `memline` `DataBlock`s (`WS-M2`).
//!
//! Zero-copy: on the main thread we flush any dirty cached line and walk `memline`
//! block headers (`reovim_ml_find`), collecting immutable read-only references to
//! RAM-resident `DataBlock`s. Workers scan disjoint block ranges in parallel with
//! `memchr`/`memmem` SIMD, merging results in deterministic ascending `(lnum, col)`
//! order while honoring `<C-c>` cancellation via a shared `AtomicBool`.

use crate::memline::{self, DataBlock, Host as MemlineHost, MASK};
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use memchr::memmem::Finder;

/// Minimum line count or byte count before spawning worker threads.
/// Below this threshold, the same zero-copy `DataBlock` SIMD scan runs inline
/// on the caller thread with zero thread-spawn overhead.
const PARALLEL_MIN_LINES: i32 = 16_384;
const PARALLEL_MIN_BYTES: usize = 1_048_576;
const MAX_WORKERS: usize = 8;

/// Simple literal/anchored pattern eligible for SIMD scanning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimplePatKind {
    Exact,
    Prefix,
    Suffix,
    Contains,
}

#[derive(Clone, Copy, Debug)]
pub struct SimplePattern<'a> {
    pub kind: SimplePatKind,
    pub needle: &'a [u8],
    pub ignore_case: bool,
}

/// Returns `true` if `b` is a Vim regex metacharacter under either `magic` or `nomagic`.
#[inline]
fn is_vim_regex_meta(b: u8) -> bool {
    matches!(
        b,
        b'\\'
            | b'.'
            | b'*'
            | b'^'
            | b'$'
            | b'['
            | b']'
            | b'~'
            | b'&'
            | b'?'
            | b'+'
            | b'='
            | b'('
            | b')'
            | b'{'
            | b'}'
            | b'|'
            | b'<'
            | b'>'
            | b'@'
            | b'%'
            | b'#'
    )
}

/// Parses a raw Vim search pattern into a `SimplePattern` if it is a pure literal
/// (optionally `^` / `$` anchored) that can be matched identically with SIMD.
///
/// - When `ignore_case == false`: allows both printable ASCII and valid UTF-8
///   multibyte bytes (rejecting NUL and Vim regex metacharacters).
/// - When `ignore_case == true`: restricts to printable ASCII (`0x20..=0x7E`,
///   no regex metacharacters) so ASCII case folding matches Vim's `ic` rules.
pub fn parse_simple_pattern(raw: &[u8], ignore_case: bool) -> Option<SimplePattern<'_>> {
    if raw.is_empty() {
        return None;
    }
    let anchor_start = raw[0] == b'^';
    let mut core = if anchor_start { &raw[1..] } else { raw };
    let anchor_end = core.last() == Some(&b'$');
    if anchor_end {
        core = &core[..core.len() - 1];
    }
    if core.is_empty() {
        return None;
    }
    if ignore_case {
        if !core
            .iter()
            .all(|&b| (0x20..=0x7E).contains(&b) && !is_vim_regex_meta(b))
        {
            return None;
        }
    } else {
        if !core
            .iter()
            .all(|&b| (b >= 0x80 || (0x20..=0x7E).contains(&b)) && !is_vim_regex_meta(b))
        {
            return None;
        }
        // Must be valid UTF-8 so self-synchronizing byte matches always align on codepoints.
        if core::str::from_utf8(core).is_err() {
            return None;
        }
    }
    let kind = match (anchor_start, anchor_end) {
        (true, true) => SimplePatKind::Exact,
        (true, false) => SimplePatKind::Prefix,
        (false, true) => SimplePatKind::Suffix,
        (false, false) => SimplePatKind::Contains,
    };
    Some(SimplePattern {
        kind,
        needle: core,
        ignore_case,
    })
}

/// Candidate line hit returned by `scan_matching_lines`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineHit {
    pub lnum: i32,
    /// `true` when the match ended immediately before a non-ASCII byte (`>= 0x80`)
    /// and therefore needs a main-thread combining-character verification (`utfc_ptr2len`).
    pub needs_combining_verify: bool,
}

/// Outcome of a parallel/SIMD scan.
#[derive(Debug)]
pub enum ScanOutcome<T> {
    /// Scan completed cleanly with deterministic result.
    Done(T),
    /// Interrupted by `<C-c>` (`got_int`).
    Interrupted,
    /// Encountered a condition requiring the standard single-threaded regex engine
    /// (e.g., `memline` block error or Unicode `ic` fold edge case like U+212A/U+017F).
    Fallback,
}

#[derive(Clone, Copy)]
struct BlockRef {
    /// Raw pointer to `DataBlock` stored as `usize` so `BlockRef` is `Send + Sync`.
    /// Read-only for the entire duration of `std::thread::scope` while the main thread
    /// holds exclusive access to the editor state and never mutates `memline`.
    data_addr: usize,
    low: i32,
    scan_lo: i32,
    scan_hi: i32,
    byte_len: usize,
}

fn worker_count(total_lines: i32, total_bytes: usize, num_blocks: usize) -> usize {
    if total_lines < PARALLEL_MIN_LINES && total_bytes < PARALLEL_MIN_BYTES {
        return 1;
    }
    let avail = std::env::var("RVIM_SEARCH_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
        })
        .min(MAX_WORKERS);
    if avail <= 1 || num_blocks < avail * 2 {
        1
    } else {
        avail
    }
}

/// Collects immutable `BlockRef` descriptors for `[start_lnum..=end_lnum]` on the main thread.
unsafe fn collect_blocks(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    ml: *const MemlineHost,
) -> Option<(Vec<BlockRef>, usize)> {
    if start_lnum > end_lnum || start_lnum < 1 {
        return Some((Vec::new(), 0));
    }
    // SAFETY: `buf` and `ml` are live main-thread pointers; flushing commits any dirty
    // cached line into its `DataBlock` before we take read-only block snapshots.
    unsafe {
        let l = memline::lines(buf, &*ml);
        if (*l).file.is_null() {
            return None;
        }
        // When a swapfile is active (`mf_fd >= 0`), `reovim_ml_find` may evict earlier
        // `DataBlock`s via `mf_release`/`xfree` once `'maxmem'` is reached, which would
        // dangle raw `BlockRef` pointers in worker threads. Fall back to sequential search.
        if (*(*l).file).fd >= 0 {
            return None;
        }
        let max_line = (*l).count;
        let hi_limit = end_lnum.min(max_line);
        if start_lnum > hi_limit {
            return Some((Vec::new(), 0));
        }
        memline::reovim_ml_flush(buf, false, ml);

        let est_blocks = ((hi_limit - start_lnum) as usize / 64).max(16);
        let mut blocks = Vec::with_capacity(est_blocks);
        let mut total_bytes: usize = 0;
        let mut cur = start_lnum;
        while cur <= hi_limit {
            let block = memline::reovim_ml_find(buf, cur, 0x13, ml);
            if block.is_null() {
                return None;
            }
            let low = (*l).low;
            let high = (*l).high;
            if high < cur || low > cur {
                return None;
            }
            let d = (*block).data.cast::<DataBlock>();
            if d.is_null() || (*d).start > (*d).end {
                return None;
            }
            let byte_len = ((*d).end - (*d).start) as usize;
            total_bytes = total_bytes.saturating_add(byte_len);
            blocks.push(BlockRef {
                data_addr: d as usize,
                low,
                scan_lo: cur.max(low),
                scan_hi: hi_limit.min(high),
                byte_len,
            });
            cur = high.saturating_add(1);
        }
        if (*(*l).file).fd >= 0 {
            return None;
        }
        Some((blocks, total_bytes))
    }
}

/// Returns `true` if `needle` (ASCII) contains `k`/`K`/`s`/`S`, which have non-ASCII
/// Unicode case-fold equivalents (`U+212A` Kelvin `E2 84 AA`, `U+017F` long s `C5 BF`).
#[inline]
fn needle_has_unicode_ic_fold(needle: &[u8]) -> bool {
    needle
        .iter()
        .any(|&b| matches!(b, b'k' | b'K' | b's' | b'S'))
}

/// Returns `true` ONLY if `block_text` actually contains the UTF-8 byte sequence for
/// `U+017F` (`\xC5\xBF`, Latin small letter long s) or `U+212A` (`\xE2\x84\xAA`, Kelvin sign),
/// avoiding false SIMD bailouts on common UTF-8 punctuation like `—` (`E2 80 94`) or `→` (`E2 86 92`).
#[inline]
fn block_has_unicode_ic_fold_bytes(block_text: &[u8]) -> bool {
    let mut pos = 0usize;
    while let Some(rel) = memchr::memchr2(0xC5, 0xE2, &block_text[pos..]) {
        let idx = pos + rel;
        if block_text[idx] == 0xC5 {
            if idx + 1 < block_text.len() && block_text[idx + 1] == 0xBF {
                return true;
            }
        } else if idx + 2 < block_text.len()
            && block_text[idx + 1] == 0x84
            && block_text[idx + 2] == 0xAA
        {
            return true;
        }
        pos = idx + 1;
    }
    false
}

/// Case-insensitive ASCII substring search using `memchr2` SIMD on the first byte.
#[inline]
fn find_ascii_ic(haystack: &[u8], needle_lower: &[u8]) -> Option<usize> {
    let nlen = needle_lower.len();
    if nlen == 0 || haystack.len() < nlen {
        return None;
    }
    let first_lo = needle_lower[0];
    let first_hi = first_lo.to_ascii_uppercase();
    let end_limit = haystack.len() - nlen + 1;
    let search_slice = &haystack[..end_limit];
    let mut pos = 0;
    while pos < search_slice.len() {
        let rel = if first_lo == first_hi {
            memchr::memchr(first_lo, &search_slice[pos..])
        } else {
            memchr::memchr2(first_lo, first_hi, &search_slice[pos..])
        }?;
        let idx = pos + rel;
        if haystack[idx..idx + nlen].eq_ignore_ascii_case(needle_lower) {
            return Some(idx);
        }
        pos = idx + 1;
    }
    None
}

struct PreparedMatcher<'a> {
    kind: SimplePatKind,
    needle: &'a [u8],
    needle_lower: Vec<u8>,
    ignore_case: bool,
    has_ic_fold_risk: bool,
    finder: Option<Finder<'a>>,
}

impl<'a> PreparedMatcher<'a> {
    fn new(pat: SimplePattern<'a>) -> Self {
        let needle_lower = if pat.ignore_case {
            pat.needle.iter().map(|b| b.to_ascii_lowercase()).collect()
        } else {
            Vec::new()
        };
        let finder = if !pat.ignore_case {
            Some(Finder::new(pat.needle))
        } else {
            None
        };
        let has_ic_fold_risk = pat.ignore_case && needle_has_unicode_ic_fold(pat.needle);
        Self {
            kind: pat.kind,
            needle: pat.needle,
            needle_lower,
            ignore_case: pat.ignore_case,
            has_ic_fold_risk,
            finder,
        }
    }

    /// Fast block-level SIMD prefilter over `d.start..d.end`.
    /// Returns `Ok(false)` when the entire block is guaranteed to contain 0 matches,
    /// `Ok(true)` when at least one line in the block may match, or `Err(())` when
    /// a Unicode `ic` fold edge case requires falling back to Vim's regex engine.
    #[inline]
    fn block_may_match(&self, block_text: &[u8]) -> Result<bool, ()> {
        if self.has_ic_fold_risk && block_has_unicode_ic_fold_bytes(block_text) {
            return Err(());
        }
        if let Some(ref f) = self.finder {
            Ok(f.find(block_text).is_some())
        } else {
            Ok(find_ascii_ic(block_text, &self.needle_lower).is_some())
        }
    }

    /// Tests a single line (without trailing NUL).
    /// Returns `Some(needs_combining_verify)` on match, `None` on non-match.
    #[inline]
    fn match_line(&self, line: &[u8]) -> Option<bool> {
        let nlen = self.needle.len();
        if line.len() < nlen {
            return None;
        }
        match self.kind {
            SimplePatKind::Exact => {
                let eq = if self.ignore_case {
                    line.eq_ignore_ascii_case(&self.needle_lower)
                } else {
                    line == self.needle
                };
                eq.then_some(false)
            }
            SimplePatKind::Suffix => {
                let tail = &line[line.len() - nlen..];
                let eq = if self.ignore_case {
                    tail.eq_ignore_ascii_case(&self.needle_lower)
                } else {
                    tail == self.needle
                };
                eq.then_some(false)
            }
            SimplePatKind::Prefix => {
                let head = &line[..nlen];
                let eq = if self.ignore_case {
                    head.eq_ignore_ascii_case(&self.needle_lower)
                } else {
                    head == self.needle
                };
                if !eq {
                    return None;
                }
                Some(line.len() > nlen && line[nlen] >= 0x80)
            }
            SimplePatKind::Contains => {
                let mut from = 0;
                let mut saw_ambiguous = false;
                while from + nlen <= line.len() {
                    let rel = if let Some(ref f) = self.finder {
                        f.find(&line[from..])
                    } else {
                        find_ascii_ic(&line[from..], &self.needle_lower)
                    };
                    let Some(r) = rel else {
                        break;
                    };
                    let end = from + r + nlen;
                    if end < line.len() && line[end] >= 0x80 {
                        saw_ambiguous = true;
                        from = from + r + 1;
                        continue;
                    }
                    // Found a clean match not followed by a non-ASCII combining byte.
                    return Some(false);
                }
                saw_ambiguous.then_some(true)
            }
        }
    }
}

/// Extracts line slice (without trailing NUL) for `index = (lnum - low)` inside `d`.
#[inline]
unsafe fn block_line_bytes<'a>(d: *const DataBlock, index: usize) -> &'a [u8] {
    // SAFETY: `d` is a valid immutable `DataBlock` and `index < high - low + 1`.
    unsafe {
        let idxs = memline::indices(d.cast_mut());
        let start = (*idxs.add(index) & MASK) as usize;
        let end = if index == 0 {
            (*d).end as usize
        } else {
            (*idxs.add(index - 1) & MASK) as usize
        };
        if start >= end {
            return &[];
        }
        let base = d.cast::<u8>();
        let raw_len = end - start;
        let len = if *base.add(start) == 0 {
            0
        } else {
            raw_len.saturating_sub(1)
        };
        core::slice::from_raw_parts(base.add(start), len)
    }
}

/// Scans a contiguous slice of `BlockRef`s and appends matching `LineHit`s in ascending `lnum` order.
fn scan_block_chunk_all(
    blocks: &[BlockRef],
    matcher: &PreparedMatcher<'_>,
    cancel: &AtomicBool,
    fallback: &AtomicBool,
    got_int_main: Option<(*const bool, Option<unsafe extern "C-unwind" fn()>)>,
    deadline: Option<std::time::Instant>,
) -> Vec<LineHit> {
    let mut hits = Vec::new();
    for (bi, blk) in blocks.iter().enumerate() {
        if (bi & 63) == 0 {
            if let Some((gi, bc)) = got_int_main {
                if let Some(f) = bc {
                    // SAFETY: main-thread breakcheck callback.
                    unsafe { f() };
                }
                // SAFETY: `gi` points to `got_int` on main thread.
                if !gi.is_null() && unsafe { ptr::read_volatile(gi) } {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
            }
            if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                cancel.store(true, Ordering::Relaxed);
                break;
            }
            if cancel.load(Ordering::Relaxed) || fallback.load(Ordering::Relaxed) {
                break;
            }
        }
        let d = blk.data_addr as *const DataBlock;
        // SAFETY: `d` is a pinned RAM-resident `DataBlock` valid for the scope lifetime.
        let block_text = unsafe {
            let start = (*d).start as usize;
            let end = (*d).end as usize;
            core::slice::from_raw_parts(d.cast::<u8>().add(start), end - start)
        };
        match matcher.block_may_match(block_text) {
            Ok(false) => continue,
            Err(()) => {
                fallback.store(true, Ordering::Relaxed);
                break;
            }
            Ok(true) => {}
        }
        for lnum in blk.scan_lo..=blk.scan_hi {
            let idx = (lnum - blk.low) as usize;
            // SAFETY: `idx` is within `0..=(blk.high - blk.low)`.
            let line = unsafe { block_line_bytes(d, idx) };
            if let Some(needs_verify) = matcher.match_line(line) {
                hits.push(LineHit {
                    lnum,
                    needs_combining_verify: needs_verify,
                });
            }
        }
    }
    hits
}

/// Partitions `blocks` into `k` contiguous byte-balanced slices.
fn partition_blocks(blocks: &[BlockRef], k: usize) -> Vec<&[BlockRef]> {
    if k <= 1 || blocks.len() <= 1 {
        return vec![blocks];
    }
    let total_bytes: usize = blocks.iter().map(|b| b.byte_len.max(1)).sum();
    let target = (total_bytes / k).max(1);
    let mut parts = Vec::with_capacity(k);
    let mut start = 0usize;
    let mut acc = 0usize;
    for (i, b) in blocks.iter().enumerate() {
        acc += b.byte_len.max(1);
        if parts.len() + 1 < k && acc >= target && i + 1 < blocks.len() {
            parts.push(&blocks[start..=i]);
            start = i + 1;
            acc = 0;
        }
    }
    if start < blocks.len() {
        parts.push(&blocks[start..]);
    }
    parts
}

/// Partitions `units` into `k` contiguous byte-balanced slices.
fn partition_units(
    units: &[crate::large_file::SearchUnit],
    k: usize,
) -> Vec<&[crate::large_file::SearchUnit]> {
    if k <= 1 || units.len() <= 1 {
        return vec![units];
    }
    let total_bytes: usize = units.iter().map(|u| u.byte_len().max(1)).sum();
    let target = (total_bytes / k).max(1);
    let mut parts = Vec::with_capacity(k);
    let mut start = 0usize;
    let mut acc = 0usize;
    for (i, u) in units.iter().enumerate() {
        acc += u.byte_len().max(1);
        if parts.len() + 1 < k && acc >= target && i + 1 < units.len() {
            parts.push(&units[start..=i]);
            start = i + 1;
            acc = 0;
        }
    }
    if start < units.len() {
        parts.push(&units[start..]);
    }
    parts
}

#[allow(clippy::too_many_arguments)]
fn scan_lf_units_all(
    file: &std::fs::File,
    is_dos: bool,
    units: &[crate::large_file::SearchUnit],
    matcher: &PreparedMatcher<'_>,
    cancel: &AtomicBool,
    fallback: &AtomicBool,
    got_int_main: Option<(*const bool, Option<unsafe extern "C-unwind" fn()>)>,
    deadline: Option<std::time::Instant>,
) -> Vec<LineHit> {
    use crate::large_file::SearchUnit;
    let mut hits = Vec::new();
    let mut scratch: Vec<u8> = Vec::new();
    for (ui, unit) in units.iter().enumerate() {
        if (ui & 7) == 0 {
            if let Some((gi, bc)) = got_int_main {
                if let Some(f) = bc {
                    // SAFETY: main-thread breakcheck callback.
                    unsafe { f() };
                }
                // SAFETY: `gi` points to `got_int` on main thread.
                if !gi.is_null() && unsafe { ptr::read_volatile(gi) } {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
            }
            if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                cancel.store(true, Ordering::Relaxed);
                break;
            }
            if cancel.load(Ordering::Relaxed) || fallback.load(Ordering::Relaxed) {
                break;
            }
        }
        match unit {
            SearchUnit::FileChunk {
                first_lnum,
                byte_start,
                byte_end,
                ..
            } => {
                let len = (byte_end - byte_start) as usize;
                if len == 0 {
                    continue;
                }
                if scratch.len() < len {
                    scratch.resize(len, 0);
                }
                let raw = &mut scratch[..len];
                match crate::large_file::read_at_exact_or_eof(file, raw, *byte_start) {
                    Some(got) if got == len => {}
                    _ => {
                        fallback.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                match matcher.block_may_match(raw) {
                    Ok(false) => continue,
                    Err(()) => {
                        fallback.store(true, Ordering::Relaxed);
                        break;
                    }
                    Ok(true) => {}
                }
                let mut pos = 0usize;
                let mut lnum = *first_lnum;
                for nl in memchr::memchr_iter(b'\n', raw) {
                    let mut end = nl;
                    if is_dos && end > pos && raw[end - 1] == b'\r' {
                        end -= 1;
                    }
                    if let Some(needs_verify) = matcher.match_line(&raw[pos..end]) {
                        hits.push(LineHit {
                            lnum,
                            needs_combining_verify: needs_verify,
                        });
                    }
                    pos = nl + 1;
                    lnum += 1;
                }
                if pos < len {
                    let mut end = len;
                    if is_dos && end > pos && raw[end - 1] == b'\r' {
                        end -= 1;
                    }
                    if let Some(needs_verify) = matcher.match_line(&raw[pos..end]) {
                        hits.push(LineHit {
                            lnum,
                            needs_combining_verify: needs_verify,
                        });
                    }
                }
            }
            SearchUnit::Owned { first_lnum, page } => {
                for i in 0..page.len() {
                    let line_nul = page.line_slice(i);
                    let line = if line_nul.last() == Some(&0) {
                        &line_nul[..line_nul.len() - 1]
                    } else {
                        line_nul
                    };
                    if matcher.has_ic_fold_risk && block_has_unicode_ic_fold_bytes(line) {
                        fallback.store(true, Ordering::Relaxed);
                        return hits;
                    }
                    if let Some(needs_verify) = matcher.match_line(line) {
                        hits.push(LineHit {
                            lnum: *first_lnum + i as i32,
                            needs_combining_verify: needs_verify,
                        });
                    }
                }
            }
        }
    }
    hits
}

#[allow(clippy::too_many_arguments)]
unsafe fn scan_large_file_all(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    pat: SimplePattern<'_>,
    ml: *const MemlineHost,
    got_int: *const bool,
    breakcheck: Option<unsafe extern "C-unwind" fn()>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Vec<LineHit>> {
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf` and `ml`.
    unsafe {
        memline::reovim_ml_flush(buf, false, ml);
    }
    // SAFETY: `buf` is live on the main thread and dirty line was just flushed.
    let Some(snap) = (unsafe { crate::large_file::search_snapshot(buf, start_lnum, end_lnum) })
    else {
        return ScanOutcome::Fallback;
    };
    if snap.units.is_empty() {
        return ScanOutcome::Done(Vec::new());
    }
    let n_workers = worker_count(snap.total_lines, snap.total_bytes, snap.units.len());
    let matcher = PreparedMatcher::new(pat);
    let cancel = AtomicBool::new(false);
    let fallback = AtomicBool::new(false);

    if n_workers == 1 {
        let hits = scan_lf_units_all(
            &snap.file,
            snap.is_dos,
            &snap.units,
            &matcher,
            &cancel,
            &fallback,
            Some((got_int, breakcheck)),
            deadline,
        );
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hits);
    }

    let chunks = partition_units(&snap.units, n_workers);
    let mut results: Vec<Vec<LineHit>> = Vec::with_capacity(chunks.len());
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(chunks.len().saturating_sub(1));
        for chunk in &chunks[1..] {
            let f = &snap.file;
            let dos = snap.is_dos;
            let m = &matcher;
            let c = &cancel;
            let fb = &fallback;
            handles
                .push(s.spawn(move || scan_lf_units_all(f, dos, chunk, m, c, fb, None, deadline)));
        }
        let first = scan_lf_units_all(
            &snap.file,
            snap.is_dos,
            chunks[0],
            &matcher,
            &cancel,
            &fallback,
            Some((got_int, breakcheck)),
            deadline,
        );
        results.push(first);
        for h in handles {
            match h.join() {
                Ok(v) => results.push(v),
                Err(_) => fallback.store(true, Ordering::Relaxed),
            }
        }
    });

    if cancel.load(Ordering::Relaxed) {
        return ScanOutcome::Interrupted;
    }
    if fallback.load(Ordering::Relaxed) {
        return ScanOutcome::Fallback;
    }
    let total_hits: usize = results.iter().map(Vec::len).sum();
    let mut merged = Vec::with_capacity(total_hits);
    for v in results {
        merged.extend(v);
    }
    ScanOutcome::Done(merged)
}

#[allow(clippy::too_many_arguments)]
unsafe fn find_large_file_first(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    dir: i32,
    pat: SimplePattern<'_>,
    ml: *const MemlineHost,
    got_int: *const bool,
    breakcheck: Option<unsafe extern "C-unwind" fn()>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Option<i32>> {
    use crate::large_file::SearchUnit;
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf` and `ml`.
    unsafe {
        memline::reovim_ml_flush(buf, false, ml);
    }
    // SAFETY: `buf` is live on the main thread and dirty line was just flushed.
    let Some(snap) = (unsafe { crate::large_file::search_snapshot(buf, start_lnum, end_lnum) })
    else {
        return ScanOutcome::Fallback;
    };
    if snap.units.is_empty() {
        return ScanOutcome::Done(None);
    }
    let forward = dir >= 0;
    let n_workers = worker_count(snap.total_lines, snap.total_bytes, snap.units.len());
    let matcher = PreparedMatcher::new(pat);
    let cancel = AtomicBool::new(false);
    let fallback = AtomicBool::new(false);
    let best_unit = AtomicUsize::new(if forward { usize::MAX } else { 0 });

    let scan_range = |base_idx: usize,
                      slice: &[SearchUnit],
                      main_ctrl: Option<(*const bool, Option<unsafe extern "C-unwind" fn()>)>|
     -> Option<i32> {
        let len = slice.len();
        let mut scratch: Vec<u8> = Vec::new();
        for step in 0..len {
            let local_i = if forward { step } else { len - 1 - step };
            let global_i = base_idx + local_i;
            if (step & 7) == 0 {
                if let Some((gi, bc)) = main_ctrl {
                    if let Some(f) = bc {
                        // SAFETY: main-thread breakcheck callback.
                        unsafe { f() };
                    }
                    // SAFETY: `gi` points to `got_int` on main thread.
                    if !gi.is_null() && unsafe { ptr::read_volatile(gi) } {
                        cancel.store(true, Ordering::Relaxed);
                        return None;
                    }
                }
                if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                    cancel.store(true, Ordering::Relaxed);
                    return None;
                }
                if cancel.load(Ordering::Relaxed) || fallback.load(Ordering::Relaxed) {
                    return None;
                }
            }
            let cur_best = best_unit.load(Ordering::Relaxed);
            if forward {
                if global_i >= cur_best {
                    return None;
                }
            } else if cur_best > 0 && global_i < cur_best {
                return None;
            }
            match &slice[local_i] {
                SearchUnit::FileChunk {
                    first_lnum,
                    byte_start,
                    byte_end,
                    ..
                } => {
                    let blen = (byte_end - byte_start) as usize;
                    if blen == 0 {
                        continue;
                    }
                    if scratch.len() < blen {
                        scratch.resize(blen, 0);
                    }
                    let raw = &mut scratch[..blen];
                    match crate::large_file::read_at_exact_or_eof(&snap.file, raw, *byte_start) {
                        Some(got) if got == blen => {}
                        _ => {
                            fallback.store(true, Ordering::Relaxed);
                            return None;
                        }
                    }
                    match matcher.block_may_match(raw) {
                        Ok(false) => continue,
                        Err(()) => {
                            fallback.store(true, Ordering::Relaxed);
                            return None;
                        }
                        Ok(true) => {}
                    }
                    let mut pos = 0usize;
                    let mut lnum = *first_lnum;
                    let mut last_hit: Option<i32> = None;
                    for nl in memchr::memchr_iter(b'\n', raw) {
                        let mut end = nl;
                        if snap.is_dos && end > pos && raw[end - 1] == b'\r' {
                            end -= 1;
                        }
                        if matcher.match_line(&raw[pos..end]).is_some() {
                            if forward {
                                best_unit.fetch_min(global_i, Ordering::Relaxed);
                                return Some(lnum);
                            }
                            last_hit = Some(lnum);
                        }
                        pos = nl + 1;
                        lnum += 1;
                    }
                    if pos < blen {
                        let mut end = blen;
                        if snap.is_dos && end > pos && raw[end - 1] == b'\r' {
                            end -= 1;
                        }
                        if matcher.match_line(&raw[pos..end]).is_some() {
                            if forward {
                                best_unit.fetch_min(global_i, Ordering::Relaxed);
                                return Some(lnum);
                            }
                            last_hit = Some(lnum);
                        }
                    }
                    if let Some(hit) = last_hit {
                        best_unit.fetch_max(global_i + 1, Ordering::Relaxed);
                        return Some(hit);
                    }
                }
                SearchUnit::Owned { first_lnum, page } => {
                    if forward {
                        for i in 0..page.len() {
                            let line_nul = page.line_slice(i);
                            let line = if line_nul.last() == Some(&0) {
                                &line_nul[..line_nul.len() - 1]
                            } else {
                                line_nul
                            };
                            if matcher.has_ic_fold_risk && block_has_unicode_ic_fold_bytes(line) {
                                fallback.store(true, Ordering::Relaxed);
                                return None;
                            }
                            if matcher.match_line(line).is_some() {
                                best_unit.fetch_min(global_i, Ordering::Relaxed);
                                return Some(*first_lnum + i as i32);
                            }
                        }
                    } else {
                        for i in (0..page.len()).rev() {
                            let line_nul = page.line_slice(i);
                            let line = if line_nul.last() == Some(&0) {
                                &line_nul[..line_nul.len() - 1]
                            } else {
                                line_nul
                            };
                            if matcher.has_ic_fold_risk && block_has_unicode_ic_fold_bytes(line) {
                                fallback.store(true, Ordering::Relaxed);
                                return None;
                            }
                            if matcher.match_line(line).is_some() {
                                best_unit.fetch_max(global_i + 1, Ordering::Relaxed);
                                return Some(*first_lnum + i as i32);
                            }
                        }
                    }
                }
            }
        }
        None
    };

    if n_workers == 1 {
        let hit = scan_range(0, &snap.units, Some((got_int, breakcheck)));
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hit);
    }

    let chunks = partition_units(&snap.units, n_workers);
    let mut base_offsets = Vec::with_capacity(chunks.len());
    let mut off = 0usize;
    for ch in &chunks {
        base_offsets.push(off);
        off += ch.len();
    }

    let mut chunk_hits: Vec<Option<i32>> = vec![None; chunks.len()];
    std::thread::scope(|s| {
        let main_idx = if forward { 0 } else { chunks.len() - 1 };
        let mut handles = Vec::with_capacity(chunks.len().saturating_sub(1));
        for (ci, (&ch, &bo)) in chunks.iter().zip(base_offsets.iter()).enumerate() {
            if ci == main_idx {
                continue;
            }
            let sr = &scan_range;
            handles.push((ci, s.spawn(move || sr(bo, ch, None))));
        }
        chunk_hits[main_idx] = scan_range(
            base_offsets[main_idx],
            chunks[main_idx],
            Some((got_int, breakcheck)),
        );
        for (ci, h) in handles {
            match h.join() {
                Ok(res) => chunk_hits[ci] = res,
                Err(_) => fallback.store(true, Ordering::Relaxed),
            }
        }
    });

    if cancel.load(Ordering::Relaxed) {
        return ScanOutcome::Interrupted;
    }
    if fallback.load(Ordering::Relaxed) {
        return ScanOutcome::Fallback;
    }
    let best = if forward {
        chunk_hits.into_iter().flatten().min()
    } else {
        chunk_hits.into_iter().flatten().max()
    };
    ScanOutcome::Done(best)
}

/// Scans `[start_lnum..=end_lnum]` in parallel with SIMD and returns all matching lines
/// in strictly ascending `lnum` order.
///
/// # Safety
/// Must be called on the main editor thread with live `buf`, `ml`, and `got_int`.
pub unsafe fn scan_matching_lines(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    pat: SimplePattern<'_>,
    ml: *const MemlineHost,
    got_int: *const bool,
    breakcheck: Option<unsafe extern "C-unwind" fn()>,
) -> ScanOutcome<Vec<LineHit>> {
    // SAFETY: Caller guarantees main-thread ownership of `buf`, `ml`, and `got_int`.
    unsafe {
        scan_matching_lines_with_deadline(
            buf, start_lnum, end_lnum, pat, ml, got_int, breakcheck, None,
        )
    }
}

/// Scans `[start_lnum..=end_lnum]` in parallel with SIMD, aborting early if `deadline` is reached.
///
/// # Safety
/// Must be called on the main editor thread with live `buf`, `ml`, and `got_int`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn scan_matching_lines_with_deadline(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    pat: SimplePattern<'_>,
    ml: *const MemlineHost,
    got_int: *const bool,
    breakcheck: Option<unsafe extern "C-unwind" fn()>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Vec<LineHit>> {
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf`.
    if unsafe { crate::large_file::is_active(buf) } {
        // SAFETY: Caller guarantees main-thread ownership of `buf`, `ml`, and `got_int`.
        return unsafe {
            scan_large_file_all(
                buf, start_lnum, end_lnum, pat, ml, got_int, breakcheck, deadline,
            )
        };
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf` and `ml`.
    let Some((blocks, total_bytes)) = (unsafe { collect_blocks(buf, start_lnum, end_lnum, ml) })
    else {
        return ScanOutcome::Fallback;
    };
    if blocks.is_empty() {
        return ScanOutcome::Done(Vec::new());
    }
    let total_lines = end_lnum.saturating_sub(start_lnum).saturating_add(1);
    let n_workers = worker_count(total_lines, total_bytes, blocks.len());
    let matcher = PreparedMatcher::new(pat);
    let cancel = AtomicBool::new(false);
    let fallback = AtomicBool::new(false);

    if n_workers == 1 {
        let hits = scan_block_chunk_all(
            &blocks,
            &matcher,
            &cancel,
            &fallback,
            Some((got_int, breakcheck)),
            deadline,
        );
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hits);
    }

    let chunks = partition_blocks(&blocks, n_workers);
    let mut results: Vec<Vec<LineHit>> = Vec::with_capacity(chunks.len());
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(chunks.len().saturating_sub(1));
        for chunk in &chunks[1..] {
            let m = &matcher;
            let c = &cancel;
            let fb = &fallback;
            handles.push(s.spawn(move || scan_block_chunk_all(chunk, m, c, fb, None, deadline)));
        }
        let first = scan_block_chunk_all(
            chunks[0],
            &matcher,
            &cancel,
            &fallback,
            Some((got_int, breakcheck)),
            deadline,
        );
        results.push(first);
        for h in handles {
            match h.join() {
                Ok(v) => results.push(v),
                Err(_) => fallback.store(true, Ordering::Relaxed),
            }
        }
    });

    if cancel.load(Ordering::Relaxed) {
        return ScanOutcome::Interrupted;
    }
    if fallback.load(Ordering::Relaxed) {
        return ScanOutcome::Fallback;
    }
    let total_hits: usize = results.iter().map(Vec::len).sum();
    let mut merged = Vec::with_capacity(total_hits);
    for v in results {
        merged.extend(v);
    }
    ScanOutcome::Done(merged)
}

/// Finds the first matching line in `[start_lnum..=end_lnum]` in `dir` order
/// (`dir == 1`: earliest `lnum`, `dir == -1`: latest `lnum`) using parallel SIMD.
///
/// Uses an atomic `best_block_idx` bound so workers immediately prune blocks worse
/// than an already-found match.
///
/// # Safety
/// Must be called on the main editor thread with live `buf`, `ml`, and `got_int`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn find_first_matching_line(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
    dir: i32,
    pat: SimplePattern<'_>,
    ml: *const MemlineHost,
    got_int: *const bool,
    breakcheck: Option<unsafe extern "C-unwind" fn()>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Option<i32>> {
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf`.
    if unsafe { crate::large_file::is_active(buf) } {
        // SAFETY: Caller guarantees main-thread ownership of `buf`, `ml`, and `got_int`.
        return unsafe {
            find_large_file_first(
                buf, start_lnum, end_lnum, dir, pat, ml, got_int, breakcheck, deadline,
            )
        };
    }
    // SAFETY: Caller guarantees main-thread ownership of `buf` and `ml`.
    let Some((blocks, total_bytes)) = (unsafe { collect_blocks(buf, start_lnum, end_lnum, ml) })
    else {
        return ScanOutcome::Fallback;
    };
    if blocks.is_empty() {
        return ScanOutcome::Done(None);
    }
    let forward = dir >= 0;
    let total_lines = end_lnum.saturating_sub(start_lnum).saturating_add(1);
    let n_workers = worker_count(total_lines, total_bytes, blocks.len());
    let matcher = PreparedMatcher::new(pat);
    let cancel = AtomicBool::new(false);
    let fallback = AtomicBool::new(false);

    // Best block index found so far: for forward search, smaller is better (init = usize::MAX);
    // for backward search, larger is better (init = 0, stored as block_idx + 1).
    let best_block = AtomicUsize::new(if forward { usize::MAX } else { 0 });

    let scan_range = |base_idx: usize,
                      slice: &[BlockRef],
                      main_ctrl: Option<(*const bool, Option<unsafe extern "C-unwind" fn()>)>|
     -> Option<i32> {
        let len = slice.len();
        for step in 0..len {
            let local_i = if forward { step } else { len - 1 - step };
            let global_i = base_idx + local_i;
            if (step & 63) == 0 {
                if let Some((gi, bc)) = main_ctrl {
                    if let Some(f) = bc {
                        // SAFETY: main-thread breakcheck callback.
                        unsafe { f() };
                    }
                    // SAFETY: `gi` points to `got_int` on main thread.
                    if !gi.is_null() && unsafe { ptr::read_volatile(gi) } {
                        cancel.store(true, Ordering::Relaxed);
                        return None;
                    }
                }
                if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
                    cancel.store(true, Ordering::Relaxed);
                    return None;
                }
                if cancel.load(Ordering::Relaxed) || fallback.load(Ordering::Relaxed) {
                    return None;
                }
            }
            let cur_best = best_block.load(Ordering::Relaxed);
            if forward {
                if global_i >= cur_best {
                    return None;
                }
            } else if cur_best > 0 && global_i < cur_best {
                return None;
            }
            let blk = &slice[local_i];
            let d = blk.data_addr as *const DataBlock;
            // SAFETY: `d` is a pinned RAM-resident `DataBlock`.
            let block_text = unsafe {
                let start = (*d).start as usize;
                let end = (*d).end as usize;
                core::slice::from_raw_parts(d.cast::<u8>().add(start), end - start)
            };
            match matcher.block_may_match(block_text) {
                Ok(false) => continue,
                Err(()) => {
                    fallback.store(true, Ordering::Relaxed);
                    return None;
                }
                Ok(true) => {}
            }
            if forward {
                for lnum in blk.scan_lo..=blk.scan_hi {
                    let idx = (lnum - blk.low) as usize;
                    // SAFETY: `idx` is within `0..=(blk.high - blk.low)`.
                    let line = unsafe { block_line_bytes(d, idx) };
                    if matcher.match_line(line).is_some() {
                        best_block.fetch_min(global_i, Ordering::Relaxed);
                        return Some(lnum);
                    }
                }
            } else {
                for lnum in (blk.scan_lo..=blk.scan_hi).rev() {
                    let idx = (lnum - blk.low) as usize;
                    // SAFETY: `idx` is within `0..=(blk.high - blk.low)`.
                    let line = unsafe { block_line_bytes(d, idx) };
                    if matcher.match_line(line).is_some() {
                        best_block.fetch_max(global_i + 1, Ordering::Relaxed);
                        return Some(lnum);
                    }
                }
            }
        }
        None
    };

    if n_workers == 1 {
        let hit = scan_range(0, &blocks, Some((got_int, breakcheck)));
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hit);
    }

    let chunks = partition_blocks(&blocks, n_workers);
    let mut base_offsets = Vec::with_capacity(chunks.len());
    let mut off = 0usize;
    for ch in &chunks {
        base_offsets.push(off);
        off += ch.len();
    }

    let mut chunk_hits: Vec<Option<i32>> = vec![None; chunks.len()];
    std::thread::scope(|s| {
        // Assign the highest-priority chunk (chunk 0 for forward, last chunk for backward)
        // to the main thread so it can also poll `<C-c>` while finding early hits first.
        let main_idx = if forward { 0 } else { chunks.len() - 1 };
        let mut handles = Vec::with_capacity(chunks.len() - 1);
        for (ci, (&ch, &bo)) in chunks.iter().zip(base_offsets.iter()).enumerate() {
            if ci == main_idx {
                continue;
            }
            let sr = &scan_range;
            handles.push((ci, s.spawn(move || sr(bo, ch, None))));
        }
        chunk_hits[main_idx] = scan_range(
            base_offsets[main_idx],
            chunks[main_idx],
            Some((got_int, breakcheck)),
        );
        for (ci, h) in handles {
            match h.join() {
                Ok(res) => chunk_hits[ci] = res,
                Err(_) => fallback.store(true, Ordering::Relaxed),
            }
        }
    });

    if cancel.load(Ordering::Relaxed) {
        return ScanOutcome::Interrupted;
    }
    if fallback.load(Ordering::Relaxed) {
        return ScanOutcome::Fallback;
    }
    let best = if forward {
        chunk_hits.into_iter().flatten().min()
    } else {
        chunk_hits.into_iter().flatten().max()
    };
    ScanOutcome::Done(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple_pattern_cases() {
        assert_eq!(
            parse_simple_pattern(b"hello", false).map(|p| (p.kind, p.needle)),
            Some((SimplePatKind::Contains, &b"hello"[..]))
        );
        assert_eq!(
            parse_simple_pattern(b"^hello$", false).map(|p| (p.kind, p.needle)),
            Some((SimplePatKind::Exact, &b"hello"[..]))
        );
        assert_eq!(
            parse_simple_pattern(b"^prefix", true).map(|p| (p.kind, p.needle)),
            Some((SimplePatKind::Prefix, &b"prefix"[..]))
        );
        assert_eq!(
            parse_simple_pattern(b"suffix$", true).map(|p| (p.kind, p.needle)),
            Some((SimplePatKind::Suffix, &b"suffix"[..]))
        );
        // UTF-8 literal allowed when case-sensitive, rejected when ignore_case
        assert!(parse_simple_pattern("한글".as_bytes(), false).is_some());
        assert!(parse_simple_pattern("한글".as_bytes(), true).is_none());
        // Regex metacharacters rejected
        assert!(parse_simple_pattern(b"foo.*bar", false).is_none());
        assert!(parse_simple_pattern(b"foo\\+bar", false).is_none());
        assert!(parse_simple_pattern(b"^$", false).is_none());
        assert!(parse_simple_pattern(b"", false).is_none());
    }

    #[test]
    fn ascii_ic_matcher_works() {
        let p = parse_simple_pattern(b"Needle", true).unwrap();
        let m = PreparedMatcher::new(p);
        assert_eq!(m.match_line(b"abc NEEDLE xyz"), Some(false));
        assert_eq!(m.match_line(b"abc needl xyz"), None);
    }
}
