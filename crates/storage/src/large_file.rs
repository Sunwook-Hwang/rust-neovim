//! Large-file lazy `pread` storage with SIMD sparse line index and CoW piece-table (`WS-S1`/`WS-S2`).
//!
//! For regular UTF-8 files above `LARGE_FILE_THRESHOLD` (default 16 MiB), avoids copying the entire
//! file into 4 KiB `memline` `DataBlock`s:
//! - Streams the file once via `pread` (`File::read_at`) in 1 MiB chunks using `memchr` SIMD to
//!   validate UTF-8/NUL/CRLF and record a sparse checkpoint `u64` byte offset every `BLOCK_LINES` lines.
//! - Reads from a private copy of the file (`private_snapshot`), never from the user's inode. The
//!   buffer text is the file as it was opened, whatever another process does to the file later
//!   (truncate, rewrite in place, unlink), and `:w` may overwrite the file like any other.
//! - Serves random/sequential `ml_get` through a 16-slot LRU `BLOCK_LINES`-line block cache.
//! - Handles `ml_replace`, `ml_append`, and `ml_delete` via a 2-level B-Tree piece-table of line
//!   spans (`LineSpan::File` vs bounded `OwnedPage` contiguous arenas), guaranteeing O(1) sequential
//!   mutations and O(log N) random access/edits with zero unbounded scans or per-line heap churn.

mod swap_image;

use core::ffi::c_void;
use reovim_base::typed_refs::LiveBuffer;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Seek, Write};
use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::{DirBuilderExt, FileExt};
use std::os::unix::io::{AsRawFd, FromRawFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub use swap_image::SwapStep;
use swap_image::{ChunkImage, GroupImage, SwapImage};

/// Default threshold above which regular UTF-8 files use lazy `LargeFileStore` (16 MiB).
pub const DEFAULT_LARGE_FILE_THRESHOLD: u64 = 16 * 1024 * 1024;
/// Number of lines per sparse checkpoint block (~4.8 KiB per `pread` for 75-byte lines).
const BLOCK_LINES: u32 = 64;
/// Streaming index chunk size (1 MiB, freed immediately after indexing).
const SCAN_CHUNK_BYTES: usize = 1024 * 1024;
/// Number of decoded `BLOCK_LINES`-line blocks retained in the per-buffer LRU cache.
const CACHE_SLOTS: usize = 16;
/// Evicted cache slots whose `data` capacity exceeds 1 MiB are shrunk to avoid permanent RSS bloat.
const CACHE_SLOT_SHRINK_THRESHOLD: usize = 1024 * 1024;
/// Maximum lines in a single `OwnedPage` before splitting (bounds descriptor shifts to <= 2 KiB).
const OWNED_PAGE_MAX: usize = 256;
/// Maximum spans per `SpanChunk` before splitting into two balanced chunks.
const SPAN_CHUNK_MAX: usize = 64;
/// Minimum spans per `SpanChunk` before merging with an adjacent chunk during `delete_range`.
const SPAN_CHUNK_MIN: usize = 16;
/// Maximum chunks per `SpanGroup` before splitting into two balanced groups.
const SPAN_GROUP_MAX: usize = 64;
/// Minimum chunks per `SpanGroup` before merging with an adjacent group during `delete_range`.
const SPAN_GROUP_MIN: usize = 16;

static ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);
static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(1);
static PAGE_VERSION: AtomicU64 = AtomicU64::new(1);

/// Safe Rust MRU registry for active `LargeFileStore` instances.
///
/// Active large-file count is small (typically 1–4 open buffers), so keeping the most-recently-used
/// entry at index 0 gives an O(1) fast path without raw pointer caching or `HashMap` hashing.
struct StoreRegistry {
    entries: Vec<(usize, LargeFileStore)>,
}

impl StoreRegistry {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    #[inline(always)]
    fn get_mut(&mut self, key: usize, fnum: i32) -> Option<&mut LargeFileStore> {
        if let Some((k, s)) = self.entries.first()
            && *k == key
        {
            return (s.fnum == fnum).then(|| &mut self.entries[0].1);
        }
        let idx = self.entries.iter().position(|(k, _)| *k == key)?;
        if self.entries[idx].1.fnum != fnum {
            return None;
        }
        self.entries.swap(0, idx);
        Some(&mut self.entries[0].1)
    }

    #[inline(always)]
    fn get(&self, key: usize, fnum: i32) -> Option<&LargeFileStore> {
        if let Some((k, s)) = self.entries.first()
            && *k == key
        {
            return (s.fnum == fnum).then_some(s);
        }
        let (_, store) = self.entries.iter().find(|(k, _)| *k == key)?;
        (store.fnum == fnum).then_some(store)
    }

    fn insert(&mut self, key: usize, store: LargeFileStore) -> bool {
        if let Some(idx) = self.entries.iter().position(|(k, _)| *k == key) {
            self.entries[idx].1 = store;
            self.entries.swap(0, idx);
            return false;
        }
        let idx = self.entries.len();
        self.entries.push((key, store));
        self.entries.swap(0, idx);
        true
    }

    fn remove(&mut self, key: usize) -> Option<LargeFileStore> {
        let idx = self.entries.iter().position(|(k, _)| *k == key)?;
        Some(self.entries.swap_remove(idx).1)
    }
}

thread_local! {
    static STORES: RefCell<StoreRegistry> = const { RefCell::new(StoreRegistry::new()) };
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

/// Returns whether `buf` is currently backed by a `LargeFileStore`.
#[inline]
pub unsafe fn is_active(buf: *mut c_void) -> bool {
    if !has_active() {
        return false;
    }
    // SAFETY: Caller passes a live `buf_T*`; null is rejected by `from_raw`.
    let Some(buffer) = (unsafe { LiveBuffer::from_raw(buf) }) else {
        return false;
    };
    let fnum = buffer.number();
    STORES.with_borrow(|reg| reg.get(buf as usize, fnum).is_some())
}

/// Detaches and drops any `LargeFileStore` attached to `buf`, closing its backing `File` fd.
pub fn detach(buf: *mut c_void) {
    if !has_active() || buf.is_null() {
        return;
    }
    let removed = STORES.with_borrow_mut(|reg| reg.remove(buf as usize).is_some());
    if removed {
        ACTIVE_COUNT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Returns the number of currently active `LargeFileStore` instances (diagnostic/leak check).
pub fn active_count() -> usize {
    ACTIVE_COUNT.load(Ordering::Relaxed)
}

/// A `Vec` that remembers whether it, or anything inside it, may have changed since the swap file
/// was last written. Every mutable access counts as a change.
struct Tracked<T> {
    items: Vec<T>,
    changed: bool,
}

impl<T> Tracked<T> {
    /// Mutable access that does not change the text: caches and swap bookkeeping.
    fn untracked_mut(&mut self) -> &mut Vec<T> {
        &mut self.items
    }
}

impl<'a, T> IntoIterator for &'a Tracked<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<T> Default for Tracked<T> {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl<T> From<Vec<T>> for Tracked<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            changed: true,
        }
    }
}

impl<T> Deref for Tracked<T> {
    type Target = Vec<T>;

    #[inline(always)]
    fn deref(&self) -> &Vec<T> {
        &self.items
    }
}

impl<T> DerefMut for Tracked<T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut Vec<T> {
        self.changed = true;
        &mut self.items
    }
}

#[inline]
fn next_page_version() -> u64 {
    PAGE_VERSION.fetch_add(1, Ordering::Relaxed)
}

/// Bounded contiguous arena holding up to `OWNED_PAGE_MAX` NUL-terminated CoW lines.
///
/// Eliminates per-line `Box<[u8]>` `malloc`/`free` churn, bounds descriptor shifts to <= 2 KiB,
/// and maintains `byte_len` in O(1) so `SpanChunk::recompute_meta()` never iterates inner lines.
#[derive(Clone)]
pub(crate) struct OwnedPage {
    data: Vec<u8>,
    /// `(start, len_with_nul)` inside `data`; every entry ends with NUL (`0`).
    lines: Vec<(u32, u32)>,
    /// Exact sum of `len_with_nul` across all live lines in `lines`.
    byte_len: u64,
    /// Unique to this text: every change takes a new number.
    version: u64,
}

impl OwnedPage {
    fn from_single_line(bytes_with_nul: &[u8]) -> Self {
        let mut page = Self {
            data: Vec::with_capacity(bytes_with_nul.len().max(64) + 1),
            lines: Vec::with_capacity(8),
            byte_len: 0,
            version: next_page_version(),
        };
        page.push_line(bytes_with_nul);
        page
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }

    #[inline]
    fn is_full(&self) -> bool {
        self.lines.len() >= OWNED_PAGE_MAX
    }

    #[inline]
    pub(crate) fn byte_len(&self) -> u64 {
        self.byte_len
    }

    #[inline]
    pub(crate) fn line_slice(&self, idx: usize) -> &[u8] {
        let (start, len) = self.lines[idx];
        let s = start as usize;
        &self.data[s..s + len as usize]
    }

    #[inline]
    fn line_ptr_len(&mut self, idx: usize) -> (*mut u8, usize) {
        let (start, len) = self.lines[idx];
        let ptr = self.data[start as usize..].as_mut_ptr();
        (ptr, len as usize)
    }

    #[inline]
    fn append_bytes_nul(&mut self, bytes_with_nul: &[u8]) -> (u32, u32) {
        let start = self.data.len() as u32;
        self.data.extend_from_slice(bytes_with_nul);
        let len = if bytes_with_nul.last() == Some(&0) {
            bytes_with_nul.len() as u32
        } else {
            self.data.push(0);
            (bytes_with_nul.len() + 1) as u32
        };
        (start, len)
    }

    /// Appends a line and returns its `len_with_nul`.
    #[inline]
    fn push_line(&mut self, bytes_with_nul: &[u8]) -> u64 {
        self.version = next_page_version();
        let (start, len) = self.append_bytes_nul(bytes_with_nul);
        self.lines.push((start, len));
        self.byte_len += u64::from(len);
        u64::from(len)
    }

    /// Inserts a line at `idx` (`<= self.lines.len()`) and returns its `len_with_nul`.
    #[inline]
    fn insert_line(&mut self, idx: usize, bytes_with_nul: &[u8]) -> u64 {
        self.version = next_page_version();
        let (start, len) = self.append_bytes_nul(bytes_with_nul);
        self.lines.insert(idx, (start, len));
        self.byte_len += u64::from(len);
        u64::from(len)
    }

    /// Replaces line `idx` and returns `(old_len_with_nul, new_len_with_nul)`.
    /// Overwrites in-place when `new_len <= old_len` to avoid arena growth and compaction.
    #[inline]
    fn replace_line(&mut self, idx: usize, bytes_with_nul: &[u8]) -> (u64, u64) {
        self.version = next_page_version();
        let (old_start, old_len) = self.lines[idx];
        let needs_nul = bytes_with_nul.last() != Some(&0);
        let new_len = bytes_with_nul.len() + usize::from(needs_nul);
        if new_len <= old_len as usize {
            let s = old_start as usize;
            self.data[s..s + bytes_with_nul.len()].copy_from_slice(bytes_with_nul);
            if needs_nul {
                self.data[s + bytes_with_nul.len()] = 0;
            }
            self.lines[idx] = (old_start, new_len as u32);
        } else {
            let (start, len) = self.append_bytes_nul(bytes_with_nul);
            self.lines[idx] = (start, len);
        }
        let old_u64 = u64::from(old_len);
        let new_u64 = new_len as u64;
        self.byte_len = self.byte_len + new_u64 - old_u64;
        self.maybe_compact();
        (old_u64, new_u64)
    }

    fn drain_range(&mut self, start: usize, end: usize) {
        self.version = next_page_version();
        let mut removed_bytes = 0u64;
        for &(_, len) in &self.lines[start..end] {
            removed_bytes += u64::from(len);
        }
        self.lines.drain(start..end);
        self.byte_len -= removed_bytes;
        self.maybe_compact();
    }

    fn maybe_compact(&mut self) {
        if (self.data.len() as u64) > self.byte_len.saturating_mul(2).saturating_add(4096) {
            let mut new_data = Vec::with_capacity(self.byte_len as usize);
            for slot in &mut self.lines {
                let s = slot.0 as usize;
                let l = slot.1 as usize;
                let new_start = new_data.len() as u32;
                new_data.extend_from_slice(&self.data[s..s + l]);
                slot.0 = new_start;
            }
            self.data = new_data;
        }
    }

    /// Splits this page into two balanced halves, returning the right half.
    fn split_half(&mut self) -> OwnedPage {
        self.version = next_page_version();
        let mid = self.lines.len() / 2;
        let right_desc = self.lines.split_off(mid);
        let mut right_bytes = 0u64;
        for &(_, l) in &right_desc {
            right_bytes += u64::from(l);
        }
        let mut right_data = Vec::with_capacity(right_bytes as usize);
        let mut right_lines = Vec::with_capacity(right_desc.len());
        for (s, l) in right_desc {
            let ns = right_data.len() as u32;
            right_data.extend_from_slice(&self.data[s as usize..s as usize + l as usize]);
            right_lines.push((ns, l));
        }
        self.byte_len -= right_bytes;
        self.maybe_compact();
        OwnedPage {
            data: right_data,
            lines: right_lines,
            byte_len: right_bytes,
            version: next_page_version(),
        }
    }

    fn extend_from_page(&mut self, other: &OwnedPage) {
        self.version = next_page_version();
        self.data.reserve(other.byte_len as usize);
        self.lines.reserve(other.lines.len());
        for &(s, l) in &other.lines {
            let ns = self.data.len() as u32;
            self.data
                .extend_from_slice(&other.data[s as usize..s as usize + l as usize]);
            self.lines.push((ns, l));
        }
        self.byte_len += other.byte_len;
    }

    fn slice_clone(&self, lo: usize, hi: usize) -> OwnedPage {
        let slice = &self.lines[lo..hi];
        let mut bytes = 0u64;
        for &(_, l) in slice {
            bytes += u64::from(l);
        }
        let mut data = Vec::with_capacity(bytes as usize);
        let mut lines = Vec::with_capacity(slice.len());
        for &(s, l) in slice {
            let ns = data.len() as u32;
            data.extend_from_slice(&self.data[s as usize..s as usize + l as usize]);
            lines.push((ns, l));
        }
        OwnedPage {
            data,
            lines,
            byte_len: bytes,
            version: next_page_version(),
        }
    }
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
    /// CoW modified/inserted lines stored in a bounded contiguous arena (max `OWNED_PAGE_MAX` lines).
    Owned(OwnedPage),
}

impl LineSpan {
    #[inline]
    fn len(&self) -> u32 {
        match self {
            Self::File { count, .. } => *count,
            Self::Owned(page) => page.len() as u32,
        }
    }
}

struct SpanChunk {
    spans: Tracked<LineSpan>,
    image: ChunkImage,
    total_lines: u32,
    /// Exact sum of `(byte_end - byte_start)` across `File` spans in this chunk,
    /// or `u64::MAX` if any `File` span has uncomputed byte bounds.
    file_bytes: u64,
    file_lines: u32,
    /// Exact sum of `len_with_nul` across `Owned` lines in this chunk.
    owned_lf_bytes: u64,
    owned_lines: u32,
}

impl SpanChunk {
    fn from_spans(spans: Vec<LineSpan>) -> Self {
        let mut c = Self {
            spans: spans.into(),
            image: ChunkImage::default(),
            total_lines: 0,
            file_bytes: 0,
            file_lines: 0,
            owned_lf_bytes: 0,
            owned_lines: 0,
        };
        c.recompute_meta();
        c
    }

    /// Strictly O(`spans.len()` <= `SPAN_CHUNK_MAX`): never iterates inner lines.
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
                LineSpan::Owned(page) => {
                    let n = page.len() as u32;
                    total_lines += n;
                    owned_lines += n;
                    owned_lf_bytes += page.byte_len();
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

struct SpanGroup {
    chunks: Tracked<SpanChunk>,
    image: GroupImage,
    total_lines: u32,
    file_bytes: u64,
    file_lines: u32,
    owned_lf_bytes: u64,
    owned_lines: u32,
}

impl SpanGroup {
    fn from_chunks(chunks: Vec<SpanChunk>) -> Self {
        let mut g = Self {
            chunks: chunks.into(),
            image: GroupImage::default(),
            total_lines: 0,
            file_bytes: 0,
            file_lines: 0,
            owned_lf_bytes: 0,
            owned_lines: 0,
        };
        g.recompute_meta();
        g
    }

    /// Strictly O(`chunks.len()` <= `SPAN_GROUP_MAX`).
    fn recompute_meta(&mut self) {
        let mut total_lines = 0u32;
        let mut file_bytes = 0u64;
        let mut file_bytes_valid = true;
        let mut file_lines = 0u32;
        let mut owned_lf_bytes = 0u64;
        let mut owned_lines = 0u32;
        for c in &self.chunks {
            total_lines += c.total_lines;
            file_lines += c.file_lines;
            owned_lines += c.owned_lines;
            owned_lf_bytes += c.owned_lf_bytes;
            if c.file_bytes == u64::MAX {
                file_bytes_valid = false;
            } else if file_bytes_valid {
                file_bytes += c.file_bytes;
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

/// 2-level B-Tree span rope (`SpanGroup` -> `SpanChunk` -> `LineSpan`) with prefix-summed
/// group line offsets so `locate`, `find_offset`, `insert_line`, `replace_line`, and
/// `delete_range` stay O(log N) / O(1) even at millions of lines and thousands of chunks.
struct SpanTree {
    groups: Tracked<SpanGroup>,
    /// `group_starts[gi]` = total lines strictly before `groups[gi]`.
    group_starts: Vec<u32>,
}

impl SpanTree {
    fn from_spans(spans: Vec<LineSpan>) -> Self {
        Self {
            groups: vec![SpanGroup::from_chunks(vec![SpanChunk::from_spans(spans)])].into(),
            group_starts: vec![0],
        }
    }

    fn rebuild_group_starts(&mut self) {
        self.group_starts.clear();
        self.group_starts.reserve(self.groups.len());
        let mut acc = 0u32;
        for g in &self.groups {
            self.group_starts.push(acc);
            acc += g.total_lines;
        }
    }

    #[inline]
    fn bump_group_starts_after(&mut self, gi: usize, delta: i32) {
        if delta == 0 {
            return;
        }
        for s in &mut self.group_starts[gi + 1..] {
            *s = s.wrapping_add_signed(delta);
        }
    }

    fn iter(&self) -> impl Iterator<Item = &LineSpan> {
        self.groups
            .iter()
            .flat_map(|g| g.chunks.iter().flat_map(|c| c.spans.iter()))
    }

    fn span_count_hint(&self) -> usize {
        self.groups
            .iter()
            .map(|g| g.chunks.iter().map(|c| c.spans.len()).sum::<usize>())
            .sum()
    }

    /// Locates 1-based `lnum` -> `(group_idx, chunk_idx, span_idx, offset_in_span)` in O(log N).
    fn locate(&self, lnum: i32, total_lines: i32) -> Option<(usize, usize, usize, usize)> {
        if lnum < 1 || lnum > total_lines || self.groups.is_empty() {
            return None;
        }
        let target = (lnum - 1) as u32;
        let gi = if self.groups.len() == 1 {
            0
        } else {
            self.group_starts
                .partition_point(|&s| s <= target)
                .saturating_sub(1)
        };
        let mut rem = target - self.group_starts[gi];
        let group = &self.groups[gi];
        for (ci, chunk) in group.chunks.iter().enumerate() {
            if rem < chunk.total_lines {
                for (si, sp) in chunk.spans.iter().enumerate() {
                    let len = sp.len();
                    if rem < len {
                        return Some((gi, ci, si, rem as usize));
                    }
                    rem -= len;
                }
                return None;
            }
            rem -= chunk.total_lines;
        }
        None
    }

    fn split_if_oversized(&mut self, gi: usize, ci: usize) {
        let mut structural = false;
        if self.groups[gi].chunks[ci].spans.len() > SPAN_CHUNK_MAX {
            let mid = self.groups[gi].chunks[ci].spans.len() / 2;
            let right_spans = self.groups[gi].chunks[ci].spans.split_off(mid);
            self.groups[gi].chunks[ci].recompute_meta();
            self.groups[gi]
                .chunks
                .insert(ci + 1, SpanChunk::from_spans(right_spans));
            self.groups[gi].recompute_meta();
        }
        if self.groups[gi].chunks.len() > SPAN_GROUP_MAX {
            let mid = self.groups[gi].chunks.len() / 2;
            let right_chunks = self.groups[gi].chunks.split_off(mid);
            self.groups[gi].recompute_meta();
            self.groups
                .insert(gi + 1, SpanGroup::from_chunks(right_chunks));
            structural = true;
        }
        if structural {
            self.rebuild_group_starts();
        }
    }

    /// Merges adjacent `OwnedPage` spans around `center` ONLY when combined lines <= `OWNED_PAGE_MAX`.
    fn coalesce_around(&mut self, gi: usize, ci: usize, center: usize) {
        let chunk = &mut self.groups[gi].chunks[ci];
        let start = center.saturating_sub(1);
        let mut i = start;
        let mut changed = false;
        while i + 1 < chunk.spans.len() && i <= center + 2 {
            let can_merge = match (&chunk.spans[i], &chunk.spans[i + 1]) {
                (LineSpan::Owned(a), LineSpan::Owned(b)) => a.len() + b.len() <= OWNED_PAGE_MAX,
                _ => false,
            };
            if can_merge {
                let next = match chunk.spans.remove(i + 1) {
                    LineSpan::Owned(p) => p,
                    _ => unreachable!(),
                };
                if let LineSpan::Owned(cur) = &mut chunk.spans[i] {
                    cur.extend_from_page(&next);
                }
                changed = true;
            } else {
                i += 1;
            }
        }
        if changed {
            chunk.recompute_meta();
            self.groups[gi].recompute_meta();
        }
    }

    /// Merges an under-full chunk (`< SPAN_CHUNK_MIN`) with an adjacent sibling chunk if combined
    /// spans fit within `SPAN_CHUNK_MAX`, preventing O(N) chunk fragmentation on heavy deletes.
    fn merge_underfull_chunk(&mut self, gi: usize, ci: usize) {
        let group = &mut self.groups[gi];
        if group.chunks.len() <= 1 || ci >= group.chunks.len() {
            return;
        }
        if group.chunks[ci].spans.len() >= SPAN_CHUNK_MIN {
            return;
        }
        if ci + 1 < group.chunks.len()
            && group.chunks[ci].spans.len() + group.chunks[ci + 1].spans.len() <= SPAN_CHUNK_MAX
        {
            let right = group.chunks.remove(ci + 1);
            group.chunks[ci].spans.extend(right.spans.items);
            group.chunks[ci].recompute_meta();
            group.recompute_meta();
        } else if ci > 0
            && group.chunks[ci - 1].spans.len() + group.chunks[ci].spans.len() <= SPAN_CHUNK_MAX
        {
            let cur = group.chunks.remove(ci);
            group.chunks[ci - 1].spans.extend(cur.spans.items);
            group.chunks[ci - 1].recompute_meta();
            group.recompute_meta();
        }
    }

    /// Merges an under-full group (`< SPAN_GROUP_MIN`) with an adjacent sibling group.
    fn merge_underfull_group(&mut self, gi: usize) {
        if self.groups.len() <= 1 || gi >= self.groups.len() {
            return;
        }
        if self.groups[gi].chunks.len() >= SPAN_GROUP_MIN {
            return;
        }
        let mut merged = false;
        if gi + 1 < self.groups.len()
            && self.groups[gi].chunks.len() + self.groups[gi + 1].chunks.len() <= SPAN_GROUP_MAX
        {
            let right = self.groups.remove(gi + 1);
            self.groups[gi].chunks.extend(right.chunks.items);
            self.groups[gi].recompute_meta();
            merged = true;
        } else if gi > 0
            && self.groups[gi - 1].chunks.len() + self.groups[gi].chunks.len() <= SPAN_GROUP_MAX
        {
            let cur = self.groups.remove(gi);
            self.groups[gi - 1].chunks.extend(cur.chunks.items);
            self.groups[gi - 1].recompute_meta();
            merged = true;
        }
        if merged {
            self.rebuild_group_starts();
        }
    }

    fn reset_single_empty(&mut self) {
        self.groups.clear();
        self.groups
            .push(SpanGroup::from_chunks(vec![SpanChunk::from_spans(vec![
                LineSpan::Owned(OwnedPage::from_single_line(&[0u8])),
            ])]));
        self.group_starts.clear();
        self.group_starts.push(0);
    }
}

/// Sorted ascending 1-based marked line set with O(1) uniform suffix shift (`WS-R1`).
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
    /// Packed NUL-terminated lines for this `BLOCK_LINES`-line block (capacity reused on eviction
    /// unless it exceeds `CACHE_SLOT_SHRINK_THRESHOLD`).
    data: Vec<u8>,
    /// `(start, len_with_nul)` inside `data` for each line in this block.
    lines: Vec<(u32, u32)>,
}

/// Result of streaming-indexing a large file via `pread`.
pub struct IndexedFile {
    /// The private snapshot the checkpoints point into.
    pub file: File,
    pub is_dos: bool,
    pub switched_to_unix: bool,
    pub checkpoints: Vec<u64>,
    pub line_count: i32,
    /// Bytes consumed from `body` (after `bom_len`), ending right after the last `\n`.
    pub consumed: usize,
    /// Size of the snapshot. The file on disk may have grown or shrunk since it was opened.
    pub file_size: u64,
    /// Trailing bytes after the last `\n` (empty if file ends with `\n`).
    pub tail: Vec<u8>,
}

/// A directory only this user can enter, removed with its contents on drop.
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create_in(parent: &Path) -> Option<Self> {
        let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = parent.join(format!(
            "rvim.snapshot.{}.{seq}.{nanos:x}",
            std::process::id()
        ));
        // `mkdir` never follows or reuses an existing entry, so nobody can plant the directory.
        std::fs::DirBuilder::new().mode(0o700).create(&path).ok()?;
        Some(Self(path))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `{UF,SF}_{IMMUTABLE,APPEND,NOUNLINK}` and `SF_RESTRICTED` of `<sys/stat.h>`.
#[cfg(target_os = "macos")]
const UNDELETABLE_FLAGS: u32 = 0x2 | 0x4 | 0x10 | 0x2_0000 | 0x4_0000 | 0x10_0000 | 0x8_0000;

/// Where snapshots are made, best first. Linux often has a memory-backed `/tmp`; `/var/tmp` is on
/// disk and, on a single-volume system, on the volume of the user's files.
fn snapshot_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::with_capacity(2);
    if std::env::var_os("TMPDIR").is_none() {
        dirs.push(PathBuf::from("/var/tmp"));
    }
    dirs.push(std::env::temp_dir());
    dirs
}

/// Copies `source` to a file that has no name, so nothing but this process can change it.
///
/// `std::fs::copy` clones the blocks where the volume supports it (APFS, btrfs, xfs), which costs
/// no data I/O, and copies them otherwise. Returns `None` if no directory can hold a copy of at
/// least `min_len` bytes; the caller then loads the file into the memline.
fn private_snapshot(source: &File, min_len: u64) -> Option<File> {
    // A clone keeps the file flags, and the clone of an undeletable file cannot be deleted.
    #[cfg(target_os = "macos")]
    if std::os::macos::fs::MetadataExt::st_flags(&source.metadata().ok()?) & UNDELETABLE_FLAGS != 0
    {
        return None;
    }
    let from = PathBuf::from(format!("/dev/fd/{}", source.as_raw_fd()));
    snapshot_dirs().iter().find_map(|parent| {
        let dir = PrivateDir::create_in(parent)?;
        let path = dir.0.join("text");
        // `/dev/fd/N` shares the file offset with `source` on macOS.
        (&*source).rewind().ok()?;
        std::fs::copy(&from, &path).ok()?;
        let copy = File::open(&path).ok()?;
        (copy.metadata().ok()?.len() >= min_len).then_some(copy)
    })
}

/// Validates UTF-8, checks for NUL/CRLF, and builds a sparse `BLOCK_LINES`-line checkpoint table
/// by streaming `fd` with `pread` (`File::read_at`) in 1 MiB chunks.
///
/// Indexes a private snapshot of `fd`, which the store then reads from.
///
/// Returns `None` if no snapshot can be made, or if the file contains invalid UTF-8, embedded NUL, exceeds `i32::MAX / 2` lines,
/// or fails I/O.
pub fn index_fd_streaming(
    fd: i32,
    bom_len: usize,
    file_size: u64,
    want_dos: bool,
    allow_unix_fallback: bool,
) -> Option<IndexedFile> {
    // SAFETY: `dup` safely returns `-1` (`EBADF`) if `fd` is not open, or a fresh fd owned by `File`.
    let dup_fd = unsafe { reovim_base::libc_ext::dup(fd) };
    if dup_fd < 0 {
        return None;
    }
    // SAFETY: `dup_fd` is a newly created valid file descriptor.
    let file = private_snapshot(&unsafe { File::from_raw_fd(dup_fd) }, file_size)?;
    let file_size = file.metadata().ok()?.len();

    let body_start = bom_len as u64;
    if file_size < body_start {
        return None;
    }
    let body_len = file_size - body_start;
    if body_len == 0 {
        return None;
    }

    let mut buf = vec![0u8; SCAN_CHUNK_BYTES];
    let mut checkpoints: Vec<u64> = Vec::with_capacity(((body_len / 16384) as usize).max(64));
    checkpoints.push(body_start);

    let mut line_count: u64 = 0;
    let mut last_nl_abs: Option<u64> = None;
    let mut has_bare_lf = false;
    let mut prev_was_cr = false;

    let mut utf8_carry = [0u8; 4];
    let mut utf8_carry_len: usize = 0;

    let mut offset = body_start;
    while offset < file_size {
        let to_read = ((file_size - offset) as usize).min(SCAN_CHUNK_BYTES);
        let n = read_at_exact_or_eof(&file, &mut buf[..to_read], offset)?;
        if n == 0 {
            return None;
        }
        let chunk = &buf[..n];

        if memchr::memchr(0, chunk).is_some() {
            return None;
        }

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
        is_dos,
        switched_to_unix,
        checkpoints,
        line_count: line_count as i32,
        consumed: (body_consumed_abs - body_start) as usize,
        file_size,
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
    is_dos: bool,
    checkpoints: Vec<u64>,
    spans: SpanTree,
    total_lines: i32,
    cache: Vec<CacheSlot>,
    clock: u64,
    /// Scratch empty NUL-terminated line returned for a line number that is out of range.
    empty_line: Box<[u8]>,
    /// A block could not be read in full, so some lines were served as empty ones.
    read_failed: bool,
    /// Marked 1-based line numbers for `:global` / `:vglobal`.
    marked: MarkedLines,
    /// O(1) sequential access cursor cache: `(span_first_lnum, span_last_lnum, group_idx, chunk_idx, span_idx)`.
    last_locate: Option<(i32, i32, usize, usize, usize)>,
    /// O(1) sequential block cache slot: `(block_idx, slot_idx)`.
    last_slot: Option<(u32, usize)>,
    swap: SwapImage,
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
        spans.push(LineSpan::Owned(OwnedPage::from_single_line(&[0u8])));
        Self {
            fnum,
            file: idx.file,
            is_dos: idx.is_dos,
            checkpoints: idx.checkpoints,
            spans: SpanTree::from_spans(spans),
            total_lines: idx.line_count + 1,
            cache: Vec::with_capacity(CACHE_SLOTS),
            clock: 0,
            empty_line: Box::from(&[0u8][..]),
            read_failed: false,
            marked: MarkedLines::default(),
            last_locate: None,
            last_slot: None,
            swap: SwapImage::new(),
        }
    }

    #[inline]
    fn locate(&self, lnum: i32) -> Option<(usize, usize, usize, usize)> {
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
            let slot = &mut self.cache[evict];
            slot.block_idx = block_idx;
            slot.last_used = clk;
            if slot.data.capacity() > CACHE_SLOT_SHRINK_THRESHOLD {
                slot.data = Vec::new();
            } else {
                slot.data.clear();
            }
            slot.lines.clear();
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
            self.read_failed |= got < raw_len;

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

    #[inline]
    fn get_line(&mut self, lnum: i32) -> (*mut u8, usize) {
        let (gi, ci, si, off) = if let Some((lo, hi, gi, ci, si)) = self.last_locate
            && lnum >= lo
            && lnum <= hi
        {
            (gi, ci, si, (lnum - lo) as usize)
        } else {
            let Some((gi, ci, si, off)) = self.locate(lnum) else {
                return (self.empty_line.as_mut_ptr(), 1);
            };
            let sp_len = self.spans.groups[gi].chunks[ci].spans[si].len() as i32;
            let lo = lnum - off as i32;
            self.last_locate = Some((lo, lo + sp_len - 1, gi, ci, si));
            (gi, ci, si, off)
        };
        let chunk = &mut self.spans.groups.untracked_mut()[gi].chunks.untracked_mut()[ci];
        match &mut chunk.spans.untracked_mut()[si] {
            LineSpan::Owned(page) => page.line_ptr_len(off),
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
                    let ptr = slot.data[s as usize..].as_mut_ptr();
                    (ptr, l as usize)
                } else {
                    (self.empty_line.as_mut_ptr(), 1)
                }
            }
        }
    }

    /// Returns the exact on-disk byte length of 0-based `orig_line` in O(1) from `last_slot` or
    /// `self.cache` when loaded, avoiding any `pread` syscall during sequential `replace_line`.
    #[inline]
    fn orig_line_disk_len_cached(&self, orig_line: u32) -> Option<u64> {
        let block_idx = orig_line / BLOCK_LINES;
        let in_block = (orig_line % BLOCK_LINES) as usize;
        let slot = if let Some((lb, ls)) = self.last_slot
            && lb == block_idx
        {
            self.cache.get(ls)
        } else {
            self.cache.iter().find(|s| s.block_idx == block_idx)
        }?;
        let &(_, len_with_nul) = slot.lines.get(in_block)?;
        Some(u64::from(len_with_nul) + u64::from(self.is_dos))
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
        let (gi, ci, si, off) = if let Some((lo, hi, gi, ci, si)) = self.last_locate
            && lnum >= lo
            && lnum <= hi
        {
            (gi, ci, si, (lnum - lo) as usize)
        } else {
            let Some(loc) = self.locate(lnum) else {
                return;
            };
            loc
        };

        let file_info = match &mut self.spans.groups[gi].chunks[ci].spans[si] {
            LineSpan::Owned(page) => {
                let (old_len, new_len) = page.replace_line(off, bytes_with_nul);
                let chunk = &mut self.spans.groups[gi].chunks[ci];
                chunk.owned_lf_bytes = chunk.owned_lf_bytes + new_len - old_len;
                let group = &mut self.spans.groups[gi];
                group.owned_lf_bytes = group.owned_lf_bytes + new_len - old_len;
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

        // O(1) sequential replace fast path: replacing the first line (`off == 0`) of a `File`
        // span shrinks the `File` span in-place and pushes into the preceding non-full `OwnedPage`
        // while keeping `file_bytes` exact (zero `splice`, zero `recompute_meta`, zero `malloc`).
        if off == 0 && cnt > 1 && b_start != u64::MAX && b_end != u64::MAX {
            let disk_len = self
                .orig_line_disk_len_cached(orig)
                .filter(|&d| b_start.saturating_add(d) <= b_end)
                .or_else(|| {
                    self.orig_line_byte_offset(orig + 1)
                        .and_then(|next| next.checked_sub(b_start))
                });
            if let Some(disk_line_bytes) = disk_len {
                let new_cnt = cnt - 1;
                if let LineSpan::File {
                    orig_start,
                    count,
                    byte_start,
                    ..
                } = &mut self.spans.groups[gi].chunks[ci].spans[si]
                {
                    *orig_start = orig + 1;
                    *count = new_cnt;
                    *byte_start = b_start + disk_line_bytes;
                }
                let can_push_prev = si > 0
                    && matches!(
                        &self.spans.groups[gi].chunks[ci].spans[si - 1],
                        LineSpan::Owned(p) if !p.is_full()
                    );
                if can_push_prev {
                    let new_len = match &mut self.spans.groups[gi].chunks[ci].spans[si - 1] {
                        LineSpan::Owned(p) => p.push_line(bytes_with_nul),
                        _ => unreachable!(),
                    };
                    let chunk = &mut self.spans.groups[gi].chunks[ci];
                    if chunk.file_bytes != u64::MAX {
                        chunk.file_bytes -= disk_line_bytes;
                    }
                    chunk.file_lines -= 1;
                    chunk.owned_lines += 1;
                    chunk.owned_lf_bytes += new_len;

                    let group = &mut self.spans.groups[gi];
                    if group.file_bytes != u64::MAX {
                        group.file_bytes -= disk_line_bytes;
                    }
                    group.file_lines -= 1;
                    group.owned_lines += 1;
                    group.owned_lf_bytes += new_len;

                    // Keep `last_locate` hot on the shrunken `File` span for line `lnum + 1`!
                    self.last_locate = Some((lnum + 1, lnum + new_cnt as i32, gi, ci, si));
                    return;
                }
                let new_page = OwnedPage::from_single_line(bytes_with_nul);
                let new_len = new_page.byte_len();
                let chunk = &mut self.spans.groups[gi].chunks[ci];
                chunk.spans.insert(si, LineSpan::Owned(new_page));
                if chunk.file_bytes != u64::MAX {
                    chunk.file_bytes -= disk_line_bytes;
                }
                chunk.file_lines -= 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += new_len;

                let group = &mut self.spans.groups[gi];
                if group.file_bytes != u64::MAX {
                    group.file_bytes -= disk_line_bytes;
                }
                group.file_lines -= 1;
                group.owned_lines += 1;
                group.owned_lf_bytes += new_len;

                self.spans.split_if_oversized(gi, ci);
                self.last_locate = None;
                return;
            }
        }

        // General `File` span split (`off > 0`, `cnt == 1`, or uncomputed byte bounds).
        let before = off as u32;
        let after = cnt - before - 1;
        let mut replacement = Vec::with_capacity(3);
        if before > 0 {
            replacement.push(self.make_file_span(orig, before, Some(b_start), None));
        }
        replacement.push(LineSpan::Owned(OwnedPage::from_single_line(bytes_with_nul)));
        if after > 0 {
            replacement.push(self.make_file_span(orig + before + 1, after, None, Some(b_end)));
        }
        self.spans.groups[gi].chunks[ci]
            .spans
            .splice(si..=si, replacement);
        self.spans.groups[gi].chunks[ci].recompute_meta();
        self.spans.groups[gi].recompute_meta();
        self.spans.coalesce_around(gi, ci, si);
        self.spans.split_if_oversized(gi, ci);
        self.last_locate = None;
    }

    fn shift_marked_insert(&mut self, after_lnum: i32) {
        self.marked.shift_insert(after_lnum);
    }

    fn insert_line(&mut self, after_lnum: i32, bytes_with_nul: &[u8]) {
        if after_lnum <= 0 {
            self.last_locate = None;
            let first_owned = matches!(
                self.spans.groups[0].chunks[0].spans.first(),
                Some(LineSpan::Owned(_))
            );
            if first_owned {
                let full = match &self.spans.groups[0].chunks[0].spans[0] {
                    LineSpan::Owned(p) => p.is_full(),
                    _ => false,
                };
                if !full {
                    let added_len = match &mut self.spans.groups[0].chunks[0].spans[0] {
                        LineSpan::Owned(p) => p.insert_line(0, bytes_with_nul),
                        _ => unreachable!(),
                    };
                    let chunk = &mut self.spans.groups[0].chunks[0];
                    chunk.total_lines += 1;
                    chunk.owned_lines += 1;
                    chunk.owned_lf_bytes += added_len;
                    let group = &mut self.spans.groups[0];
                    group.total_lines += 1;
                    group.owned_lines += 1;
                    group.owned_lf_bytes += added_len;
                    self.spans.bump_group_starts_after(0, 1);
                } else {
                    let right = match &mut self.spans.groups[0].chunks[0].spans[0] {
                        LineSpan::Owned(p) => {
                            let r = p.split_half();
                            p.insert_line(0, bytes_with_nul);
                            r
                        }
                        _ => unreachable!(),
                    };
                    self.spans.groups[0].chunks[0]
                        .spans
                        .insert(1, LineSpan::Owned(right));
                    self.spans.groups[0].chunks[0].recompute_meta();
                    self.spans.groups[0].recompute_meta();
                    self.spans.bump_group_starts_after(0, 1);
                    self.spans.split_if_oversized(0, 0);
                }
            } else {
                self.spans.groups[0].chunks[0].spans.insert(
                    0,
                    LineSpan::Owned(OwnedPage::from_single_line(bytes_with_nul)),
                );
                self.spans.groups[0].chunks[0].recompute_meta();
                self.spans.groups[0].recompute_meta();
                self.spans.bump_group_starts_after(0, 1);
                self.spans.split_if_oversized(0, 0);
            }
            self.total_lines += 1;
            self.shift_marked_insert(0);
            return;
        }

        if after_lnum >= self.total_lines {
            self.last_locate = None;
            let last_gi = self.spans.groups.len() - 1;
            let last_ci = self.spans.groups[last_gi].chunks.len() - 1;
            let can_push = matches!(
                self.spans.groups[last_gi].chunks[last_ci].spans.last(),
                Some(LineSpan::Owned(p)) if !p.is_full()
            );
            if can_push {
                let added_len = match self.spans.groups[last_gi].chunks[last_ci].spans.last_mut() {
                    Some(LineSpan::Owned(p)) => p.push_line(bytes_with_nul),
                    _ => unreachable!(),
                };
                let chunk = &mut self.spans.groups[last_gi].chunks[last_ci];
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += added_len;
                let group = &mut self.spans.groups[last_gi];
                group.total_lines += 1;
                group.owned_lines += 1;
                group.owned_lf_bytes += added_len;
            } else {
                self.spans.groups[last_gi].chunks[last_ci]
                    .spans
                    .push(LineSpan::Owned(OwnedPage::from_single_line(bytes_with_nul)));
                self.spans.groups[last_gi].chunks[last_ci].recompute_meta();
                self.spans.groups[last_gi].recompute_meta();
                self.spans.split_if_oversized(last_gi, last_ci);
            }
            self.total_lines += 1;
            return;
        }

        let (lo_opt, gi, ci, si, off) = if let Some((lo, hi, gi, ci, si)) = self.last_locate
            && after_lnum >= lo
            && after_lnum <= hi
        {
            (Some((lo, hi)), gi, ci, si, (after_lnum - lo) as usize)
        } else {
            let Some((gi, ci, si, off)) = self.locate(after_lnum) else {
                return;
            };
            let sp_len = self.spans.groups[gi].chunks[ci].spans[si].len() as i32;
            let lo = after_lnum - off as i32;
            (Some((lo, lo + sp_len - 1)), gi, ci, si, off)
        };

        let insert_at = off + 1;
        let is_owned = matches!(
            &self.spans.groups[gi].chunks[ci].spans[si],
            LineSpan::Owned(_)
        );
        if is_owned {
            let full = match &self.spans.groups[gi].chunks[ci].spans[si] {
                LineSpan::Owned(p) => p.is_full(),
                _ => false,
            };
            if !full {
                let added_len = match &mut self.spans.groups[gi].chunks[ci].spans[si] {
                    LineSpan::Owned(p) => p.insert_line(insert_at, bytes_with_nul),
                    _ => unreachable!(),
                };
                let chunk = &mut self.spans.groups[gi].chunks[ci];
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += added_len;
                let group = &mut self.spans.groups[gi];
                group.total_lines += 1;
                group.owned_lines += 1;
                group.owned_lf_bytes += added_len;
                self.spans.bump_group_starts_after(gi, 1);
                if let Some((lo, hi)) = lo_opt {
                    self.last_locate = Some((lo, hi + 1, gi, ci, si));
                }
            } else if insert_at == self.spans.groups[gi].chunks[ci].spans[si].len() as usize {
                // Appending right after the end of a full `OwnedPage` (e.g. bulk `:put` or
                // `nvim_buf_set_lines`): insert a fresh `OwnedPage` at `si + 1` with zero copying
                // of existing lines and keep `last_locate` hot on the new page.
                let new_page = OwnedPage::from_single_line(bytes_with_nul);
                let added_len = new_page.byte_len();
                let chunk = &mut self.spans.groups[gi].chunks[ci];
                chunk.spans.insert(si + 1, LineSpan::Owned(new_page));
                chunk.total_lines += 1;
                chunk.owned_lines += 1;
                chunk.owned_lf_bytes += added_len;
                let needs_split = chunk.spans.len() > SPAN_CHUNK_MAX;
                let group = &mut self.spans.groups[gi];
                group.total_lines += 1;
                group.owned_lines += 1;
                group.owned_lf_bytes += added_len;
                self.spans.bump_group_starts_after(gi, 1);
                if needs_split {
                    self.spans.split_if_oversized(gi, ci);
                    self.last_locate = None;
                } else {
                    self.last_locate = Some((after_lnum + 1, after_lnum + 1, gi, ci, si + 1));
                }
            } else {
                let right = match &mut self.spans.groups[gi].chunks[ci].spans[si] {
                    LineSpan::Owned(p) => {
                        let mut r = p.split_half();
                        let left_len = p.len();
                        if insert_at <= left_len {
                            p.insert_line(insert_at, bytes_with_nul);
                        } else {
                            r.insert_line(insert_at - left_len, bytes_with_nul);
                        }
                        r
                    }
                    _ => unreachable!(),
                };
                self.spans.groups[gi].chunks[ci]
                    .spans
                    .insert(si + 1, LineSpan::Owned(right));
                self.spans.groups[gi].chunks[ci].recompute_meta();
                self.spans.groups[gi].recompute_meta();
                self.spans.bump_group_starts_after(gi, 1);
                self.spans.split_if_oversized(gi, ci);
                self.last_locate = None;
            }
            self.total_lines += 1;
            self.shift_marked_insert(after_lnum);
            return;
        }

        self.last_locate = None;
        let (orig, cnt, b_start, b_end) = match &self.spans.groups[gi].chunks[ci].spans[si] {
            LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            } => (*orig_start, *count, *byte_start, *byte_end),
            LineSpan::Owned(_) => unreachable!(),
        };
        let before = insert_at as u32;
        let after = cnt - before;
        let split_off = self.orig_line_byte_offset(orig + before);
        let mut replacement = Vec::with_capacity(3);
        if before > 0 {
            replacement.push(self.make_file_span(orig, before, Some(b_start), split_off));
        }
        replacement.push(LineSpan::Owned(OwnedPage::from_single_line(bytes_with_nul)));
        if after > 0 {
            replacement.push(self.make_file_span(orig + before, after, split_off, Some(b_end)));
        }
        self.spans.groups[gi].chunks[ci]
            .spans
            .splice(si..=si, replacement);
        self.spans.groups[gi].chunks[ci].recompute_meta();
        self.spans.groups[gi].recompute_meta();
        self.spans.bump_group_starts_after(gi, 1);
        self.spans.coalesce_around(gi, ci, si);
        self.spans.split_if_oversized(gi, ci);
        self.total_lines += 1;
        self.shift_marked_insert(after_lnum);
    }

    fn delete_range(&mut self, start: i32, end: i32) {
        self.last_locate = None;
        if start < 1 || end < start || start > self.total_lines {
            return;
        }
        let end = end.min(self.total_lines);
        let total_del = end - start + 1;
        let mut del_rem = total_del as u32;
        let Some((mut gi, mut ci, mut si, first_off)) = self.locate(start) else {
            return;
        };
        let mut off = first_off as u32;

        while gi < self.spans.groups.len() && del_rem > 0 {
            let mut group_dirty = false;
            while ci < self.spans.groups[gi].chunks.len() && del_rem > 0 {
                // Fast whole-chunk skip when deleting entire chunks in bulk.
                if si == 0
                    && off == 0
                    && del_rem >= self.spans.groups[gi].chunks[ci].total_lines
                    && (self.spans.groups[gi].chunks.len() > 1 || self.spans.groups.len() > 1)
                {
                    del_rem -= self.spans.groups[gi].chunks[ci].total_lines;
                    self.spans.groups[gi].chunks.remove(ci);
                    group_dirty = true;
                    continue;
                }
                let mut chunk_dirty = false;
                while si < self.spans.groups[gi].chunks[ci].spans.len() && del_rem > 0 {
                    let sp_len = self.spans.groups[gi].chunks[ci].spans[si].len();
                    let take = (sp_len - off).min(del_rem);
                    chunk_dirty = true;
                    if take == sp_len {
                        self.spans.groups[gi].chunks[ci].spans.remove(si);
                    } else {
                        let file_info = match &mut self.spans.groups[gi].chunks[ci].spans[si] {
                            LineSpan::Owned(page) => {
                                page.drain_range(off as usize, (off + take) as usize);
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
                                self.spans.groups[gi].chunks[ci].spans[si] =
                                    self.make_file_span(orig + take, after, None, Some(b_end));
                                si += 1;
                            } else if after == 0 {
                                self.spans.groups[gi].chunks[ci].spans[si] =
                                    self.make_file_span(orig, off, Some(b_start), None);
                                si += 1;
                            } else {
                                self.spans.groups[gi].chunks[ci].spans[si] =
                                    self.make_file_span(orig, off, Some(b_start), None);
                                let right = self.make_file_span(
                                    orig + off + take,
                                    after,
                                    None,
                                    Some(b_end),
                                );
                                self.spans.groups[gi].chunks[ci].spans.insert(si + 1, right);
                                si += 2;
                            }
                        }
                    }
                    off = 0;
                    del_rem -= take;
                }
                if chunk_dirty {
                    group_dirty = true;
                    if self.spans.groups[gi].chunks[ci].spans.is_empty() {
                        if self.spans.groups[gi].chunks.len() > 1 || self.spans.groups.len() > 1 {
                            self.spans.groups[gi].chunks.remove(ci);
                            si = 0;
                            continue;
                        }
                    } else {
                        self.spans.groups[gi].chunks[ci].recompute_meta();
                        if self.spans.groups[gi].chunks[ci].spans.len() > SPAN_CHUNK_MAX {
                            self.spans.split_if_oversized(gi, ci);
                        } else if del_rem == 0 {
                            self.spans.merge_underfull_chunk(gi, ci);
                        }
                    }
                }
                ci += 1;
                si = 0;
            }
            if group_dirty {
                if self.spans.groups[gi].chunks.is_empty() && self.spans.groups.len() > 1 {
                    self.spans.groups.remove(gi);
                    ci = 0;
                    si = 0;
                    continue;
                }
                self.spans.groups[gi].recompute_meta();
                if del_rem == 0 {
                    self.spans.merge_underfull_group(gi);
                }
            }
            gi += 1;
            ci = 0;
            si = 0;
        }

        self.spans.rebuild_group_starts();
        self.total_lines -= total_del;
        self.marked.shift_delete(start, end);
        if self.total_lines <= 0 {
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
        if !self.is_dos {
            let slot = if let Some((lb, ls)) = self.last_slot
                && lb == block_idx as u32
            {
                self.cache.get(ls)
            } else {
                self.cache.iter().find(|s| s.block_idx == block_idx as u32)
            };
            if let Some(slot) = slot
                && let Some(&(s, _)) = slot.lines.get(rem)
            {
                return Some(start_off + u64::from(s));
            }
        }
        let end_off = *self.checkpoints.get(block_idx + 1)?;
        let raw_len = end_off.checked_sub(start_off)? as usize;
        let mut stack_buf = [0u8; 8192];
        let mut heap_buf;
        let raw: &mut [u8] = if raw_len <= stack_buf.len() {
            &mut stack_buf[..raw_len]
        } else {
            heap_buf = vec![0u8; raw_len];
            &mut heap_buf[..]
        };
        let got = read_at_exact_or_eof(&self.file, raw, start_off)?;
        if got < raw_len {
            return None;
        }
        let nl = memchr::memchr_iter(b'\n', raw).nth(rem - 1)?;
        Some(start_off + nl as u64 + 1)
    }

    /// Streams lines `start..=end` (1-based) to `fd` using 1 MiB `pread` -> `write` chunks
    /// for unmodified `LineSpan::File` runs and buffered writes for CoW `OwnedPage` runs.
    /// Honors `<C-c>` (`got_int`) per 1 MiB chunk.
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
            OwnedSlice {
                page: &'a OwnedPage,
                lo: usize,
                hi: usize,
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
                LineSpan::Owned(page) => {
                    plan.push(WritePiece::OwnedSlice {
                        page,
                        lo: sub_lo as usize,
                        hi: sub_hi as usize,
                        omit_final_eol: drop_eol,
                    });
                }
            }
            cur_line = sp_end;
        }

        // The snapshot cannot shrink. If it cannot be read, fail the write: the caller's fallback
        // for `None` would write the unreadable lines as empty ones.
        if max_file_end > 0
            && !self
                .file
                .metadata()
                .is_ok_and(|meta| meta.len() >= max_file_end)
        {
            return Some(Err(()));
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
            if reovim_base::editor_globals::got_int() {
                return Err(());
            }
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
                        if reovim_base::editor_globals::got_int() {
                            return Some(Err(()));
                        }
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
                WritePiece::OwnedSlice {
                    page,
                    lo,
                    hi,
                    omit_final_eol,
                } => {
                    let count = hi - lo;
                    let last_idx = count.saturating_sub(1);
                    for idx in 0..count {
                        let line_nul = page.line_slice(lo + idx);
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
    fn find_offset(&self, n: i32, off: Option<&mut i32>, dos: i32, no_eol_last: bool) -> i32 {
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
            let target_lines = (n - 1) as u32;
            let mut rem = target_lines;
            let mut size: i64 = 0;
            for group in &self.spans.groups {
                if rem == 0 {
                    break;
                }
                if rem >= group.total_lines
                    && let Some(group_bytes) = group.total_byte_size(dos, eol_delta)
                {
                    size += group_bytes;
                    rem -= group.total_lines;
                    continue;
                }
                for chunk in &group.chunks {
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
                                } else if let Some(v) =
                                    self.orig_line_byte_offset(*orig_start + take)
                                {
                                    v
                                } else {
                                    return -1;
                                };
                                size += (b1 - b0) as i64 + i64::from(take) * eol_delta;
                            }
                            LineSpan::Owned(page) => {
                                if take as usize == page.len() {
                                    size +=
                                        page.byte_len() as i64 + i64::from(take) * i64::from(dos);
                                } else {
                                    for &(_, len_with_nul) in &page.lines[..take as usize] {
                                        size += i64::from(len_with_nul) + i64::from(dos);
                                    }
                                }
                            }
                        }
                        rem -= take;
                    }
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
        let offset = off.as_deref().copied().map_or(0, i64::from);
        if offset <= 0 {
            return 1;
        }

        let mut cur_line: i32 = 1;
        let mut size: i64 = 0;
        for group in &self.spans.groups {
            if let Some(group_bytes) = group.total_byte_size(dos, eol_delta)
                && offset >= size + group_bytes
            {
                size += group_bytes;
                cur_line += group.total_lines as i32;
                continue;
            }
            for chunk in &group.chunks {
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
                            } else if let Some(v) = self.orig_line_byte_offset(*orig_start + sp_len)
                            {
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
                            let scan_orig_hi =
                                (blk_orig_start + BLOCK_LINES).min(*orig_start + sp_len);
                            let Some(blk_b0) = self.orig_line_byte_offset(scan_orig_lo) else {
                                return -1;
                            };
                            let Some(blk_b1) = self.orig_line_byte_offset(scan_orig_hi) else {
                                return -1;
                            };
                            let lines_before_blk = scan_orig_lo - *orig_start;
                            let mut pos_size = size
                                + (blk_b0 - b0) as i64
                                + i64::from(lines_before_blk) * eol_delta;
                            let raw_len = (blk_b1 - blk_b0) as usize;
                            let mut stack_buf = [0u8; 8192];
                            let mut heap_buf;
                            let raw: &mut [u8] = if raw_len <= stack_buf.len() {
                                &mut stack_buf[..raw_len]
                            } else {
                                heap_buf = vec![0u8; raw_len];
                                &mut heap_buf[..]
                            };
                            let Some(got) = read_at_exact_or_eof(&self.file, raw, blk_b0) else {
                                return -1;
                            };
                            if got < raw_len {
                                return -1;
                            }
                            let mut line_start = 0usize;
                            for (lnum, nl) in (cur_line + lines_before_blk as i32..)
                                .zip(memchr::memchr_iter(b'\n', raw))
                            {
                                let raw_line_bytes = (nl - line_start + 1) as i64;
                                let line_bytes = raw_line_bytes + eol_delta;
                                if offset < pos_size + line_bytes {
                                    if let Some(slot) = off {
                                        *slot = (offset - pos_size) as i32;
                                    }
                                    return lnum;
                                }
                                pos_size += line_bytes;
                                line_start = nl + 1;
                            }
                            return -1;
                        }
                        LineSpan::Owned(page) => {
                            let sp_bytes =
                                page.byte_len() as i64 + i64::from(sp_len) * i64::from(dos);
                            if offset >= size + sp_bytes {
                                size += sp_bytes;
                                cur_line += sp_len as i32;
                                continue;
                            }
                            for &(_, len_with_nul) in &page.lines {
                                let line_bytes = i64::from(len_with_nul) + i64::from(dos);
                                if offset < size + line_bytes {
                                    if let Some(slot) = off {
                                        *slot = (offset - size) as i32;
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
        }
        -1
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
        let req_end = hi_limit as u32;
        let mut units: Vec<SearchUnit> = Vec::with_capacity(64);
        let mut total_bytes: usize = 0;
        let mut max_file_end: u64 = 0;
        let mut cur_line: u32 = 0;

        // Target ~4096 lines (~300-512 KiB) per FileChunk, aligned to `BLOCK_LINES` checkpoints.
        const CHUNK_LINES: u32 = BLOCK_LINES * 16;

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
                LineSpan::Owned(page) => {
                    let cloned = if sub_lo == 0 && sub_hi as usize == page.len() {
                        page.clone()
                    } else {
                        page.slice_clone(sub_lo as usize, sub_hi as usize)
                    };
                    total_bytes = total_bytes.saturating_add(cloned.byte_len() as usize);
                    units.push(SearchUnit::Owned {
                        first_lnum: (cur_line + sub_lo) as i32 + 1,
                        page: cloned,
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
        page: OwnedPage,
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
            Self::Owned { page, .. } => page.byte_len() as usize,
        }
    }
}

pub struct LargeFileSearchSnapshot {
    pub(crate) file: File,
    pub(crate) is_dos: bool,
    pub(crate) units: Vec<SearchUnit>,
    pub(crate) total_lines: i32,
    pub(crate) total_bytes: usize,
}

impl LargeFileSearchSnapshot {
    /// Materializes the full Tree-sitter byte representation off the main thread,
    /// translating Vim internal `\n` (embedded NUL) in `Owned` pages to `\0` and
    /// stripping `\r` from CRLF when `is_dos` is set.
    pub fn materialize_ts_bytes(&self, omit_last_eol: bool) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(self.total_bytes.saturating_add(16));
        let mut scratch = Vec::new();
        for unit in &self.units {
            match unit {
                SearchUnit::FileChunk {
                    byte_start,
                    byte_end,
                    ..
                } => {
                    let len = byte_end.saturating_sub(*byte_start) as usize;
                    if len == 0 {
                        continue;
                    }
                    scratch.resize(len, 0);
                    let mut off = 0usize;
                    while off < len {
                        let n = read_at_exact_or_eof(
                            &self.file,
                            &mut scratch[off..],
                            *byte_start + off as u64,
                        )?;
                        if n == 0 {
                            return None;
                        }
                        off += n;
                    }
                    if !self.is_dos {
                        out.extend_from_slice(&scratch);
                    } else {
                        let mut i = 0usize;
                        while i < len {
                            if scratch[i] == b'\r' && i + 1 < len && scratch[i + 1] == b'\n' {
                                out.push(b'\n');
                                i += 2;
                            } else {
                                out.push(scratch[i]);
                                i += 1;
                            }
                        }
                    }
                }
                SearchUnit::Owned { page, .. } => {
                    for li in 0..page.len() {
                        let raw = page.line_slice(li);
                        let line = &raw[..raw.len().saturating_sub(1)];
                        for &b in line {
                            out.push(if b == b'\n' { 0 } else { b });
                        }
                        out.push(b'\n');
                    }
                }
            }
        }
        if omit_last_eol {
            if out.last() == Some(&b'\n') {
                out.pop();
            }
        } else if !out.is_empty() && out.last() != Some(&b'\n') {
            out.push(b'\n');
        }
        Some(out)
    }
}

/// Builds a `LargeFileSearchSnapshot` for `buf` over 1-based `[start_lnum..=end_lnum]`.
///
/// # Safety
/// Caller must invoke on the main editor thread with live `buf` after flushing any dirty line.
pub unsafe fn search_snapshot(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
) -> Option<LargeFileSearchSnapshot> {
    if !has_active() {
        return None;
    }
    // SAFETY: Caller passes a live `buf_T*`; null is rejected by `from_raw`.
    let buffer = (unsafe { LiveBuffer::from_raw(buf) })?;
    let fnum = buffer.number();
    STORES.with_borrow(|reg| {
        let s = reg.get(buf as usize, fnum)?;
        s.build_search_snapshot(start_lnum, end_lnum)
    })
}

/// Whether some text of `buf` could not be read back from its snapshot. The buffer then holds
/// more than its lines show, so `:w` must report an error instead of writing them.
pub fn read_failed(buf: LiveBuffer<'_>) -> bool {
    has_active()
        && STORES.with_borrow(|reg| {
            reg.get(buf.as_ptr() as usize, buf.number())
                .is_some_and(|s| s.read_failed)
        })
}

/// Attaches an `IndexedFile` as a `LargeFileStore` for `buf`.
/// Whether recovery of `buf` would read lines from the original file. False if `buf` has no store.
pub fn swap_needs_original(buf: LiveBuffer<'_>) -> bool {
    STORES.with_borrow(|reg| {
        reg.get(buf.as_ptr() as usize, buf.number())
            .is_some_and(LargeFileStore::swap_needs_original)
    })
}

/// Forgets what the swap file of `buf` holds, after a new one was opened.
pub fn reset_swap(buf: LiveBuffer<'_>) {
    STORES.with_borrow_mut(|reg| {
        if let Some(store) = reg.get_mut(buf.as_ptr() as usize, buf.number()) {
            store.reset_swap();
        }
    });
}

/// Brings the swap file of `buf` one step closer to the buffer text; repeat on [`SwapStep::More`].
/// `swap` is its name. With `embed` the swap file gets every line and recovery no longer needs the original file.
pub fn sync_swap_step(buf: LiveBuffer<'_>, swap: &Path, page: usize, embed: bool) -> SwapStep {
    STORES.with_borrow_mut(|reg| {
        reg.get_mut(buf.as_ptr() as usize, buf.number())
            .map_or(SwapStep::Failed, |store| {
                store.sync_swap_step(swap, page, embed)
            })
    })
}

pub fn attach(buf: LiveBuffer<'_>, idx: IndexedFile) -> i32 {
    let fnum = buf.number();
    let line_count = idx.line_count;
    let store = LargeFileStore::from_indexed(fnum, idx);
    let was_new = STORES.with_borrow_mut(|reg| reg.insert(buf.as_ptr() as usize, store));
    if was_new {
        ACTIVE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    line_count
}

/// Fetches 1-based line `lnum` from `buf`'s `LargeFileStore`.
#[inline]
pub fn get_line(buf: LiveBuffer<'_>, lnum: i32) -> Option<(*mut u8, usize)> {
    if !has_active() {
        return None;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let s = reg.get_mut(buf.as_ptr() as usize, fnum)?;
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
    if !has_active() {
        return false;
    }
    // SAFETY: Caller passes a live `buf_T*`; null is rejected by `from_raw`.
    let Some(buffer) = (unsafe { LiveBuffer::from_raw(buf) }) else {
        return false;
    };
    let fnum = buffer.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf as usize, fnum) else {
            return false;
        };
        let mut emitted = 0usize;
        if count == 0 {
            return true;
        }
        let Some((mut gi, mut ci, mut si, mut off)) = s.locate(start_lnum) else {
            for i in 0..count {
                let (ptr, len_with_nul) = s.get_line(start_lnum + i as i32);
                cb(i, ptr.cast_const(), len_with_nul.saturating_sub(1));
            }
            return true;
        };
        while emitted < count && gi < s.spans.groups.len() {
            while emitted < count && ci < s.spans.groups[gi].chunks.len() {
                while emitted < count && si < s.spans.groups[gi].chunks[ci].spans.len() {
                    let sp_len = s.spans.groups[gi].chunks[ci].spans[si].len() as usize;
                    let take = (sp_len - off).min(count - emitted);
                    match &s.spans.groups[gi].chunks[ci].spans[si] {
                        LineSpan::Owned(page) => {
                            for &(st, ln) in &page.lines[off..off + take] {
                                let ptr = page.data[st as usize..].as_ptr();
                                cb(emitted, ptr, (ln as usize).saturating_sub(1));
                                emitted += 1;
                            }
                        }
                        LineSpan::File { orig_start, .. } => {
                            let mut orig_cur = *orig_start + off as u32;
                            let mut rem = take;
                            // Bulk sequential read fast path: stream large contiguous `File` runs
                            // in 256 KiB `pread` chunks without thrashing the 64-line LRU cache.
                            if rem >= (BLOCK_LINES as usize) * 4
                                && let Some(b0) = s.orig_line_byte_offset(orig_cur)
                                && let Some(b1) = s.orig_line_byte_offset(orig_cur + rem as u32)
                                && b1 >= b0
                            {
                                const BULK_CHUNK: usize = 256 * 1024;
                                let mut buf = vec![0u8; BULK_CHUNK.min((b1 - b0) as usize).max(1)];
                                let mut carry: Vec<u8> = Vec::new();
                                let mut file_off = b0;
                                let mut ok_bulk = true;
                                while file_off < b1 && rem > 0 {
                                    let to_read = ((b1 - file_off) as usize).min(buf.len());
                                    let Some(got) = read_at_exact_or_eof(
                                        &s.file,
                                        &mut buf[..to_read],
                                        file_off,
                                    ) else {
                                        ok_bulk = false;
                                        break;
                                    };
                                    if got == 0 {
                                        ok_bulk = false;
                                        break;
                                    }
                                    file_off += got as u64;
                                    let chunk = &buf[..got];
                                    let mut pos = 0usize;
                                    for nl in memchr::memchr_iter(b'\n', chunk) {
                                        if rem == 0 {
                                            break;
                                        }
                                        if carry.is_empty() {
                                            let mut end = nl;
                                            if s.is_dos && end > pos && chunk[end - 1] == b'\r' {
                                                end -= 1;
                                            }
                                            let ptr = chunk[pos..].as_ptr();
                                            cb(emitted, ptr, end - pos);
                                        } else {
                                            carry.extend_from_slice(&chunk[pos..nl]);
                                            if s.is_dos && carry.last() == Some(&b'\r') {
                                                carry.pop();
                                            }
                                            cb(emitted, carry.as_ptr(), carry.len());
                                            carry.clear();
                                        }
                                        emitted += 1;
                                        rem -= 1;
                                        orig_cur += 1;
                                        pos = nl + 1;
                                    }
                                    if pos < got && rem > 0 {
                                        carry.extend_from_slice(&chunk[pos..got]);
                                    }
                                }
                                if !ok_bulk {
                                    // External truncation mid-stream: fall back to safe block loop.
                                    while rem > 0 {
                                        cb(emitted, s.empty_line.as_ptr(), 0);
                                        emitted += 1;
                                        rem -= 1;
                                    }
                                }
                            }
                            while rem > 0 {
                                let block_idx = orig_cur / BLOCK_LINES;
                                let in_block = (orig_cur % BLOCK_LINES) as usize;
                                let in_this_block = ((BLOCK_LINES as usize) - in_block).min(rem);
                                let slot_idx = if let Some((lb, ls)) = s.last_slot
                                    && lb == block_idx
                                {
                                    ls
                                } else {
                                    let idx = s.load_block(block_idx);
                                    s.last_slot = Some((block_idx, idx));
                                    idx
                                };
                                let slot = &s.cache[slot_idx];
                                let avail = slot.lines.len().saturating_sub(in_block);
                                let direct = in_this_block.min(avail);
                                if direct > 0 {
                                    for &(st, ln) in &slot.lines[in_block..in_block + direct] {
                                        let ptr = slot.data[st as usize..].as_ptr();
                                        cb(emitted, ptr, (ln as usize).saturating_sub(1));
                                        emitted += 1;
                                    }
                                }
                                for _ in direct..in_this_block {
                                    cb(emitted, s.empty_line.as_ptr(), 0);
                                    emitted += 1;
                                }
                                orig_cur += in_this_block as u32;
                                rem -= in_this_block;
                            }
                        }
                    }
                    off = 0;
                    si += 1;
                }
                ci += 1;
                si = 0;
            }
            gi += 1;
            ci = 0;
            si = 0;
        }
        while emitted < count {
            cb(emitted, s.empty_line.as_ptr(), 0);
            emitted += 1;
        }
        true
    })
}

/// Replaces 1-based line `lnum` in `buf`'s `LargeFileStore`.
pub fn replace_line(buf: LiveBuffer<'_>, lnum: i32, bytes_with_nul: &[u8]) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf.as_ptr() as usize, fnum) else {
            return false;
        };
        s.replace_line(lnum, bytes_with_nul);
        true
    })
}

/// Inserts a line after `after_lnum` (`0` = before line 1) in `buf`'s `LargeFileStore`.
pub fn insert_line(buf: LiveBuffer<'_>, after_lnum: i32, bytes_with_nul: &[u8]) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf.as_ptr() as usize, fnum) else {
            return false;
        };
        s.insert_line(after_lnum, bytes_with_nul);
        true
    })
}

/// Deletes 1-based inclusive range `start..=end` from `buf`'s `LargeFileStore`.
pub fn delete_range(buf: LiveBuffer<'_>, start: i32, end: i32) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf.as_ptr() as usize, fnum) else {
            return false;
        };
        s.delete_range(start, end);
        true
    })
}

/// Marks/queries/clears `:global` line marks on a `LargeFileStore` buffer.
pub fn set_marked(buf: LiveBuffer<'_>, lnum: i32, mark: bool) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf.as_ptr() as usize, fnum) else {
            return false;
        };
        if mark {
            s.marked.insert(lnum);
        } else {
            s.marked.remove(lnum);
        }
        true
    })
}

pub fn is_marked(buf: LiveBuffer<'_>, lnum: i32) -> Option<bool> {
    if !has_active() {
        return None;
    }
    let fnum = buf.number();
    STORES.with_borrow(|reg| {
        let s = reg.get(buf.as_ptr() as usize, fnum)?;
        Some(s.marked.contains(lnum))
    })
}

pub fn pop_first_marked(buf: LiveBuffer<'_>, min_lnum: i32) -> Option<i32> {
    if !has_active() {
        return None;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let s = reg.get_mut(buf.as_ptr() as usize, fnum)?;
        Some(s.marked.pop_first_ge(min_lnum))
    })
}

pub fn clear_marked(buf: LiveBuffer<'_>) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buf.as_ptr() as usize, fnum) else {
            return false;
        };
        s.marked.clear();
        true
    })
}

/// Implements `reovim_ml_find_offset` for a `LargeFileStore`-backed buffer.
pub fn find_offset(
    buf: LiveBuffer<'_>,
    n: i32,
    off: Option<&mut i32>,
    dos: i32,
    no_eol_last: bool,
) -> Option<i32> {
    if !has_active() {
        return None;
    }
    let fnum = buf.number();
    STORES.with_borrow(|reg| {
        let s = reg.get(buf.as_ptr() as usize, fnum)?;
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
    if !has_active() || fd < 0 {
        return None;
    }
    // SAFETY: Caller passes a live `buf_T*`; null is rejected by `from_raw`.
    let buffer = (unsafe { LiveBuffer::from_raw(buf) })?;
    let fnum = buffer.number();
    STORES.with_borrow(|reg| {
        let s = reg.get(buf as usize, fnum)?;
        s.stream_write_range(fd, start, end, want_dos, omit_last_eol)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(text: &[u8]) -> (File, LargeFileStore) {
        let dir = PrivateDir::create_in(&std::env::temp_dir()).expect("private directory");
        let path = dir.0.join("source");
        std::fs::write(&path, text).expect("write the source");
        let source = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .expect("open the source");
        let idx = index_fd_streaming(source.as_raw_fd(), 0, text.len() as u64, false, true)
            .expect("index the source");
        (source, LargeFileStore::from_indexed(1, idx))
    }

    fn line(s: &mut LargeFileStore, lnum: i32) -> Vec<u8> {
        s.get_line(lnum);
        let page = s.build_search_snapshot(lnum, lnum).expect("snapshot");
        page.materialize_ts_bytes(true).expect("line bytes")
    }

    #[test]
    fn text_survives_changes_to_the_source_file() {
        let text: Vec<u8> = (0..1000)
            .flat_map(|i| format!("line {i}\n").into_bytes())
            .collect();
        let (source, mut s) = store(&text);
        source.set_len(0).expect("truncate the source");
        source
            .write_all_at(b"other\n", 0)
            .expect("rewrite the source");
        assert_eq!(line(&mut s, 1), b"line 0");
        assert_eq!(line(&mut s, 1000), b"line 999");
        assert!(!s.read_failed);
    }

    #[test]
    fn a_failed_read_is_recorded_for_the_writer() {
        let text = b"some text\n".repeat(1000);
        let (_source, mut s) = store(&text);
        // An empty file stands in for a snapshot that can no longer be read.
        s.file = File::open("/dev/null").expect("open the null device");
        s.get_line(500);
        assert!(s.read_failed);
        let out = File::open("/dev/null").expect("open the null device");
        assert_eq!(
            s.stream_write_range(out.as_raw_fd(), 1, 1000, false, false),
            Some(Err(()))
        );
    }
}
