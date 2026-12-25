//! Multi-threaded SIMD literal/anchored search over `memline` `DataBlock`s (`WS-M2`).
//!
//! Zero-copy: on the main thread we flush any dirty cached line and walk `memline`
//! block headers (`ml_find_live`), collecting immutable read-only references to
//! RAM-resident `DataBlock`s. Workers scan disjoint block ranges in parallel with
//! `memchr`/`memmem` SIMD, merging results in deterministic ascending `(lnum, col)`
//! order while honoring `<C-c>` cancellation via a shared `AtomicBool`.

use crate::memline::{self, DATA_HEADER_BYTES, DataHeader, MASK};
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use memchr::memmem::Finder;
use reovim_base::text_scan::{Literal, LiteralScan};
use reovim_base::typed_refs::LiveBufferMut;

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

/// Whether a line holds a match for `text` exactly where it holds the bytes of `text`.
///
/// Two kinds of characters break that: a composing character matches in any order after its base
/// and never at the start of a line, and a character from U+0080 to U+00FF also matches the single
/// byte of that value, which is how an invalid byte in the line reads.
fn bytes_stand_for_text(text: &str) -> bool {
    let alone = |at: usize, c: char| {
        reovim_base::grapheme::cluster_len_slice::<false>(
            &text.as_bytes()[at..],
            true,
            |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        ) == c.len_utf8()
    };
    text.char_indices().all(|(at, c)| {
        c.is_ascii()
            || !('\u{80}'..='\u{ff}').contains(&c)
                && !reovim_base::grapheme::utf_iscomposing_legacy(c as i32)
                && alone(at, c)
    })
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
        if !core::str::from_utf8(core).is_ok_and(bytes_stand_for_text) {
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

/// Immutable, lifetime-bound view of a RAM-resident `memline` `DataBlock`.
/// Automatically `Send + Sync` so worker threads can scan disjoint blocks in safe Rust.
#[derive(Clone, Copy)]
struct BlockView<'a> {
    raw: &'a [u8],
    text_start: usize,
    indices: &'a [[u8; 4]],
    low: i32,
    scan_lo: i32,
    scan_hi: i32,
}

impl<'a> BlockView<'a> {
    #[inline]
    fn byte_len(&self) -> usize {
        self.raw.len() - self.text_start
    }

    #[inline]
    fn block_text(&self) -> &'a [u8] {
        &self.raw[self.text_start..]
    }

    /// Where the line `lnum` of this block is in `raw`, with its NUL. Later lines come before it.
    #[inline]
    fn line_span(&self, lnum: i32) -> core::ops::Range<usize> {
        let index = (lnum - self.low) as usize;
        let start_of = |index: usize| (u32::from_ne_bytes(self.indices[index]) & MASK) as usize;
        let end = index.checked_sub(1).map_or(self.raw.len(), start_of);
        start_of(index)..end.min(self.raw.len())
    }

    /// Extracts line slice (without trailing NUL) for `lnum` inside this block.
    #[inline]
    fn line_bytes(&self, lnum: i32) -> &'a [u8] {
        let raw_line = self.raw.get(self.line_span(lnum)).unwrap_or_default();
        if raw_line.first() == Some(&0) {
            &[]
        } else {
            &raw_line[..raw_line.len().saturating_sub(1)]
        }
    }
}

/// Main-thread interrupt poller: reads the pending input, then `got_int`.
struct MainInterruptGuard;

impl MainInterruptGuard {
    #[inline]
    fn poll_interrupted(&self) -> bool {
        crate::upcalls::reovim_upcall_l5i_os_breakcheck();
        reovim_base::editor_globals::got_int()
    }
}

#[inline]
fn should_stop(
    main_guard: Option<&MainInterruptGuard>,
    deadline: Option<std::time::Instant>,
    cancel: &AtomicBool,
    fallback: &AtomicBool,
) -> bool {
    if main_guard.is_some_and(MainInterruptGuard::poll_interrupted) {
        cancel.store(true, Ordering::Relaxed);
        return true;
    }
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        cancel.store(true, Ordering::Relaxed);
        return true;
    }
    cancel.load(Ordering::Relaxed) || fallback.load(Ordering::Relaxed)
}

#[inline]
fn strip_trailing_cr(line: &[u8], is_dos: bool) -> &[u8] {
    if is_dos && line.last() == Some(&b'\r') {
        &line[..line.len() - 1]
    } else {
        line
    }
}

#[inline]
fn strip_trailing_nul(line: &[u8]) -> &[u8] {
    if line.last() == Some(&0) {
        &line[..line.len() - 1]
    } else {
        line
    }
}

fn scan_file_chunk_lines(
    raw: &[u8],
    first_lnum: i32,
    is_dos: bool,
    matcher: &PreparedMatcher<'_>,
    hits: &mut Vec<LineHit>,
) {
    let mut pos = 0usize;
    let mut lnum = first_lnum;
    for nl in memchr::memchr_iter(b'\n', raw) {
        let line = strip_trailing_cr(&raw[pos..nl], is_dos);
        if let Some(needs_verify) = matcher.match_line(line) {
            hits.push(LineHit {
                lnum,
                needs_combining_verify: needs_verify,
            });
        }
        pos = nl + 1;
        lnum += 1;
    }
    if pos < raw.len() {
        let line = strip_trailing_cr(&raw[pos..], is_dos);
        if let Some(needs_verify) = matcher.match_line(line) {
            hits.push(LineHit {
                lnum,
                needs_combining_verify: needs_verify,
            });
        }
    }
}

fn find_first_in_file_chunk(
    raw: &[u8],
    first_lnum: i32,
    is_dos: bool,
    forward: bool,
    matcher: &PreparedMatcher<'_>,
) -> Option<i32> {
    let mut pos = 0usize;
    let mut lnum = first_lnum;
    let mut last_hit: Option<i32> = None;
    for nl in memchr::memchr_iter(b'\n', raw) {
        let line = strip_trailing_cr(&raw[pos..nl], is_dos);
        if matcher.match_line(line).is_some() {
            if forward {
                return Some(lnum);
            }
            last_hit = Some(lnum);
        }
        pos = nl + 1;
        lnum += 1;
    }
    if pos < raw.len() {
        let line = strip_trailing_cr(&raw[pos..], is_dos);
        if matcher.match_line(line).is_some() {
            if forward {
                return Some(lnum);
            }
            last_hit = Some(lnum);
        }
    }
    last_hit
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

/// Collects immutable `BlockView` slices for `[start_lnum..=end_lnum]` on the main thread.
fn collect_blocks<'a>(
    buf: &'a mut LiveBufferMut<'_>,
    start_lnum: i32,
    end_lnum: i32,
) -> Option<(Vec<BlockView<'a>>, usize)> {
    if start_lnum > end_lnum || start_lnum < 1 {
        return Some((Vec::new(), 0));
    }
    let l = memline::lines_mut(buf);
    // Blocks that are not locked can leave memory once there is a swap file. Fall back to
    // sequential search.
    if l.file.as_ref()?.is_open() {
        return None;
    }
    let hi_limit = end_lnum.min(l.count());
    if start_lnum > hi_limit {
        return Some((Vec::new(), 0));
    }
    // Commits a changed cached line into its block.
    memline::ml_flush_live(buf, false);

    let est_blocks = ((hi_limit - start_lnum) as usize / 64).max(16);
    let mut found = Vec::with_capacity(est_blocks);
    let mut cur = start_lnum;
    while cur <= hi_limit {
        let id = memline::ml_find_live(buf, cur, 0x13)?;
        let l = memline::lines_mut(buf);
        let (low, high) = (l.low, l.high);
        if high < cur || low > cur {
            return None;
        }
        found.push((id, low, high, cur));
        cur = high.saturating_add(1);
    }

    // All blocks are loaded: from here on the file is only read, also by the worker threads.
    let file = memline::lines_mut(buf).file.as_deref()?;
    if file.is_open() {
        return None;
    }
    let mut total_bytes: usize = 0;
    let mut blocks = Vec::with_capacity(found.len());
    for (id, low, high, cur) in found {
        let data = file.block(id).data();
        let header = DataHeader::read(data)?;
        let raw = data.get(..header.end as usize)?;
        let text_start = header.start as usize;
        let byte_len = raw.len().checked_sub(text_start)?;
        let line_count = (high - low + 1) as usize;
        let indices = raw.get(DATA_HEADER_BYTES..)?.as_chunks().0;
        total_bytes = total_bytes.saturating_add(byte_len);
        blocks.push(BlockView {
            raw,
            text_start,
            indices: indices.get(..line_count)?,
            low,
            scan_lo: cur.max(low),
            scan_hi: hi_limit.min(high),
        });
    }
    Some((blocks, total_bytes))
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
    scan: LiteralScan,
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
        Self {
            kind: pat.kind,
            needle: pat.needle,
            needle_lower,
            ignore_case: pat.ignore_case,
            scan: LiteralScan::new(pat.needle, pat.ignore_case),
            finder,
        }
    }

    /// The first place of the needle in `text`.
    #[inline]
    fn find(&self, text: &[u8]) -> Option<usize> {
        match &self.finder {
            Some(finder) => finder.find(text),
            None => find_ascii_ic(text, &self.needle_lower),
        }
    }

    /// Looks in `text` for the needle, and for characters in another form than the bytes of the
    /// needle, which only Vim's regex engine sees.
    #[inline]
    fn look(&self, text: &[u8]) -> Literal {
        self.scan.find(text, |text| self.find(text).is_some())
    }

    /// Whether a line in `text` may match, `Err(())` when that takes Vim's regex engine.
    #[inline]
    fn block_may_match(&self, text: &[u8]) -> Result<bool, ()> {
        match self.look(text) {
            Literal::Absent => Ok(false),
            Literal::Found(clean) if !self.scan.has_other_form(&text[clean..]) => Ok(true),
            Literal::Found(_) | Literal::OtherForm => Err(()),
        }
    }

    /// Adds the lines of `blk` that contain the needle. One search goes over all lines, so a line
    /// without it costs next to nothing.
    fn push_containing(&self, blk: &BlockView<'_>, hits: &mut Vec<LineHit>) {
        let first = hits.len();
        let mut lnum = blk.scan_hi;
        let mut at = blk.line_span(lnum).start;
        let end = blk.line_span(blk.scan_lo).end;
        while let Some(found) = blk.raw.get(at..end).and_then(|text| self.find(text)) {
            let hit = at + found;
            while blk.line_span(lnum).end <= hit {
                lnum -= 1;
            }
            // A character that combines with the end of the needle needs a closer look.
            let needs_verify = match blk.raw.get(hit + self.needle.len()) {
                Some(..0x80) => Some(false),
                _ => self.match_line(blk.line_bytes(lnum)),
            };
            hits.extend(needs_verify.map(|needs_combining_verify| LineHit {
                lnum,
                needs_combining_verify,
            }));
            at = blk.line_span(lnum).end;
            lnum -= 1;
        }
        hits[first..].reverse();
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

/// Scans a contiguous slice of `BlockView`s in safe Rust and returns matching `LineHit`s
/// in ascending `lnum` order.
fn scan_block_chunk_all(
    blocks: &[BlockView<'_>],
    matcher: &PreparedMatcher<'_>,
    cancel: &AtomicBool,
    fallback: &AtomicBool,
    main_guard: Option<&MainInterruptGuard>,
    deadline: Option<std::time::Instant>,
) -> Vec<LineHit> {
    let mut hits = Vec::new();
    for (bi, blk) in blocks.iter().enumerate() {
        if (bi & 63) == 0 && should_stop(main_guard, deadline, cancel, fallback) {
            break;
        }
        match matcher.block_may_match(blk.block_text()) {
            Ok(false) => continue,
            Err(()) => {
                fallback.store(true, Ordering::Relaxed);
                break;
            }
            Ok(true) => {}
        }
        if matcher.kind == SimplePatKind::Contains {
            matcher.push_containing(blk, &mut hits);
            continue;
        }
        for lnum in blk.scan_lo..=blk.scan_hi {
            let line = blk.line_bytes(lnum);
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

/// Partitions `items` into `k` contiguous weight-balanced slices.
fn partition_by_weight<T>(items: &[T], k: usize, weight: impl Fn(&T) -> usize) -> Vec<&[T]> {
    if k <= 1 || items.len() <= 1 {
        return vec![items];
    }
    let total_weight: usize = items.iter().map(|item| weight(item).max(1)).sum();
    let target = (total_weight / k).max(1);
    let mut parts = Vec::with_capacity(k);
    let mut start = 0usize;
    let mut acc = 0usize;
    for (i, item) in items.iter().enumerate() {
        acc += weight(item).max(1);
        if parts.len() + 1 < k && acc >= target && i + 1 < items.len() {
            parts.push(&items[start..=i]);
            start = i + 1;
            acc = 0;
        }
    }
    if start < items.len() {
        parts.push(&items[start..]);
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
    main_guard: Option<&MainInterruptGuard>,
    deadline: Option<std::time::Instant>,
) -> Vec<LineHit> {
    use crate::large_file::SearchUnit;
    let mut hits = Vec::new();
    let mut scratch: Vec<u8> = Vec::new();
    for (ui, unit) in units.iter().enumerate() {
        if (ui & 7) == 0 && should_stop(main_guard, deadline, cancel, fallback) {
            break;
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
                scan_file_chunk_lines(raw, *first_lnum, is_dos, matcher, &mut hits);
            }
            SearchUnit::Owned { first_lnum, page } => {
                match matcher.block_may_match(page.text()) {
                    Ok(false) => continue,
                    Err(()) => {
                        fallback.store(true, Ordering::Relaxed);
                        break;
                    }
                    Ok(true) => {}
                }
                for i in 0..page.len() {
                    let line = strip_trailing_nul(page.line_slice(i));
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

/// Flushes dirty `memline` cache and snapshots large-file units for `[start_lnum..=end_lnum]`.
fn take_large_file_snapshot(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
) -> Option<crate::large_file::LargeFileSearchSnapshot> {
    // SAFETY: Caller guarantees main-thread ownership of `buf` and `ml`.
    unsafe {
        memline::reovim_ml_flush(buf, false);
        crate::large_file::search_snapshot(buf, start_lnum, end_lnum)
    }
}

fn scan_large_file_all(
    snap: &crate::large_file::LargeFileSearchSnapshot,
    pat: SimplePattern<'_>,
    main_guard: &MainInterruptGuard,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Vec<LineHit>> {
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
            Some(main_guard),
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

    let chunks = partition_by_weight(&snap.units, n_workers, |u| u.byte_len());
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
            Some(main_guard),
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

fn find_large_file_first(
    snap: &crate::large_file::LargeFileSearchSnapshot,
    dir: i32,
    pat: SimplePattern<'_>,
    main_guard: &MainInterruptGuard,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Option<i32>> {
    use crate::large_file::SearchUnit;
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
                      main_ctrl: Option<&MainInterruptGuard>|
     -> Option<i32> {
        let len = slice.len();
        let mut scratch: Vec<u8> = Vec::new();
        for step in 0..len {
            let local_i = if forward { step } else { len - 1 - step };
            let global_i = base_idx + local_i;
            if (step & 7) == 0 && should_stop(main_ctrl, deadline, &cancel, &fallback) {
                return None;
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
                    if let Some(hit) =
                        find_first_in_file_chunk(raw, *first_lnum, snap.is_dos, forward, &matcher)
                    {
                        if forward {
                            best_unit.fetch_min(global_i, Ordering::Relaxed);
                        } else {
                            best_unit.fetch_max(global_i + 1, Ordering::Relaxed);
                        }
                        return Some(hit);
                    }
                }
                SearchUnit::Owned { first_lnum, page } => {
                    match matcher.block_may_match(page.text()) {
                        Ok(false) => continue,
                        Err(()) => {
                            fallback.store(true, Ordering::Relaxed);
                            return None;
                        }
                        Ok(true) => {}
                    }
                    let matches = |&i: &usize| {
                        let line = strip_trailing_nul(page.line_slice(i));
                        matcher.match_line(line).is_some()
                    };
                    let found = if forward {
                        (0..page.len()).find(matches)
                    } else {
                        (0..page.len()).rev().find(matches)
                    };
                    if let Some(i) = found {
                        if forward {
                            best_unit.fetch_min(global_i, Ordering::Relaxed);
                        } else {
                            best_unit.fetch_max(global_i + 1, Ordering::Relaxed);
                        }
                        return Some(*first_lnum + i as i32);
                    }
                }
            }
        }
        None
    };

    if n_workers == 1 {
        let hit = scan_range(0, &snap.units, Some(main_guard));
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hit);
    }

    let chunks = partition_by_weight(&snap.units, n_workers, |u| u.byte_len());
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
        chunk_hits[main_idx] =
            scan_range(base_offsets[main_idx], chunks[main_idx], Some(main_guard));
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
/// in strictly ascending `lnum` order, aborting early once `deadline` is reached.
pub fn scan_matching_lines(
    buf: &mut LiveBufferMut<'_>,
    start_lnum: i32,
    end_lnum: i32,
    pat: SimplePattern<'_>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Vec<LineHit>> {
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    let main_guard = MainInterruptGuard;
    if crate::large_file::is_active(buf.as_ref()) {
        let Some(snap) = take_large_file_snapshot(buf.as_ptr(), start_lnum, end_lnum) else {
            return ScanOutcome::Fallback;
        };
        return scan_large_file_all(&snap, pat, &main_guard, deadline);
    }
    let Some((blocks, total_bytes)) = collect_blocks(buf, start_lnum, end_lnum) else {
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
            Some(&main_guard),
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

    let chunks = partition_by_weight(&blocks, n_workers, BlockView::byte_len);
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
            Some(&main_guard),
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

/// Lines in the first window of [`find_first_matching_line`], and the factor each later one grows by.
const FIRST_WINDOW_LINES: i32 = 64;
const WINDOW_GROWTH: i32 = 4;

/// The windows that cover `lo..=hi` in `dir` order: disjoint, adjacent, each larger than the last.
fn search_windows(lo: i32, hi: i32, dir: i32) -> impl Iterator<Item = (i32, i32)> {
    let mut rest = (lo <= hi).then_some((lo, hi));
    let mut size = FIRST_WINDOW_LINES;
    core::iter::from_fn(move || {
        let (lo, hi) = rest?;
        let window = if dir >= 0 {
            let end = lo.saturating_add(size - 1).min(hi);
            rest = (end < hi).then(|| (end + 1, hi));
            (lo, end)
        } else {
            let start = hi.saturating_sub(size - 1).max(lo);
            rest = (start > lo).then(|| (lo, start - 1));
            (start, hi)
        };
        size = size.saturating_mul(WINDOW_GROWTH);
        Some(window)
    })
}

/// Finds the first matching line in `[start_lnum..=end_lnum]` in `dir` order
/// (`dir == 1`: earliest `lnum`, `dir == -1`: latest `lnum`).
///
/// The cost follows the distance to the match, not the size of the range: callers that step
/// through every match of a buffer (completion, `search()` loops, `n`) stay linear in the buffer.
pub fn find_first_matching_line(
    buf: &mut LiveBufferMut<'_>,
    start_lnum: i32,
    end_lnum: i32,
    dir: i32,
    pat: SimplePattern<'_>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Option<i32>> {
    for (lo, hi) in search_windows(start_lnum, end_lnum, dir) {
        match find_first_in_window(buf, lo, hi, dir, pat, deadline) {
            ScanOutcome::Done(None) => {}
            outcome => return outcome,
        }
    }
    ScanOutcome::Done(None)
}

/// Finds the first matching line of one window using parallel SIMD.
///
/// Uses an atomic `best_block_idx` bound so workers immediately prune blocks worse
/// than an already-found match.
fn find_first_in_window(
    buf: &mut LiveBufferMut<'_>,
    start_lnum: i32,
    end_lnum: i32,
    dir: i32,
    pat: SimplePattern<'_>,
    deadline: Option<std::time::Instant>,
) -> ScanOutcome<Option<i32>> {
    if deadline.is_some_and(|d| std::time::Instant::now() >= d) {
        return ScanOutcome::Interrupted;
    }
    let main_guard = MainInterruptGuard;
    if crate::large_file::is_active(buf.as_ref()) {
        let Some(snap) = take_large_file_snapshot(buf.as_ptr(), start_lnum, end_lnum) else {
            return ScanOutcome::Fallback;
        };
        return find_large_file_first(&snap, dir, pat, &main_guard, deadline);
    }
    let Some((blocks, total_bytes)) = collect_blocks(buf, start_lnum, end_lnum) else {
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
                      slice: &[BlockView<'_>],
                      main_ctrl: Option<&MainInterruptGuard>|
     -> Option<i32> {
        let len = slice.len();
        for step in 0..len {
            let local_i = if forward { step } else { len - 1 - step };
            let global_i = base_idx + local_i;
            if (step & 63) == 0 && should_stop(main_ctrl, deadline, &cancel, &fallback) {
                return None;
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
            let clean = match matcher.look(blk.block_text()) {
                Literal::Absent => continue,
                Literal::OtherForm => {
                    fallback.store(true, Ordering::Relaxed);
                    return None;
                }
                Literal::Found(clean) => blk.text_start + clean,
            };
            let matches = |&lnum: &i32| matcher.match_line(blk.line_bytes(lnum)).is_some();
            let mut lines = blk.scan_lo..=blk.scan_hi;
            let (hit, first, last) = if forward {
                let hit = lines.find(matches);
                (hit, blk.scan_lo, hit.unwrap_or(blk.scan_hi))
            } else {
                let hit = lines.rfind(matches);
                (hit, hit.unwrap_or(blk.scan_lo), blk.scan_hi)
            };
            // No line up to the match may have a character in another form.
            let from = blk.line_span(last).start.max(clean);
            let seen = blk.raw.get(from..blk.line_span(first).end);
            if seen.is_some_and(|text| matcher.scan.has_other_form(text)) {
                fallback.store(true, Ordering::Relaxed);
                return None;
            }
            if hit.is_some() {
                if forward {
                    best_block.fetch_min(global_i, Ordering::Relaxed);
                } else {
                    best_block.fetch_max(global_i + 1, Ordering::Relaxed);
                }
                return hit;
            }
        }
        None
    };

    if n_workers == 1 {
        let hit = scan_range(0, &blocks, Some(&main_guard));
        if cancel.load(Ordering::Relaxed) {
            return ScanOutcome::Interrupted;
        }
        if fallback.load(Ordering::Relaxed) {
            return ScanOutcome::Fallback;
        }
        return ScanOutcome::Done(hit);
    }

    let chunks = partition_by_weight(&blocks, n_workers, BlockView::byte_len);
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
        chunk_hits[main_idx] =
            scan_range(base_offsets[main_idx], chunks[main_idx], Some(&main_guard));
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
        // Bytes that do not decide the match alone: composing characters, a cluster, and
        // characters an invalid byte can stand for.
        for text in [
            "\u{301}",
            "e\u{301}",
            "a\u{ff}",
            "é",
            "👨\u{200d}👩",
            "\u{1100}\u{1161}",
        ] {
            assert!(
                parse_simple_pattern(text.as_bytes(), false).is_none(),
                "{text}"
            );
        }
        for text in ["한글", "a→b", "日本", "👍", "\u{100}"] {
            assert!(
                parse_simple_pattern(text.as_bytes(), false).is_some(),
                "{text}"
            );
        }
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

    #[test]
    fn block_view_extracts_lines_safely() {
        // Layout mirrors DataBlock: lines grow downward from `raw.len()`.
        // Line 1 (idx 0): "foo\0" at [6..10]
        // Line 2 (idx 1): "\0"    at [5..6]
        // Line 3 (idx 2): "bar\0" at [1..5]
        let raw = b"\0bar\0\0foo\0";
        let indices = [6u32, 5u32, 1u32].map(u32::to_ne_bytes);
        let view = BlockView {
            raw,
            text_start: 1,
            indices: &indices,
            low: 10,
            scan_lo: 10,
            scan_hi: 12,
        };
        assert_eq!(view.byte_len(), 9);
        assert_eq!(view.block_text(), &raw[1..]);
        assert_eq!(view.line_bytes(10), b"foo");
        assert_eq!(view.line_bytes(11), b"");
        assert_eq!(view.line_bytes(12), b"bar");
    }

    #[test]
    fn a_walk_over_the_hits_finds_what_each_line_tells() {
        let lines = [
            "a hit",
            "",
            "hit hit",
            "none",
            "hi",
            "t",
            "hit\u{301}",
            "hit\u{301} hit",
            "x HIT",
            "hit",
        ];
        let mut raw = Vec::new();
        let mut indices = Vec::new();
        for line in lines.iter().rev() {
            indices.push((raw.len() as u32).to_ne_bytes());
            raw.extend_from_slice(line.as_bytes());
            raw.push(0);
        }
        indices.reverse();
        for ignore_case in [false, true] {
            let matcher = PreparedMatcher::new(parse_simple_pattern(b"hit", ignore_case).unwrap());
            for (scan_lo, scan_hi) in (5..15).flat_map(|lo| (lo..15).map(move |hi| (lo, hi))) {
                let blk = BlockView {
                    raw: &raw,
                    text_start: 0,
                    indices: &indices,
                    low: 5,
                    scan_lo,
                    scan_hi,
                };
                let mut hits = Vec::new();
                matcher.push_containing(&blk, &mut hits);
                let expected: Vec<_> = (scan_lo..=scan_hi)
                    .filter_map(|lnum| {
                        let needs_combining_verify = matcher.match_line(blk.line_bytes(lnum))?;
                        Some(LineHit {
                            lnum,
                            needs_combining_verify,
                        })
                    })
                    .collect();
                assert_eq!(hits, expected, "{scan_lo}..={scan_hi}");
            }
        }
    }

    #[test]
    fn file_chunk_line_scanners_handle_unix_and_dos() {
        let pat = parse_simple_pattern(b"hit", false).unwrap();
        let matcher = PreparedMatcher::new(pat);
        let raw = b"alpha\r\nhit one\r\nbeta\r\nhit two";
        let mut hits = Vec::new();
        scan_file_chunk_lines(raw, 10, true, &matcher, &mut hits);
        assert_eq!(
            hits,
            vec![
                LineHit {
                    lnum: 11,
                    needs_combining_verify: false
                },
                LineHit {
                    lnum: 13,
                    needs_combining_verify: false
                },
            ]
        );
        assert_eq!(
            find_first_in_file_chunk(raw, 10, true, true, &matcher),
            Some(11)
        );
        assert_eq!(
            find_first_in_file_chunk(raw, 10, true, false, &matcher),
            Some(13)
        );
    }

    #[test]
    fn search_windows_cover_the_range_once_in_search_order() {
        for (lo, hi) in [
            (1, 1),
            (5, 4),
            (3, 66),
            (3, 67),
            (1, 1_000_000),
            (i32::MAX - 9, i32::MAX),
        ] {
            let forward: Vec<_> = search_windows(lo, hi, 1).collect();
            let mut next = i64::from(lo);
            for &(a, b) in &forward {
                assert_eq!(i64::from(a), next);
                assert!(a <= b);
                next = i64::from(b) + 1;
            }
            assert_eq!(next, i64::from(hi).max(i64::from(lo) - 1) + 1);
            let mut prev = i64::from(hi);
            for (a, b) in search_windows(lo, hi, -1) {
                assert_eq!(i64::from(b), prev);
                assert!(a <= b);
                prev = i64::from(a) - 1;
            }
            assert_eq!(prev, i64::from(lo).min(i64::from(hi) + 1) - 1);
            assert!(forward.len() <= 10);
        }
    }

    #[test]
    fn partition_by_weight_balances_contiguous_slices() {
        let items = [10usize, 10, 10, 10];
        let parts = partition_by_weight(&items, 2, |&x| x);
        assert_eq!(parts, vec![&items[0..2], &items[2..4]]);
    }
}
