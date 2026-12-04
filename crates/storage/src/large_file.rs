//! Large-file lazy `pread` storage with SIMD sparse line index and CoW piece-table (`WS-S1`/`WS-S2`).
//!
//! For regular UTF-8 files above `LARGE_FILE_THRESHOLD` (default 16 MiB), avoids copying the entire
//! file into 4 KiB `memline` `DataBlock`s:
//! - Streams the file once via `pread` (`File::read_at`) in 1 MiB chunks using `memchr` SIMD to
//!   validate UTF-8/NUL/CRLF and record a sparse checkpoint `u64` byte offset every 64 lines.
//! - Retains a `dup()`'d `File` handle so external `unlink()` keeps the inode alive and external
//!   `truncate(0)` returns EOF (`0` bytes read) instead of ever triggering hardware `SIGBUS`.
//! - Serves random/sequential `ml_get` through a 16-slot LRU 64-line block cache (~1 MiB RSS).
//! - Handles `ml_replace`, `ml_append`, and `ml_delete` via a Copy-on-Write piece-table of line
//!   spans (`LineSpan::File` vs `LineSpan::Owned`), keeping unmodified regions zero-copy on disk.
//! - Exposes `is_same_backing_file` so `:w` overwriting the same inode writes to a sibling temp
//!   file and atomically `rename()`s without truncating its own backing file.

use core::ffi::c_void;
use core::ptr;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::fs::File;
use std::io::Write;
use std::mem::ManuallyDrop;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::os::unix::io::FromRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Default threshold above which regular UTF-8 files use lazy `LargeFileStore` (16 MiB).
pub const DEFAULT_LARGE_FILE_THRESHOLD: u64 = 16 * 1024 * 1024;
/// Number of lines per sparse checkpoint block (2M lines -> 3,906 checkpoints = 31 KiB).
const BLOCK_LINES: u32 = 512;
/// Streaming index chunk size (1 MiB, freed immediately after indexing).
const SCAN_CHUNK_BYTES: usize = 1024 * 1024;
/// Number of decoded 64-line blocks retained in the per-buffer LRU cache.
const CACHE_SLOTS: usize = 16;
/// Offset of `handle_T handle` (`b_fnum`) in `buf_T`.
const OFF_B_FNUM: usize = 0;

static ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static STORES: RefCell<HashMap<usize, LargeFileStore>> = RefCell::new(HashMap::new());
}

/// Returns the active large-file byte threshold (honors `RVIM_LARGE_FILE_THRESHOLD` for tests).
pub fn threshold_bytes() -> u64 {
    std::env::var("RVIM_LARGE_FILE_THRESHOLD")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_LARGE_FILE_THRESHOLD)
}

/// Fast-path guard checked on hot `memline` entry points (1 relaxed atomic load when no large
/// files are open).
#[inline(always)]
pub fn has_active() -> bool {
    ACTIVE_COUNT.load(Ordering::Relaxed) != 0
}

#[inline]
unsafe fn buf_fnum(buf: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live `buf_T*`; `handle` (`b_fnum`) is at offset 0.
    unsafe { *buf.byte_add(OFF_B_FNUM).cast::<i32>() }
}

/// Returns whether `buf` is currently backed by a `LargeFileStore`.
#[inline]
pub unsafe fn is_active(buf: *mut c_void) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow(|m| m.get(&(buf as usize)).is_some_and(|s| s.fnum == fnum))
}

/// Detaches and drops any `LargeFileStore` attached to `buf`, closing its backing `File` fd.
pub fn detach(buf: *mut c_void) {
    if !has_active() || buf.is_null() {
        return;
    }
    let removed = STORES.with_borrow_mut(|m| m.remove(&(buf as usize)).is_some());
    if removed {
        ACTIVE_COUNT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Returns the number of currently active `LargeFileStore` instances (diagnostic/leak check).
pub fn active_count() -> usize {
    ACTIVE_COUNT.load(Ordering::Relaxed)
}

enum LineSpan {
    /// Unmodified contiguous lines from the backing file (`orig_start` is 0-based).
    /// `byte_start` / `byte_end` cache the exact file byte range `[orig_start, orig_start + count)`
    /// (`u64::MAX` = uncomputed sentinel), so `find_offset` and `stream_write_range` skip full
    /// `File` spans in O(1) without `pread` syscalls.
    File {
        orig_start: u32,
        count: u32,
        byte_start: u64,
        byte_end: u64,
    },
    /// CoW modified/inserted lines stored on the heap (each NUL-terminated).
    Owned(Vec<Box<[u8]>>),
}

impl LineSpan {
    #[inline]
    fn len(&self) -> u32 {
        match self {
            Self::File { count, .. } => *count,
            Self::Owned(v) => v.len() as u32,
        }
    }
}

/// Maximum spans per `SpanChunk` before splitting into two balanced chunks (`WS-R1`).
const SPAN_CHUNK_MAX: usize = 64;

struct SpanChunk {
    spans: Vec<LineSpan>,
    total_lines: u32,
    /// Exact sum of `(byte_end - byte_start)` across `File` spans in this chunk,
    /// or `u64::MAX` if any `File` span has uncomputed byte bounds.
    file_bytes: u64,
    file_lines: u32,
    /// Exact sum of `line_nul.len()` across `Owned` lines in this chunk.
    owned_lf_bytes: u64,
    owned_lines: u32,
}

impl SpanChunk {
    fn from_spans(spans: Vec<LineSpan>) -> Self {
        let mut c = Self {
            spans,
            total_lines: 0,
            file_bytes: 0,
            file_lines: 0,
            owned_lf_bytes: 0,
            owned_lines: 0,
        };
        c.recompute_meta();
        c
    }

    fn recompute_meta(&mut self) {
        let mut total_lines = 0u32;
        let mut file_bytes = 0u64;
        let mut file_bytes_valid = true;
        let mut file_lines = 0u32;
        let mut owned_lf_bytes = 0u64;
        let mut owned_lines = 0u32;
        for sp in &self.spans {
            match sp {
                LineSpan::File {
                    count,
                    byte_start,
                    byte_end,
                    ..
                } => {
                    total_lines += *count;
                    file_lines += *count;
                    if *byte_start == u64::MAX || *byte_end == u64::MAX {
                        file_bytes_valid = false;
                    } else if file_bytes_valid {
                        file_bytes += *byte_end - *byte_start;
                    }
                }
                LineSpan::Owned(v) => {
                    let n = v.len() as u32;
                    total_lines += n;
                    owned_lines += n;
                    for line_nul in v {
                        owned_lf_bytes += line_nul.len() as u64;
                    }
                }
            }
        }
        self.total_lines = total_lines;
        self.file_bytes = if file_bytes_valid {
            file_bytes
        } else {
            u64::MAX
        };
        self.file_lines = file_lines;
        self.owned_lf_bytes = owned_lf_bytes;
        self.owned_lines = owned_lines;
    }

    /// Exact byte size of all lines in this chunk under `(dos, eol_delta)` if all `File` spans
    /// have cached byte bounds.
    #[inline]
    fn total_byte_size(&self, dos: i32, eol_delta: i64) -> Option<i64> {
        if self.file_bytes == u64::MAX {
            return None;
        }
        let fb = self.file_bytes as i64 + i64::from(self.file_lines) * eol_delta;
        let ob = self.owned_lf_bytes as i64 + i64::from(self.owned_lines) * i64::from(dos);
        Some(fb + ob)
    }
}

/// 2-level chunked span rope (`WS-R1`): keeps per-chunk line & byte sums so `locate`,
/// `find_offset`, `insert_line`, `replace_line`, and `delete_range` avoid O(N) full-table shifts
/// and O(N) scans during large `:g/pat/d` or `:%s` workloads.
struct SpanTree {
    chunks: Vec<SpanChunk>,
}

impl SpanTree {
    fn from_spans(spans: Vec<LineSpan>) -> Self {
        Self {
            chunks: vec![SpanChunk::from_spans(spans)],
        }
    }

    fn iter(&self) -> impl Iterator<Item = &LineSpan> {
        self.chunks.iter().flat_map(|c| c.spans.iter())
    }

    fn span_count_hint(&self) -> usize {
        self.chunks.iter().map(|c| c.spans.len()).sum()
    }

    /// Locates 1-based `lnum` -> `(chunk_idx, span_idx_in_chunk, offset_in_span)`.
    fn locate(&self, lnum: i32, total_lines: i32) -> Option<(usize, usize, usize)> {
        if lnum < 1 || lnum > total_lines {
            return None;
        }
        let mut rem = (lnum - 1) as u32;
        for (ci, chunk) in self.chunks.iter().enumerate() {
            if rem < chunk.total_lines {
                for (si, sp) in chunk.spans.iter().enumerate() {
                    let len = sp.len();
                    if rem < len {
                        return Some((ci, si, rem as usize));
                    }
                    rem -= len;
                }
                return None;
            }
            rem -= chunk.total_lines;
        }
        None
    }

    fn split_if_oversized(&mut self, ci: usize) {
        if self.chunks[ci].spans.len() > SPAN_CHUNK_MAX {
            let mid = self.chunks[ci].spans.len() / 2;
            let right_spans = self.chunks[ci].spans.split_off(mid);
            self.chunks[ci].recompute_meta();
            self.chunks
                .insert(ci + 1, SpanChunk::from_spans(right_spans));
        }
    }

    fn coalesce_around(&mut self, ci: usize, center: usize) {
        let chunk = &mut self.chunks[ci];
        let start = center.saturating_sub(1);
        let mut i = start;
        let mut changed = false;
        while i + 1 < chunk.spans.len() && i <= center + 2 {
            let both_owned = matches!(
                (&chunk.spans[i], &chunk.spans[i + 1]),
                (LineSpan::Owned(_), LineSpan::Owned(_))
            );
            if both_owned {
                let next = match chunk.spans.remove(i + 1) {
                    LineSpan::Owned(v) => v,
                    _ => unreachable!(),
                };
                if let LineSpan::Owned(cur) = &mut chunk.spans[i] {
                    cur.extend(next);
                }
                changed = true;
            } else {
                i += 1;
            }
        }
        if changed {
            chunk.recompute_meta();
        }
    }

    fn reset_single_empty(&mut self) {
        self.chunks.clear();
        self.chunks
            .push(SpanChunk::from_spans(vec![LineSpan::Owned(vec![
                Box::from(&[0u8][..]),
            ])]));
    }
}

/// Sorted ascending 1-based marked line set with O(1) uniform suffix shift (`WS-R1`).
/// During `:g/pat/d`, all remaining marks after `pop_first_ge` are strictly greater than
/// the deleted line, so `shift_delete` updates `shift_delta` in O(1) with zero allocations.
#[derive(Default)]
struct MarkedLines {
    lines: VecDeque<i32>,
    shift_delta: i32,
}

impl MarkedLines {
    fn clear(&mut self) {
        self.lines.clear();
        self.shift_delta = 0;
    }

    fn materialize(&mut self) {
        if self.shift_delta != 0 {
            let d = self.shift_delta;
            for v in &mut self.lines {
                *v += d;
            }
            self.shift_delta = 0;
        }
    }

    fn insert(&mut self, lnum: i32) {
        if let Some(&back) = self.lines.back() {
            let eff_back = back + self.shift_delta;
            if lnum > eff_back {
                self.lines.push_back(lnum - self.shift_delta);
                return;
            }
            if lnum == eff_back {
                return;
            }
        } else {
            self.shift_delta = 0;
            self.lines.push_back(lnum);
            return;
        }
        self.materialize();
        let slice = self.lines.make_contiguous();
        if let Err(pos) = slice.binary_search(&lnum) {
            self.lines.insert(pos, lnum);
        }
    }

    fn remove(&mut self, lnum: i32) {
        if self.lines.is_empty() {
            return;
        }
        self.materialize();
        let slice = self.lines.make_contiguous();
        if let Ok(pos) = slice.binary_search(&lnum) {
            self.lines.remove(pos);
        }
    }

    fn contains(&self, lnum: i32) -> bool {
        if self.lines.is_empty() {
            return false;
        }
        let target = lnum - self.shift_delta;
        let (a, b) = self.lines.as_slices();
        a.binary_search(&target).is_ok() || b.binary_search(&target).is_ok()
    }

    fn pop_first_ge(&mut self, min_lnum: i32) -> i32 {
        if let Some(&front) = self.lines.front() {
            let eff = front + self.shift_delta;
            if eff >= min_lnum {
                self.lines.pop_front();
                if self.lines.is_empty() {
                    self.shift_delta = 0;
                }
                return eff;
            }
        } else {
            return 0;
        }
        self.materialize();
        let slice = self.lines.make_contiguous();
        let idx = slice.partition_point(|&v| v < min_lnum);
        if idx < self.lines.len() {
            self.lines.remove(idx).unwrap_or(0)
        } else {
            0
        }
    }

    fn shift_insert(&mut self, after_lnum: i32) {
        if let Some(&front) = self.lines.front() {
            if front + self.shift_delta > after_lnum {
                self.shift_delta += 1;
                return;
            }
            self.materialize();
            for v in &mut self.lines {
                if *v > after_lnum {
                    *v += 1;
                }
            }
        }
    }

    fn shift_delete(&mut self, start: i32, end: i32) {
        let Some(&front) = self.lines.front() else {
            return;
        };
        let n = end - start + 1;
        if front + self.shift_delta > end {
            self.shift_delta -= n;
            return;
        }
        if let Some(&back) = self.lines.back()
            && back + self.shift_delta < start
        {
            return;
        }
        self.materialize();
        let mut write = 0usize;
        let len = self.lines.len();
        for read in 0..len {
            let l = self.lines[read];
            if l < start {
                self.lines[write] = l;
                write += 1;
            } else if l > end {
                self.lines[write] = l - n;
                write += 1;
            }
        }
        self.lines.truncate(write);
    }
}

struct CacheSlot {
    block_idx: u32,
    last_used: u64,
    /// Packed NUL-terminated lines for this `BLOCK_LINES`-line block (capacity reused on eviction).
    data: Vec<u8>,
    /// `(start, len_with_nul)` inside `data` for each line in this block.
    lines: Vec<(u32, u32)>,
}

/// Result of streaming-indexing a large file via `pread`.
pub struct IndexedFile {
    pub file: File,
    pub dev: u64,
    pub ino: u64,
    pub file_size: u64,
    pub is_dos: bool,
    pub switched_to_unix: bool,
    pub checkpoints: Vec<u64>,
    pub line_count: i32,
    /// Bytes consumed from `body` (after `bom_len`), ending right after the last `\n`.
    pub consumed: usize,
    /// Trailing bytes after the last `\n` (empty if file ends with `\n`).
    pub tail: Vec<u8>,
}

/// Validates UTF-8, checks for NUL/CRLF, and builds a sparse 64-line checkpoint table by
/// streaming `fd` with `pread` (`File::read_at`) in 1 MiB chunks. Never uses `mmap`.
///
/// Returns `None` if the file contains invalid UTF-8, embedded NUL, exceeds `i32::MAX / 2` lines,
/// or fails I/O.
pub unsafe fn index_fd_streaming(
    fd: i32,
    bom_len: usize,
    file_size: u64,
    want_dos: bool,
    allow_unix_fallback: bool,
) -> Option<IndexedFile> {
    // SAFETY: Caller passes a valid open `fd`; `dup` creates an independent fd owned by `File`.
    let dup_fd = unsafe { reovim_base::libc_ext::dup(fd) };
    if dup_fd < 0 {
        return None;
    }
    // SAFETY: `dup_fd` is a newly created valid file descriptor.
    let file = unsafe { File::from_raw_fd(dup_fd) };
    let meta = file.metadata().ok()?;
    let dev = meta.dev();
    let ino = meta.ino();

    let body_start = bom_len as u64;
    if file_size < body_start {
        return None;
    }
    let body_len = file_size - body_start;
    if body_len == 0 {
        return None;
    }

    let mut buf = vec![0u8; SCAN_CHUNK_BYTES];
    let mut checkpoints: Vec<u64> = Vec::with_capacity(((body_len / 4096) as usize).max(64));
    checkpoints.push(body_start);

    let mut line_count: u64 = 0;
    let mut last_nl_abs: Option<u64> = None;
    let mut has_bare_lf = false;
    let mut prev_was_cr = false;

    // Incomplete trailing UTF-8 bytes carried across 1 MiB chunk boundaries (at most 3 bytes).
    let mut utf8_carry = [0u8; 4];
    let mut utf8_carry_len: usize = 0;

    let mut offset = body_start;
    while offset < file_size {
        let to_read = ((file_size - offset) as usize).min(SCAN_CHUNK_BYTES);
        let n = read_at_exact_or_eof(&file, &mut buf[..to_read], offset)?;
        if n == 0 {
            // File was truncated externally while indexing; bail out to safe fallback.
            return None;
        }
        let chunk = &buf[..n];

        // 1. Reject embedded NUL bytes (fall back to standard readfile).
        if memchr::memchr(0, chunk).is_some() {
            return None;
        }

        // 2. Validate UTF-8 across chunk boundary.
        let mut validate_start = 0usize;
        if utf8_carry_len > 0 {
            let need = utf8_expected_len(utf8_carry[0]);
            if need == 0 || need > 4 {
                return None;
            }
            let take = (need - utf8_carry_len).min(chunk.len());
            utf8_carry[utf8_carry_len..utf8_carry_len + take].copy_from_slice(&chunk[..take]);
            utf8_carry_len += take;
            validate_start = take;
            if utf8_carry_len == need {
                if core::str::from_utf8(&utf8_carry[..need]).is_err() {
                    return None;
                }
                utf8_carry_len = 0;
            } else {
                // Still incomplete; continue to next chunk.
                offset += n as u64;
                continue;
            }
        }
        let rem = &chunk[validate_start..];
        if let Err(e) = core::str::from_utf8(rem) {
            if e.error_len().is_some() {
                return None;
            }
            let valid_up_to = e.valid_up_to();
            let tail_utf8 = &rem[valid_up_to..];
            if tail_utf8.len() > 3 {
                return None;
            }
            utf8_carry[..tail_utf8.len()].copy_from_slice(tail_utf8);
            utf8_carry_len = tail_utf8.len();
        }

        // 3. SIMD newline scan: count lines, record every 64th line start offset, check bare LF.
        for nl in memchr::memchr_iter(b'\n', chunk) {
            if want_dos && !has_bare_lf {
                let preceded_by_cr = if nl == 0 {
                    prev_was_cr
                } else {
                    chunk[nl - 1] == b'\r'
                };
                if !preceded_by_cr {
                    has_bare_lf = true;
                }
            }
            line_count += 1;
            let next_line_abs = offset + nl as u64 + 1;
            last_nl_abs = Some(next_line_abs);
            if line_count.is_multiple_of(u64::from(BLOCK_LINES)) {
                checkpoints.push(next_line_abs);
            }
        }
        prev_was_cr = chunk[n - 1] == b'\r';
        offset += n as u64;
    }

    if utf8_carry_len != 0 {
        return None;
    }
    if line_count == 0 || line_count > i64::from(i32::MAX / 2) as u64 {
        return None;
    }

    let (is_dos, switched_to_unix) = if want_dos && has_bare_lf {
        if allow_unix_fallback {
            (false, true)
        } else {
            return None;
        }
    } else {
        (want_dos, false)
    };

    let body_consumed_abs = last_nl_abs.unwrap_or(body_start);
    if checkpoints.last().copied() != Some(body_consumed_abs) {
        checkpoints.push(body_consumed_abs);
    }

    let tail_len = (file_size - body_consumed_abs) as usize;
    let mut tail = Vec::new();
    if tail_len > 0 {
        tail.resize(tail_len, 0);
        let got = read_at_exact_or_eof(&file, &mut tail, body_consumed_abs)?;
        tail.truncate(got);
    }

    Some(IndexedFile {
        file,
        dev,
        ino,
        file_size,
        is_dos,
        switched_to_unix,
        checkpoints,
        line_count: line_count as i32,
        consumed: (body_consumed_abs - body_start) as usize,
        tail,
    })
}

#[inline]
fn utf8_expected_len(lead: u8) -> usize {
    if lead < 0x80 {
        1
    } else if (lead & 0xE0) == 0xC0 {
        2
    } else if (lead & 0xF0) == 0xE0 {
        3
    } else if (lead & 0xF8) == 0xF0 {
        4
    } else {
        0
    }
}

pub(crate) fn read_at_exact_or_eof(
    file: &File,
    mut buf: &mut [u8],
    mut offset: u64,
) -> Option<usize> {
    let mut total = 0usize;
    while !buf.is_empty() {
        match file.read_at(buf, offset) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                offset += n as u64;
                buf = &mut buf[n..];
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    Some(total)
}

pub struct LargeFileStore {
    fnum: i32,
    file: File,
    dev: u64,
    ino: u64,
    is_dos: bool,
    checkpoints: Vec<u64>,
    spans: SpanTree,
    total_lines: i32,
    cache: Vec<CacheSlot>,
    clock: u64,
    /// Scratch empty NUL-terminated line returned if backing file was externally truncated.
    empty_line: Box<[u8]>,
    /// Marked 1-based line numbers for `:global` / `:vglobal`.
    marked: MarkedLines,
    /// O(1) sequential access cursor cache (`WS-R1`): caches the last located span
    /// `(span_first_lnum, span_last_lnum, chunk_idx, span_idx)` and the last decoded
    /// cache slot `(block_idx, slot_idx)` so sequential `get_line(n, n+1, ...)` avoids
    /// repeated `SpanTree::locate` and `cache` scans.
    last_locate: Option<(i32, i32, usize, usize)>,
    last_slot: Option<(u32, usize)>,
}

impl LargeFileStore {
    fn from_indexed(fnum: i32, idx: IndexedFile) -> Self {
        let mut spans = Vec::with_capacity(4);
        let byte_start = idx.checkpoints.first().copied().unwrap_or(0);
        let byte_end = idx.checkpoints.last().copied().unwrap_or(byte_start);
        spans.push(LineSpan::File {
            orig_start: 0,
            count: idx.line_count as u32,
            byte_start,
            byte_end,
        });
        // Match `ml_append_bulk_current` contract: trailing empty placeholder line N+1 that
        // `readfile` removes after handling any `tail`.
        spans.push(LineSpan::Owned(vec![Box::from(&[0u8][..])]));
        Self {
            fnum,
            file: idx.file,
            dev: idx.dev,
            ino: idx.ino,
            is_dos: idx.is_dos,
            checkpoints: idx.checkpoints,
            spans: SpanTree::from_spans(spans),
            total_lines: idx.line_count + 1,
            cache: Vec::with_capacity(CACHE_SLOTS),
            clock: 0,
            empty_line: Box::from(&[0u8][..]),
            marked: MarkedLines::default(),
            last_locate: None,
            last_slot: None,
        }
    }

    /// Locates 1-based `lnum` -> `(chunk_idx, span_idx, offset_within_span)`.
    fn locate(&self, lnum: i32) -> Option<(usize, usize, usize)> {
        self.spans.locate(lnum, self.total_lines)
    }

    fn load_block(&mut self, block_idx: u32) -> usize {
        self.clock = self.clock.wrapping_add(1);
        let clk = self.clock;
        if let Some(pos) = self.cache.iter().position(|s| s.block_idx == block_idx) {
            self.cache[pos].last_used = clk;
            return pos;
        }

        let idx = if self.cache.len() < CACHE_SLOTS {
            self.cache.push(CacheSlot {
                block_idx,
                last_used: clk,
                data: Vec::new(),
                lines: Vec::with_capacity(BLOCK_LINES as usize),
            });
            self.cache.len() - 1
        } else {
            let evict = self
                .cache
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.last_used)
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.cache[evict].block_idx = block_idx;
            self.cache[evict].last_used = clk;
            self.cache[evict].data.clear();
            self.cache[evict].lines.clear();
            evict
        };

        let b = block_idx as usize;
        if b + 1 < self.checkpoints.len() {
            let start_off = self.checkpoints[b];
            let end_off = self.checkpoints[b + 1];
            let raw_len = end_off.saturating_sub(start_off) as usize;
            let slot = &mut self.cache[idx];
            slot.data.resize(raw_len, 0);
            let got =
                read_at_exact_or_eof(&self.file, &mut slot.data[..raw_len], start_off).unwrap_or(0);
            slot.data.truncate(got);

            let mut pos = 0usize;
            for nl in memchr::memchr_iter(b'\n', &slot.data) {
                let mut end = nl;
                if self.is_dos && end > pos && slot.data[end - 1] == b'\r' {
                    end -= 1;
                }
                slot.lines.push((pos as u32, (end - pos + 1) as u32));
                pos = nl + 1;
            }
            for &(s, l) in &slot.lines {
                slot.data[(s + l - 1) as usize] = 0;
            }
            if pos < got {
                let mut end = got;
                if self.is_dos && end > pos && slot.data[end - 1] == b'\r' {
                    end -= 1;
                    slot.data[end] = 0;
                } else {
                    slot.data.push(0);
                }
                slot.lines.push((pos as u32, (end - pos + 1) as u32));
            }
        } else {
            self.cache[idx].data.push(0);
        }

        self.last_slot = Some((block_idx, idx));
        idx
    }

    fn get_line(&mut self, lnum: i32) -> (*mut u8, usize) {
        let (ci, si, off) = if let Some((lo, hi, ci, si)) = self.last_locate
            && lnum >= lo
            && lnum <= hi
        {
            (ci, si, (lnum - lo) as usize)
        } else {
            let Some((ci, si, off)) = self.locate(lnum) else {
                return (self.empty_line.as_mut_ptr(), 1);
            };
            let sp_len = self.spans.chunks[ci].spans[si].len() as i32;
            let lo = lnum - off as i32;
            self.last_locate = Some((lo, lo + sp_len - 1, ci, si));
            (ci, si, off)
        };
        match &mut self.spans.chunks[ci].spans[si] {
            LineSpan::Owned(lines) => {
                let b = &mut lines[off];
                (b.as_mut_ptr(), b.len())
            }
            LineSpan::File { orig_start, .. } => {
                let orig_line = *orig_start + off as u32;
                let block_idx = orig_line / BLOCK_LINES;
                let in_block = (orig_line % BLOCK_LINES) as usize;
                let slot_idx = if let Some((lb, ls)) = self.last_slot
                    && lb == block_idx
                {
                    ls
                } else {
                    let s = self.load_block(block_idx);
                    self.last_slot = Some((block_idx, s));
                    s
                };
                let slot = &mut self.cache[slot_idx];
                if let Some(&(s, l)) = slot.lines.get(in_block) {
                    // SAFETY: `s` is within `slot.data` and slice ends with NUL.
                    let ptr = unsafe { slot.data.as_mut_ptr().add(s as usize) };
                    (ptr, l as usize)
                } else {
                    // External truncation shortened this block: return empty line safely (no SIGBUS).
                    (self.empty_line.as_mut_ptr(), 1)
                }
            }
        }
    }

    fn make_file_span(
        &self,
        orig_start: u32,
        count: u32,
        known_start: Option<u64>,
        known_end: Option<u64>,
    ) -> LineSpan {
        let byte_start = known_start
            .filter(|&v| v != u64::MAX)
            .or_else(|| self.orig_line_byte_offset(orig_start))
            .unwrap_or(u64::MAX);
        let byte_end = known_end
            .filter(|&v| v != u64::MAX)
            .or_else(|| self.orig_line_byte_offset(orig_start + count))
            .unwrap_or(u64::MAX);
        LineSpan::File {
            orig_start,
            count,
            byte_start,
            byte_end,
        }
    }

    fn replace_line(&mut self, lnum: i32, bytes_with_nul: &[u8]) {
        let Some((ci, si, off)) = self.locate(lnum) else {
            return;
        };
        let owned = make_nul_boxed(bytes_with_nul);
        let file_info = match &mut self.spans.chunks[ci].spans[si] {
            LineSpan::Owned(lines) => {
                let old_len = lines[off].len() as u64;
                let new_len = owned.len() as u64;
                lines[off] = owned;
                self.spans.chunks[ci].owned_lf_bytes =
                    self.spans.chunks[ci].owned_lf_bytes + new_len - old_len;
                return;
            }
            LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            } => (*orig_start, *count, *byte_start, *byte_end),
        };
        let (orig, cnt, b_start, b_end) = file_info;
        let before = off as u32;
        let after = cnt - before - 1;
        let mut replacement = Vec::with_capacity(3);
        if before > 0 {
            replacement.push(self.make_file_span(orig, before, Some(b_start), None));
        }
        replacement.push(LineSpan::Owned(vec![owned]));
        if after > 0 {
            replacement.push(self.make_file_span(orig + before + 1, after, None, Some(b_end)));
        }
        self.spans.chunks[ci].spans.splice(si..=si, replacement);
        self.spans.chunks[ci].recompute_meta();
        self.spans.coalesce_around(ci, si);
        self.spans.split_if_oversized(ci);
        self.last_locate = None;
    }

    fn shift_marked_insert(&mut self, after_lnum: i32) {
        self.marked.shift_insert(after_lnum);
    }

    fn insert_line(&mut self, after_lnum: i32, bytes_with_nul: &[u8]) {
        self.last_locate = None;
        let owned = make_nul_boxed(bytes_with_nul);
        let owned_len = owned.len() as u64;
        if after_lnum <= 0 {
            let chunk = &mut self.spans.chunks[0];
            if let Some(LineSpan::Owned(v)) = chunk.spans.first_mut() {
                v.insert(0, owned);
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += owned_len;
            } else {
                chunk.spans.insert(0, LineSpan::Owned(vec![owned]));
                chunk.recompute_meta();
                self.spans.split_if_oversized(0);
            }
            self.total_lines += 1;
            self.shift_marked_insert(0);
            return;
        }
        if after_lnum >= self.total_lines {
            let last_ci = self.spans.chunks.len() - 1;
            let chunk = &mut self.spans.chunks[last_ci];
            if let Some(LineSpan::Owned(v)) = chunk.spans.last_mut() {
                v.push(owned);
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += owned_len;
            } else {
                chunk.spans.push(LineSpan::Owned(vec![owned]));
                chunk.recompute_meta();
                self.spans.split_if_oversized(last_ci);
            }
            self.total_lines += 1;
            return;
        }
        let Some((ci, si, off)) = self.locate(after_lnum) else {
            return;
        };
        let insert_at = off + 1;
        let (orig, cnt, b_start, b_end) = match &mut self.spans.chunks[ci].spans[si] {
            LineSpan::Owned(v) => {
                v.insert(insert_at, owned);
                let chunk = &mut self.spans.chunks[ci];
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += owned_len;
                self.total_lines += 1;
                self.shift_marked_insert(after_lnum);
                return;
            }
            LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            } => (*orig_start, *count, *byte_start, *byte_end),
        };
        let before = insert_at as u32;
        let after = cnt - before;
        let split_off = self.orig_line_byte_offset(orig + before);
        let mut replacement = Vec::with_capacity(3);
        if before > 0 {
            replacement.push(self.make_file_span(orig, before, Some(b_start), split_off));
        }
        replacement.push(LineSpan::Owned(vec![owned]));
        if after > 0 {
            replacement.push(self.make_file_span(orig + before, after, split_off, Some(b_end)));
        }
        self.spans.chunks[ci].spans.splice(si..=si, replacement);
        self.spans.chunks[ci].recompute_meta();
        self.spans.coalesce_around(ci, si);
        self.spans.split_if_oversized(ci);
        self.total_lines += 1;
        self.shift_marked_insert(after_lnum);
    }

    fn delete_range(&mut self, start: i32, end: i32) {
        self.last_locate = None;
        if start < 1 || end < start || start > self.total_lines {
            return;
        }
        let end = end.min(self.total_lines);
        let mut del_rem = (end - start + 1) as u32;
        let Some((mut ci, mut si, first_off)) = self.locate(start) else {
            return;
        };
        let mut off = first_off as u32;

        while ci < self.spans.chunks.len() && del_rem > 0 {
            let mut chunk_dirty = false;
            while si < self.spans.chunks[ci].spans.len() && del_rem > 0 {
                let sp_len = self.spans.chunks[ci].spans[si].len();
                let take = (sp_len - off).min(del_rem);
                chunk_dirty = true;
                if take == sp_len {
                    self.spans.chunks[ci].spans.remove(si);
                } else {
                    let file_info = match &mut self.spans.chunks[ci].spans[si] {
                        LineSpan::Owned(v) => {
                            v.drain(off as usize..(off + take) as usize);
                            si += 1;
                            None
                        }
                        LineSpan::File {
                            orig_start,
                            count,
                            byte_start,
                            byte_end,
                        } => Some((*orig_start, *count, *byte_start, *byte_end)),
                    };
                    if let Some((orig, cnt, b_start, b_end)) = file_info {
                        let after = cnt - off - take;
                        if off == 0 {
                            self.spans.chunks[ci].spans[si] =
                                self.make_file_span(orig + take, after, None, Some(b_end));
                            si += 1;
                        } else if after == 0 {
                            self.spans.chunks[ci].spans[si] =
                                self.make_file_span(orig, off, Some(b_start), None);
                            si += 1;
                        } else {
                            self.spans.chunks[ci].spans[si] =
                                self.make_file_span(orig, off, Some(b_start), None);
                            let right =
                                self.make_file_span(orig + off + take, after, None, Some(b_end));
                            self.spans.chunks[ci].spans.insert(si + 1, right);
                            si += 2;
                        }
                    }
                }
                off = 0;
                del_rem -= take;
            }
            if chunk_dirty {
                if self.spans.chunks[ci].spans.is_empty() && self.spans.chunks.len() > 1 {
                    self.spans.chunks.remove(ci);
                    si = 0;
                    continue;
                }
                self.spans.chunks[ci].recompute_meta();
                self.spans.split_if_oversized(ci);
            }
            ci += 1;
            si = 0;
        }
        self.total_lines -= end - start + 1;
        self.marked.shift_delete(start, end);
        if self.total_lines == 0 {
            self.spans.reset_single_empty();
            self.total_lines = 1;
        }
    }

    /// Returns the exact byte offset in `self.file` where 0-based `orig_line` starts
    /// (or ends when `orig_line == orig_line_count`).
    fn orig_line_byte_offset(&self, orig_line: u32) -> Option<u64> {
        let block_idx = (orig_line / BLOCK_LINES) as usize;
        let rem = (orig_line % BLOCK_LINES) as usize;
        let start_off = *self.checkpoints.get(block_idx)?;
        if rem == 0 {
            return Some(start_off);
        }
        if !self.is_dos
            && let Some(slot) = self.cache.iter().find(|s| s.block_idx == block_idx as u32)
            && let Some(&(s, _)) = slot.lines.get(rem)
        {
            return Some(start_off + u64::from(s));
        }
        let end_off = *self.checkpoints.get(block_idx + 1)?;
        let raw_len = end_off.checked_sub(start_off)? as usize;
        let mut raw = vec![0u8; raw_len];
        let got = read_at_exact_or_eof(&self.file, &mut raw, start_off)?;
        if got < raw_len {
            return None;
        }
        let nl = memchr::memchr_iter(b'\n', &raw).nth(rem - 1)?;
        Some(start_off + nl as u64 + 1)
    }

    /// Streams lines `start..=end` (1-based) to `fd` using 1 MiB `pread` -> `write` chunks
    /// for unmodified `LineSpan::File` runs and buffered writes for CoW `LineSpan::Owned` runs.
    ///
    /// Returns:
    /// - `None` if preconditions fail before any bytes are written (caller falls back to line loop).
    /// - `Some(Ok(bytes_written))` on full success.
    /// - `Some(Err(()))` if an I/O write error occurs after writing has begun.
    fn stream_write_range(
        &self,
        fd: i32,
        start: i32,
        end: i32,
        want_dos: bool,
        omit_last_eol: bool,
    ) -> Option<Result<u64, ()>> {
        if self.is_dos != want_dos || start < 1 || end < start || end > self.total_lines {
            return None;
        }

        enum WritePiece<'a> {
            FileBytes {
                byte_start: u64,
                byte_end: u64,
            },
            OwnedLines {
                lines: &'a [Box<[u8]>],
                omit_final_eol: bool,
            },
        }

        // Phase 1: Plan all byte ranges and verify backing file length BEFORE writing a single byte.
        let eol_len: u64 = if want_dos { 2 } else { 1 };
        let mut plan: Vec<WritePiece<'_>> = Vec::with_capacity(self.spans.span_count_hint());
        let mut max_file_end: u64 = 0;

        let req_start = (start - 1) as u32;
        let req_end = end as u32; // exclusive 0-based
        let mut cur_line: u32 = 0;

        for sp in self.spans.iter() {
            let sp_len = sp.len();
            let sp_end = cur_line + sp_len;
            if sp_end <= req_start {
                cur_line = sp_end;
                continue;
            }
            if cur_line >= req_end {
                break;
            }
            let sub_lo = req_start.saturating_sub(cur_line);
            let sub_hi = req_end.min(sp_end) - cur_line;
            let is_final_piece = cur_line + sub_hi == req_end;
            let drop_eol = omit_last_eol && is_final_piece;

            match sp {
                LineSpan::File {
                    orig_start,
                    count,
                    byte_start,
                    byte_end,
                } => {
                    let b_start = if sub_lo == 0 && *byte_start != u64::MAX {
                        *byte_start
                    } else {
                        self.orig_line_byte_offset(orig_start + sub_lo)?
                    };
                    let mut b_end = if sub_hi == *count && *byte_end != u64::MAX {
                        *byte_end
                    } else {
                        self.orig_line_byte_offset(orig_start + sub_hi)?
                    };
                    if b_end < b_start {
                        return None;
                    }
                    if drop_eol {
                        b_end = b_end.checked_sub(eol_len)?;
                    }
                    if b_end > max_file_end {
                        max_file_end = b_end;
                    }
                    if b_end > b_start {
                        plan.push(WritePiece::FileBytes {
                            byte_start: b_start,
                            byte_end: b_end,
                        });
                    }
                }
                LineSpan::Owned(vec) => {
                    plan.push(WritePiece::OwnedLines {
                        lines: &vec[sub_lo as usize..sub_hi as usize],
                        omit_final_eol: drop_eol,
                    });
                }
            }
            cur_line = sp_end;
        }

        if max_file_end > 0 {
            let actual_len = self.file.metadata().ok()?.len();
            if actual_len < max_file_end {
                // Backing file was externally truncated; fall back cleanly to line-by-line loop.
                return None;
            }
        }

        // Phase 2: Stream all pieces to `fd` with a single reusable 1 MiB buffer (without closing `fd`).
        // SAFETY: `fd` is a valid open write descriptor owned by `buf_write`; `ManuallyDrop` ensures
        // `File::drop` never closes `fd`.
        let mut out_file = ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
        let mut buf = vec![0u8; SCAN_CHUNK_BYTES];
        let mut out_len: usize = 0;
        let mut total_written: u64 = 0;
        let eol_bytes: &[u8] = if want_dos { b"\r\n" } else { b"\n" };

        let flush_buf = |out_file: &mut File,
                         buf: &[u8],
                         out_len: &mut usize,
                         total_written: &mut u64|
         -> Result<(), ()> {
            if *out_len > 0 {
                if out_file.write_all(&buf[..*out_len]).is_err() {
                    return Err(());
                }
                *total_written += *out_len as u64;
                *out_len = 0;
            }
            Ok(())
        };

        for piece in plan {
            match piece {
                WritePiece::FileBytes {
                    mut byte_start,
                    byte_end,
                } => {
                    if flush_buf(&mut out_file, &buf, &mut out_len, &mut total_written).is_err() {
                        return Some(Err(()));
                    }
                    while byte_start < byte_end {
                        let to_read = ((byte_end - byte_start) as usize).min(SCAN_CHUNK_BYTES);
                        let Some(got) =
                            read_at_exact_or_eof(&self.file, &mut buf[..to_read], byte_start)
                        else {
                            return Some(Err(()));
                        };
                        if got == 0 {
                            return Some(Err(()));
                        }
                        if out_file.write_all(&buf[..got]).is_err() {
                            return Some(Err(()));
                        }
                        total_written += got as u64;
                        byte_start += got as u64;
                    }
                }
                WritePiece::OwnedLines {
                    lines,
                    omit_final_eol,
                } => {
                    let last_idx = lines.len().saturating_sub(1);
                    for (idx, line_nul) in lines.iter().enumerate() {
                        let raw = &line_nul[..line_nul.len().saturating_sub(1)];
                        let has_nl = memchr::memchr(b'\n', raw).is_some();
                        let mut pos = 0usize;
                        while pos < raw.len() {
                            if out_len == SCAN_CHUNK_BYTES
                                && flush_buf(&mut out_file, &buf, &mut out_len, &mut total_written)
                                    .is_err()
                            {
                                return Some(Err(()));
                            }
                            let take = (raw.len() - pos).min(SCAN_CHUNK_BYTES - out_len);
                            let dst = &mut buf[out_len..out_len + take];
                            dst.copy_from_slice(&raw[pos..pos + take]);
                            if has_nl {
                                for b in dst.iter_mut() {
                                    if *b == b'\n' {
                                        *b = 0;
                                    }
                                }
                            }
                            out_len += take;
                            pos += take;
                        }
                        if !(omit_final_eol && idx == last_idx) {
                            if out_len + eol_bytes.len() > SCAN_CHUNK_BYTES
                                && flush_buf(&mut out_file, &buf, &mut out_len, &mut total_written)
                                    .is_err()
                            {
                                return Some(Err(()));
                            }
                            buf[out_len..out_len + eol_bytes.len()].copy_from_slice(eol_bytes);
                            out_len += eol_bytes.len();
                        }
                    }
                }
            }
        }

        if flush_buf(&mut out_file, &buf, &mut out_len, &mut total_written).is_err() {
            return Some(Err(()));
        }
        Some(Ok(total_written))
    }

    /// Implements `reovim_ml_find_offset` semantics for `LargeFileStore`:
    /// - When `n > 0`: returns 0-based byte offset of 1-based line `n` (or `-1` if out of range).
    /// - When `n == 0`: searches by 0-based byte offset `*off`, returns 1-based line number (or `-1`)
    ///   and writes the 0-based byte offset within that line to `*off`.
    fn find_offset(&self, n: i32, off: *mut i32, dos: i32, no_eol_last: bool) -> i32 {
        if n < 0 {
            return -1;
        }
        let eol_target = 1i64 + i64::from(dos);
        let eol_file = if self.is_dos { 2i64 } else { 1i64 };
        let eol_delta = eol_target - eol_file;

        if n > 0 {
            if n > self.total_lines + 1 {
                return -1;
            }
            if n == 1 {
                return 0;
            }
            let target_lines = (n - 1) as u32; // number of lines before line `n`
            let mut rem = target_lines;
            let mut size: i64 = 0;
            for chunk in &self.spans.chunks {
                if rem == 0 {
                    break;
                }
                if rem >= chunk.total_lines
                    && let Some(chunk_bytes) = chunk.total_byte_size(dos, eol_delta)
                {
                    size += chunk_bytes;
                    rem -= chunk.total_lines;
                    continue;
                }
                for sp in &chunk.spans {
                    if rem == 0 {
                        break;
                    }
                    let take = rem.min(sp.len());
                    match sp {
                        LineSpan::File {
                            orig_start,
                            count,
                            byte_start,
                            byte_end,
                        } => {
                            let b0 = if *byte_start != u64::MAX {
                                *byte_start
                            } else if let Some(v) = self.orig_line_byte_offset(*orig_start) {
                                v
                            } else {
                                return -1;
                            };
                            let b1 = if take == *count && *byte_end != u64::MAX {
                                *byte_end
                            } else if let Some(v) = self.orig_line_byte_offset(*orig_start + take) {
                                v
                            } else {
                                return -1;
                            };
                            size += (b1 - b0) as i64 + i64::from(take) * eol_delta;
                        }
                        LineSpan::Owned(vec) => {
                            for line_nul in &vec[..take as usize] {
                                // `line_nul.len()` = text_len + 1 (NUL), which equals text_len + 1 (LF).
                                size += line_nul.len() as i64 + i64::from(dos);
                            }
                        }
                    }
                    rem -= take;
                }
            }
            if rem != 0 {
                return -1;
            }
            if no_eol_last && n > self.total_lines {
                size -= eol_target;
            }
            return size as i32;
        }

        // `n == 0`: byte offset -> 1-based line number.
        // SAFETY: Caller passes either null or a valid writable `*mut i32`.
        let offset = if off.is_null() {
            0
        } else {
            i64::from(unsafe { *off })
        };
        if offset <= 0 {
            return 1;
        }

        let mut cur_line: i32 = 1;
        let mut size: i64 = 0;
        for chunk in &self.spans.chunks {
            if let Some(chunk_bytes) = chunk.total_byte_size(dos, eol_delta)
                && offset >= size + chunk_bytes
            {
                size += chunk_bytes;
                cur_line += chunk.total_lines as i32;
                continue;
            }
            for sp in &chunk.spans {
                let sp_len = sp.len();
                if sp_len == 0 {
                    continue;
                }
                match sp {
                    LineSpan::File {
                        orig_start,
                        byte_start,
                        byte_end,
                        ..
                    } => {
                        let b0 = if *byte_start != u64::MAX {
                            *byte_start
                        } else if let Some(v) = self.orig_line_byte_offset(*orig_start) {
                            v
                        } else {
                            return -1;
                        };
                        let b1 = if *byte_end != u64::MAX {
                            *byte_end
                        } else if let Some(v) = self.orig_line_byte_offset(*orig_start + sp_len) {
                            v
                        } else {
                            return -1;
                        };
                        let sp_bytes = (b1 - b0) as i64 + i64::from(sp_len) * eol_delta;
                        if offset >= size + sp_bytes {
                            size += sp_bytes;
                            cur_line += sp_len as i32;
                            continue;
                        }
                        // Binary search 64-line checkpoints within this File span.
                        let first_blk = (*orig_start / BLOCK_LINES) as usize;
                        let last_blk = ((*orig_start + sp_len - 1) / BLOCK_LINES) as usize;
                        let mut lo = first_blk;
                        let mut hi = last_blk;
                        while lo < hi {
                            let mid = lo + (hi - lo).div_ceil(2);
                            let mid_orig = (mid as u32) * BLOCK_LINES;
                            let lines_before = mid_orig - *orig_start;
                            let mid_bytes = (self.checkpoints[mid] - b0) as i64
                                + i64::from(lines_before) * eol_delta;
                            if size + mid_bytes <= offset {
                                lo = mid;
                            } else {
                                hi = mid - 1;
                            }
                        }
                        let blk = lo;
                        let blk_orig_start = (blk as u32) * BLOCK_LINES;
                        let scan_orig_lo = blk_orig_start.max(*orig_start);
                        let scan_orig_hi = (blk_orig_start + BLOCK_LINES).min(*orig_start + sp_len);
                        let Some(blk_b0) = self.orig_line_byte_offset(scan_orig_lo) else {
                            return -1;
                        };
                        let Some(blk_b1) = self.orig_line_byte_offset(scan_orig_hi) else {
                            return -1;
                        };
                        let lines_before_blk = scan_orig_lo - *orig_start;
                        let mut pos_size =
                            size + (blk_b0 - b0) as i64 + i64::from(lines_before_blk) * eol_delta;
                        let raw_len = (blk_b1 - blk_b0) as usize;
                        let mut raw = vec![0u8; raw_len];
                        let Some(got) = read_at_exact_or_eof(&self.file, &mut raw, blk_b0) else {
                            return -1;
                        };
                        if got < raw_len {
                            return -1;
                        }
                        let mut line_start = 0usize;
                        for (lnum, nl) in (cur_line + lines_before_blk as i32..)
                            .zip(memchr::memchr_iter(b'\n', &raw))
                        {
                            let raw_line_bytes = (nl - line_start + 1) as i64;
                            let line_bytes = raw_line_bytes + eol_delta;
                            if offset < pos_size + line_bytes {
                                if !off.is_null() {
                                    // SAFETY: `off` is non-null and writable per caller contract.
                                    unsafe {
                                        *off = (offset - pos_size) as i32;
                                    }
                                }
                                return lnum;
                            }
                            pos_size += line_bytes;
                            line_start = nl + 1;
                        }
                        return -1;
                    }
                    LineSpan::Owned(vec) => {
                        for line_nul in vec {
                            let line_bytes = line_nul.len() as i64 + i64::from(dos);
                            if offset < size + line_bytes {
                                if !off.is_null() {
                                    // SAFETY: `off` is non-null and writable per caller contract.
                                    unsafe {
                                        *off = (offset - size) as i32;
                                    }
                                }
                                return cur_line;
                            }
                            size += line_bytes;
                            cur_line += 1;
                        }
                    }
                }
            }
        }
        -1
    }

    fn is_same_file(&self, path: &Path) -> bool {
        std::fs::metadata(path).is_ok_and(|m| m.dev() == self.dev && m.ino() == self.ino)
    }

    /// Builds a read-only search snapshot over 1-based `[start_lnum..=end_lnum]` suitable
    /// for multi-threaded `pread` + SIMD scanning in `parallel_search`.
    fn build_search_snapshot(
        &self,
        start_lnum: i32,
        end_lnum: i32,
    ) -> Option<LargeFileSearchSnapshot> {
        let hi_limit = end_lnum.min(self.total_lines);
        if start_lnum < 1 || start_lnum > hi_limit {
            return Some(LargeFileSearchSnapshot {
                file: self.file.try_clone().ok()?,
                is_dos: self.is_dos,
                units: Vec::new(),
                total_lines: 0,
                total_bytes: 0,
            });
        }
        let file = self.file.try_clone().ok()?;
        let req_start = (start_lnum - 1) as u32;
        let req_end = hi_limit as u32; // exclusive 0-based
        let mut units: Vec<SearchUnit> = Vec::with_capacity(64);
        let mut total_bytes: usize = 0;
        let mut max_file_end: u64 = 0;
        let mut cur_line: u32 = 0;

        // Target ~4096 lines (~300-512 KiB) per FileChunk, aligned to `BLOCK_LINES` checkpoints
        // so chunk boundaries require zero `pread`s.
        const CHUNK_LINES: u32 = BLOCK_LINES * 8;

        for sp in self.spans.iter() {
            let sp_len = sp.len();
            let sp_end = cur_line + sp_len;
            if sp_end <= req_start {
                cur_line = sp_end;
                continue;
            }
            if cur_line >= req_end {
                break;
            }
            let sub_lo = req_start.saturating_sub(cur_line);
            let sub_hi = req_end.min(sp_end) - cur_line;
            match sp {
                LineSpan::File {
                    orig_start,
                    count,
                    byte_start,
                    byte_end,
                } => {
                    let span_lo = *orig_start + sub_lo;
                    let span_hi = *orig_start + sub_hi;
                    let mut chunk_lo = span_lo;
                    let mut lnum = (cur_line + sub_lo) as i32 + 1;
                    while chunk_lo < span_hi {
                        let next_aligned = ((chunk_lo / CHUNK_LINES) + 1) * CHUNK_LINES;
                        let chunk_hi = next_aligned.min(span_hi);
                        let b0 = if chunk_lo == *orig_start && *byte_start != u64::MAX {
                            *byte_start
                        } else {
                            self.orig_line_byte_offset(chunk_lo)?
                        };
                        let b1 = if chunk_hi == *orig_start + *count && *byte_end != u64::MAX {
                            *byte_end
                        } else {
                            self.orig_line_byte_offset(chunk_hi)?
                        };
                        if b1 < b0 {
                            return None;
                        }
                        if b1 > max_file_end {
                            max_file_end = b1;
                        }
                        let line_count = chunk_hi - chunk_lo;
                        total_bytes = total_bytes.saturating_add((b1 - b0) as usize);
                        units.push(SearchUnit::FileChunk {
                            first_lnum: lnum,
                            byte_start: b0,
                            byte_end: b1,
                        });
                        lnum += line_count as i32;
                        chunk_lo = chunk_hi;
                    }
                }
                LineSpan::Owned(vec) => {
                    let slice = &vec[sub_lo as usize..sub_hi as usize];
                    let bytes: usize = slice.iter().map(|b| b.len()).sum();
                    total_bytes = total_bytes.saturating_add(bytes);
                    units.push(SearchUnit::Owned {
                        first_lnum: (cur_line + sub_lo) as i32 + 1,
                        lines: slice.to_vec(),
                    });
                }
            }
            cur_line = sp_end;
        }

        if max_file_end > 0 {
            let actual_len = file.metadata().ok()?.len();
            if actual_len < max_file_end {
                return None;
            }
        }

        Some(LargeFileSearchSnapshot {
            file,
            is_dos: self.is_dos,
            units,
            total_lines: hi_limit - start_lnum + 1,
            total_bytes,
        })
    }
}

pub(crate) enum SearchUnit {
    FileChunk {
        first_lnum: i32,
        byte_start: u64,
        byte_end: u64,
    },
    Owned {
        first_lnum: i32,
        lines: Vec<Box<[u8]>>,
    },
}

impl SearchUnit {
    #[inline]
    pub(crate) fn byte_len(&self) -> usize {
        match self {
            Self::FileChunk {
                byte_start,
                byte_end,
                ..
            } => (byte_end - byte_start) as usize,
            Self::Owned { lines, .. } => lines.iter().map(|b| b.len()).sum(),
        }
    }
}

pub(crate) struct LargeFileSearchSnapshot {
    pub(crate) file: File,
    pub(crate) is_dos: bool,
    pub(crate) units: Vec<SearchUnit>,
    pub(crate) total_lines: i32,
    pub(crate) total_bytes: usize,
}

/// Builds a `LargeFileSearchSnapshot` for `buf` over 1-based `[start_lnum..=end_lnum]`.
///
/// # Safety
/// Caller must invoke on the main editor thread with live `buf` after flushing any dirty line.
pub(crate) unsafe fn search_snapshot(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
) -> Option<LargeFileSearchSnapshot> {
    if !has_active() || buf.is_null() {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow(|m| {
        let s = m.get(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        s.build_search_snapshot(start_lnum, end_lnum)
    })
}

fn make_nul_boxed(bytes: &[u8]) -> Box<[u8]> {
    if bytes.last() == Some(&0) {
        bytes.to_vec().into_boxed_slice()
    } else {
        let mut v = Vec::with_capacity(bytes.len() + 1);
        v.extend_from_slice(bytes);
        v.push(0);
        v.into_boxed_slice()
    }
}

/// Attaches an `IndexedFile` as a `LargeFileStore` for `buf`.
pub unsafe fn attach(buf: *mut c_void, idx: IndexedFile) -> i32 {
    // SAFETY: Caller passes a live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    let line_count = idx.line_count;
    let store = LargeFileStore::from_indexed(fnum, idx);
    let was_new = STORES.with_borrow_mut(|m| m.insert(buf as usize, store).is_none());
    if was_new {
        ACTIVE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    line_count
}

/// Fetches 1-based line `lnum` from `buf`'s `LargeFileStore`.
pub unsafe fn get_line(buf: *mut c_void, lnum: i32) -> Option<(*mut u8, usize)> {
    if !has_active() || buf.is_null() {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let s = m.get_mut(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        Some(s.get_line(lnum))
    })
}

/// Iterates `count` consecutive 1-based lines starting at `start_lnum` from `buf`'s
/// `LargeFileStore` under a single `STORES` borrow (`WS-R1` batch `nvim_buf_get_lines`).
/// Invokes `cb(offset, ptr, len_without_nul)` for each line.
///
/// # Safety
/// Caller must invoke on the main editor thread with live `buf` after flushing any dirty line.
pub unsafe fn for_each_line_range<F>(
    buf: *mut c_void,
    start_lnum: i32,
    count: usize,
    mut cb: F,
) -> bool
where
    F: FnMut(usize, *const u8, usize),
{
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        for i in 0..count {
            let (ptr, len_with_nul) = s.get_line(start_lnum + i as i32);
            cb(i, ptr.cast_const(), len_with_nul.saturating_sub(1));
        }
        true
    })
}

/// Replaces 1-based line `lnum` in `buf`'s `LargeFileStore`.
pub unsafe fn replace_line(buf: *mut c_void, lnum: i32, bytes_with_nul: &[u8]) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        s.replace_line(lnum, bytes_with_nul);
        true
    })
}

/// Inserts a line after `after_lnum` (`0` = before line 1) in `buf`'s `LargeFileStore`.
pub unsafe fn insert_line(buf: *mut c_void, after_lnum: i32, bytes_with_nul: &[u8]) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        s.insert_line(after_lnum, bytes_with_nul);
        true
    })
}

/// Deletes 1-based inclusive range `start..=end` from `buf`'s `LargeFileStore`.
pub unsafe fn delete_range(buf: *mut c_void, start: i32, end: i32) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        s.delete_range(start, end);
        true
    })
}

/// Marks/queries/clears `:global` line marks on a `LargeFileStore` buffer.
pub unsafe fn set_marked(buf: *mut c_void, lnum: i32, mark: bool) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        if mark {
            s.marked.insert(lnum);
        } else {
            s.marked.remove(lnum);
        }
        true
    })
}

pub unsafe fn is_marked(buf: *mut c_void, lnum: i32) -> Option<bool> {
    if !has_active() || buf.is_null() {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow(|m| {
        let s = m.get(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        Some(s.marked.contains(lnum))
    })
}

pub unsafe fn pop_first_marked(buf: *mut c_void, min_lnum: i32) -> Option<i32> {
    if !has_active() || buf.is_null() {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let s = m.get_mut(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        Some(s.marked.pop_first_ge(min_lnum))
    })
}

pub unsafe fn clear_marked(buf: *mut c_void) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        s.marked.clear();
        true
    })
}

/// Implements `reovim_ml_find_offset` for a `LargeFileStore`-backed buffer.
///
/// # Safety
/// `buf` must be a live `buf_T*` on the main editor thread; `off` must be null or writable.
pub unsafe fn find_offset(
    buf: *mut c_void,
    n: i32,
    off: *mut i32,
    dos: i32,
    no_eol_last: bool,
) -> Option<i32> {
    if !has_active() || buf.is_null() {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow(|m| {
        let s = m.get(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        Some(s.find_offset(n, off, dos, no_eol_last))
    })
}

/// Streams lines `start..=end` (1-based) of a `LargeFileStore`-backed buffer directly to `fd`
/// using 1 MiB `pread` -> `write` chunks for unmodified `LineSpan::File` runs.
///
/// # Safety
/// `buf` must be a live `buf_T*` on the main editor thread and `fd` must be a valid open write fd.
pub unsafe fn stream_write_fd(
    buf: *mut c_void,
    fd: i32,
    start: i32,
    end: i32,
    want_dos: bool,
    omit_last_eol: bool,
) -> Option<Result<u64, ()>> {
    if !has_active() || buf.is_null() || fd < 0 {
        return None;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow(|m| {
        let s = m.get(&(buf as usize))?;
        if s.fnum != fnum {
            return None;
        }
        s.stream_write_range(fd, start, end, want_dos, omit_last_eol)
    })
}

/// Copies `buf`'s backing file to a private unlinked temporary file next to `anchor_path`
/// and swaps `store.file` to it. Used before in-place copy-back on symlinks or hardlinks
/// (`nlink > 1`) so truncating the shared inode never invalidates `LineSpan::File` offsets.
///
/// # Safety
/// `buf` must be a live `buf_T*` on the main editor thread.
pub unsafe fn isolate_backing_file(buf: *mut c_void, anchor_path: &Path) -> bool {
    if !has_active() || buf.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*`.
    let fnum = unsafe { buf_fnum(buf) };
    STORES.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&(buf as usize)) else {
            return false;
        };
        if s.fnum != fnum {
            return false;
        }
        let mut copy_bytes = anchor_path.as_os_str().as_bytes().to_vec();
        copy_bytes.extend_from_slice(b".orig");
        let copy_path = Path::new(OsStr::from_bytes(&copy_bytes));
        let Ok(mut copy_file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(copy_path)
        else {
            return false;
        };
        let _ = std::fs::remove_file(copy_path);
        let Ok(file_len) = s.file.metadata().map(|meta| meta.len()) else {
            return false;
        };
        let mut buf_chunk = vec![0u8; SCAN_CHUNK_BYTES];
        let mut off = 0u64;
        while off < file_len {
            let to_read = ((file_len - off) as usize).min(SCAN_CHUNK_BYTES);
            let Some(got) = read_at_exact_or_eof(&s.file, &mut buf_chunk[..to_read], off) else {
                return false;
            };
            if got == 0 {
                break;
            }
            if copy_file.write_all(&buf_chunk[..got]).is_err() {
                return false;
            }
            off += got as u64;
        }
        let Ok(new_meta) = copy_file.metadata() else {
            return false;
        };
        s.file = copy_file;
        s.dev = new_meta.dev();
        s.ino = new_meta.ino();
        true
    })
}

/// Returns `true` if `dest_path` refers to the same `(dev, ino)` as `buf`'s backing file.
/// Used by `buf_write` to avoid `O_TRUNC`ing the backing file in-place during `:w`.
pub unsafe fn is_same_backing_file(buf: *mut c_void, dest_cstr: *const u8) -> bool {
    if !has_active() || buf.is_null() || dest_cstr.is_null() {
        return false;
    }
    // SAFETY: Caller passes live `buf_T*` and NUL-terminated path string (possibly non-UTF-8).
    let (fnum, path_bytes) = unsafe {
        let fnum = buf_fnum(buf);
        let cstr = core::ffi::CStr::from_ptr(dest_cstr.cast());
        (fnum, cstr.to_bytes())
    };
    let path = Path::new(OsStr::from_bytes(path_bytes));
    STORES.with_borrow(|m| {
        m.get(&(buf as usize))
            .is_some_and(|s| s.fnum == fnum && s.is_same_file(path))
    })
}

/// Keeps `ptr::null_mut` imported cleanly for future helpers.
#[allow(dead_code)]
fn _null_sentinel() -> *mut u8 {
    ptr::null_mut()
}
