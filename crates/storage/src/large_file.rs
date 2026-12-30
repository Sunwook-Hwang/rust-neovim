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
//! - Handles `ml_replace`, `ml_append`, and `ml_delete` via a piece-table of line spans
//!   (`LineSpan::File` vs bounded `OwnedPage` contiguous arenas) in a `SumTree`: finding a line or a
//!   byte and changing a line cost O(log spans) plus a scan inside one span, wherever they happen.

mod blocks;
mod marks;
mod pages;
mod recent;
mod sizes;
mod swap_image;

use core::ffi::c_void;
use reovim_base::{deleted_text::DeletedText, typed_refs::LiveBuffer};
use std::borrow::Borrow;
use std::cell::RefCell;
use std::fs::File;
use std::io::Seek;
use std::ops::{AddAssign, Range, RangeInclusive, SubAssign};
use std::os::unix::fs::{DirBuilderExt, FileExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::memfile::Page;
use crate::memline::{LineBuffer, TerminatedLines};
use crate::sum_tree::{Item, Path as SpanPath, SumTree};
pub use blocks::Replacements;
use blocks::{BlockLayout, Edit, FileLines, Loader};
use marks::MarkedLines;
use pages::{PageId, Pages};
use recent::{RecentSpans, SpanText};
pub use swap_image::SwapStep;
use swap_image::{SpanImage, SwapImage};

/// Default threshold above which regular UTF-8 files use lazy `LargeFileStore` (16 MiB).
pub const DEFAULT_LARGE_FILE_THRESHOLD: u64 = 16 * 1024 * 1024;
/// Lines per block: the start of every block is known, so finding a line scans less than one.
const BLOCK_LINES: u32 = 16;
/// Blocks read at once when the line behind or in front of the blocks read last is asked for.
const BLOCKS_AHEAD: u32 = 4;
/// Streaming index chunk size (1 MiB, freed immediately after indexing).
const SCAN_CHUNK_BYTES: usize = 1024 * 1024;
/// Number of decoded runs of blocks retained in the per-buffer LRU cache.
const CACHE_SLOTS: usize = 16;
/// Evicted cache slots whose `data` capacity exceeds 1 MiB are shrunk to avoid permanent RSS bloat.
const CACHE_SLOT_SHRINK_THRESHOLD: usize = 1024 * 1024;
/// Maximum lines in a single `OwnedPage` before splitting (bounds descriptor shifts to <= 2 KiB).
const OWNED_PAGE_MAX: usize = 256;
/// An `OwnedPage` with this much text takes no further lines, so that splitting or compacting one
/// copies a bounded amount besides the longest line.
const OWNED_PAGE_BYTES: u64 = 64 * 1024;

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
pub fn is_active(buf: LiveBuffer<'_>) -> bool {
    has_active() && STORES.with_borrow(|reg| reg.get(buf.as_ptr() as usize, buf.number()).is_some())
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

#[inline]
fn next_page_version() -> u64 {
    PAGE_VERSION.fetch_add(1, Ordering::Relaxed)
}

/// Bounded contiguous arena holding up to `OWNED_PAGE_MAX` NUL-terminated CoW lines.
///
/// Eliminates per-line `Box<[u8]>` `malloc`/`free` churn, bounds descriptor shifts to <= 2 KiB,
/// and maintains `byte_len` in O(1) so the total of a span never iterates inner lines.
#[derive(Default)]
pub(crate) struct LinesPage<D> {
    data: D,
    /// `(start, len_with_nul)` inside `data`; every entry ends with NUL (`0`).
    lines: Vec<(u32, u32)>,
    /// Exact sum of `len_with_nul` across all live lines in `lines`.
    byte_len: u64,
    /// Unique to this text: every change takes a new number.
    version: u64,
}

/// A page of the store. A line of it in the cache of the buffer, and its readers, hold the text.
pub(crate) type OwnedPage = LinesPage<Page>;
/// A copy for another thread.
pub(crate) type PageCopy = LinesPage<Vec<u8>>;

impl<D: Borrow<Vec<u8>>> LinesPage<D> {
    fn to_copy(&self) -> PageCopy {
        PageCopy {
            data: self.data.borrow().clone(),
            lines: self.lines.clone(),
            byte_len: self.byte_len,
            version: self.version,
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }

    #[inline]
    fn is_full(&self) -> bool {
        self.lines.len() >= OWNED_PAGE_MAX || self.byte_len >= OWNED_PAGE_BYTES
    }

    #[inline]
    pub(crate) fn byte_len(&self) -> u64 {
        self.byte_len
    }

    /// The text of all lines, perhaps with text that is not in a line any more.
    #[inline]
    pub(crate) fn text(&self) -> &[u8] {
        self.data.borrow()
    }

    #[inline]
    pub(crate) fn line_slice(&self, idx: usize) -> &[u8] {
        let (start, len) = self.lines[idx];
        let s = start as usize;
        &self.data.borrow()[s..s + len as usize]
    }

    /// The text of a line: no NUL, and not what `++bad=drop` left behind one.
    #[inline]
    pub(crate) fn text_of(&self, idx: usize) -> &[u8] {
        let line = self.line_slice(idx);
        reovim_base::text::stored_text(&line[..line.len().saturating_sub(1)])
    }

    fn slice_clone(&self, lo: usize, hi: usize) -> PageCopy {
        let slice = &self.lines[lo..hi];
        let mut bytes = 0u64;
        for &(_, l) in slice {
            bytes += u64::from(l);
        }
        let mut data = Vec::with_capacity(bytes as usize);
        let mut lines = Vec::with_capacity(slice.len());
        for &(s, l) in slice {
            let ns = data.len() as u32;
            data.extend_from_slice(&self.data.borrow()[s as usize..s as usize + l as usize]);
            lines.push((ns, l));
        }
        PageCopy {
            data,
            lines,
            byte_len: bytes,
            version: next_page_version(),
        }
    }
}

impl OwnedPage {
    fn from_copy(copy: PageCopy) -> Self {
        Self {
            data: Page::new(copy.data),
            lines: copy.lines,
            byte_len: copy.byte_len,
            version: copy.version,
        }
    }

    fn from_single_line(bytes_with_nul: &[u8]) -> Self {
        let mut page = Self {
            data: Page::new(Vec::with_capacity(bytes_with_nul.len().max(64) + 1)),
            lines: Vec::with_capacity(8),
            byte_len: 0,
            version: next_page_version(),
        };
        page.push_line(bytes_with_nul);
        page
    }

    /// The text of all lines, and where line `idx` is in it, with its NUL.
    #[inline]
    fn held_line(&self, idx: usize) -> (Page, Range<usize>) {
        let (start, len) = self.lines[idx];
        let start = start as usize;
        (Page::clone(&self.data), start..start + len as usize)
    }

    #[inline]
    fn append_bytes_nul(&mut self, bytes_with_nul: &[u8]) -> (u32, u32) {
        let data = Page::make_mut(&mut self.data);
        let start = data.len() as u32;
        data.extend_from_slice(bytes_with_nul);
        let len = if bytes_with_nul.last() == Some(&0) {
            bytes_with_nul.len() as u32
        } else {
            data.push(0);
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

    /// Inserts lines at `idx` until the page is full, and returns how many.
    fn fill<L: TerminatedLines + ?Sized>(
        &mut self,
        idx: usize,
        lines: &mut NewLines<'_, L>,
    ) -> usize {
        self.version = next_page_version();
        let behind = self.lines.split_off(idx);
        while self.lines.len() + behind.len() < OWNED_PAGE_MAX
            && self.byte_len < OWNED_PAGE_BYTES
            && let Some(line) = lines.next()
        {
            let (start, len) = self.append_bytes_nul(line);
            self.lines.push((start, len));
            self.byte_len += u64::from(len);
        }
        let count = self.lines.len() - idx;
        self.lines.extend(behind);
        count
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
            let data = Page::make_mut(&mut self.data);
            data[s..s + bytes_with_nul.len()].copy_from_slice(bytes_with_nul);
            if needs_nul {
                data[s + bytes_with_nul.len()] = 0;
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
            self.data = Page::new(new_data);
        }
    }

    /// Splits this page into two balanced halves, returning the right half.
    fn split_half(&mut self) -> OwnedPage {
        self.split_off(self.lines.len() / 2)
    }

    /// Takes the lines from `idx` on.
    fn split_off(&mut self, idx: usize) -> OwnedPage {
        self.version = next_page_version();
        let right_desc = self.lines.split_off(idx);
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
            data: Page::new(right_data),
            lines: right_lines,
            byte_len: right_bytes,
            version: next_page_version(),
        }
    }

    fn extend_from_page(&mut self, other: &OwnedPage) {
        self.version = next_page_version();
        let data = Page::make_mut(&mut self.data);
        data.reserve(other.byte_len as usize);
        self.lines.reserve(other.lines.len());
        for &(s, l) in &other.lines {
            let ns = data.len() as u32;
            data.extend_from_slice(&other.data[s as usize..s as usize + l as usize]);
            self.lines.push((ns, l));
        }
        self.byte_len += other.byte_len;
    }
}

/// Lines on their way into the store. The block layout is told about each one that is taken.
struct NewLines<'a, L: ?Sized> {
    lines: &'a L,
    range: Range<usize>,
    built: LineBuffer,
    /// The line that the next one goes behind.
    after: u32,
    layout: &'a mut BlockLayout,
    too_many_wait: &'a mut bool,
}

impl<L: TerminatedLines + ?Sized> NewLines<'_, L> {
    fn is_empty(&self) -> bool {
        self.range.is_empty()
    }

    fn next(&mut self) -> Option<&[u8]> {
        let line = self.lines.terminated(self.range.next()?, &mut self.built);
        let (after, size) = (self.after, line.len() as u32);
        *self.too_many_wait |= self.layout.wait(Edit::Insert { after, size });
        self.after += 1;
        Some(line)
    }
}

#[derive(Clone, Copy)]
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
    /// `lines` and `bytes` are those of the page.
    Owned {
        page: PageId,
        lines: u32,
        bytes: u64,
    },
}

impl LineSpan {
    #[inline]
    fn len(&self) -> u32 {
        match self {
            Self::File { count, .. } => *count,
            Self::Owned { lines, .. } => *lines,
        }
    }

    /// Where the lines are.
    #[inline]
    fn text(&self) -> SpanText {
        match *self {
            Self::File { orig_start, .. } => SpanText::File(orig_start),
            Self::Owned { page, .. } => SpanText::Page(page),
        }
    }
}

/// Lines and bytes of some spans.
#[derive(Clone, Copy, Default)]
struct SpanTotal {
    lines: u32,
    /// How many of `lines` are lines of the backing file.
    file_lines: u32,
    /// `File` spans whose byte range could not be read. They are missing in `bytes`.
    unknown: u32,
    /// File lines count with the line ends they have in the file, owned lines with their NUL.
    bytes: u64,
}

impl SpanTotal {
    /// The size in a file whose line ends are `eol` bytes long, where the backing file has
    /// `file_eol`.
    #[inline]
    fn byte_size(&self, eol: i64, file_eol: i64) -> i64 {
        self.bytes as i64
            + i64::from(self.file_lines) * (eol - file_eol)
            + i64::from(self.lines - self.file_lines) * (eol - 1)
    }
}

impl AddAssign for SpanTotal {
    #[inline]
    fn add_assign(&mut self, other: Self) {
        self.lines += other.lines;
        self.file_lines += other.file_lines;
        self.unknown += other.unknown;
        self.bytes += other.bytes;
    }
}

impl SubAssign for SpanTotal {
    #[inline]
    fn sub_assign(&mut self, other: Self) {
        self.lines -= other.lines;
        self.file_lines -= other.file_lines;
        self.unknown -= other.unknown;
        self.bytes -= other.bytes;
    }
}

impl Item for LineSpan {
    type Total = SpanTotal;
    type Note = SpanImage;

    #[inline]
    fn total(&self) -> SpanTotal {
        match self {
            Self::File {
                count,
                byte_start,
                byte_end,
                ..
            } => {
                let known = *byte_start != u64::MAX && *byte_end != u64::MAX;
                SpanTotal {
                    lines: *count,
                    file_lines: *count,
                    unknown: u32::from(!known),
                    bytes: if known { *byte_end - *byte_start } else { 0 },
                }
            }
            Self::Owned { lines, bytes, .. } => SpanTotal {
                lines: *lines,
                file_lines: 0,
                unknown: 0,
                bytes: *bytes,
            },
        }
    }
}

struct CacheSlot {
    first_block: u32,
    last_used: u64,
    /// Packed NUL-terminated lines of one block or of `BLOCKS_AHEAD` blocks (capacity reused on
    /// eviction unless it exceeds `CACHE_SLOT_SHRINK_THRESHOLD` or somebody still reads a line of it).
    data: Page,
    /// `(start, len_with_nul)` inside `data` for each line of the blocks.
    lines: Vec<(u32, u32)>,
}

impl CacheSlot {
    /// Which of `lines` line `orig_line` of the file is.
    #[inline]
    fn index_of(&self, orig_line: u32) -> Option<usize> {
        let index = orig_line.checked_sub(self.first_block * BLOCK_LINES)? as usize;
        (index < self.lines.len()).then_some(index)
    }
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
    source: &File,
    bom_len: usize,
    file_size: u64,
    want_dos: bool,
    allow_unix_fallback: bool,
) -> Option<IndexedFile> {
    let file = private_snapshot(source, file_size)?;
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
    let mut checkpoints: Vec<u64> = Vec::with_capacity(((body_len / 1024) as usize).max(64));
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

/// Collects text for `file` and writes it in large pieces.
struct OutBuffer<'a> {
    write_all: &'a mut dyn FnMut(&[u8]) -> Result<(), ()>,
    buf: Vec<u8>,
    /// How much of `buf` is waiting to be written.
    len: usize,
    written: u64,
}

impl OutBuffer<'_> {
    /// Fails if the write does, or when the user interrupts it.
    fn flush(&mut self) -> Result<(), ()> {
        if reovim_base::editor_globals::got_int() {
            return Err(());
        }
        (self.write_all)(&self.buf[..self.len])?;
        self.written += self.len as u64;
        self.len = 0;
        Ok(())
    }

    /// The free part of the buffer, which is not empty.
    #[inline]
    fn room(&mut self) -> Result<&mut [u8], ()> {
        if self.len == self.buf.len() {
            self.flush()?;
        }
        Ok(&mut self.buf[self.len..])
    }

    /// Adds `text`. A NUL of the file is a line feed in the buffer text: `nul_as_nl`.
    fn put(&mut self, mut text: &[u8], nul_as_nl: bool) -> Result<(), ()> {
        while !text.is_empty() {
            let room = self.room()?;
            let (now, later) = text.split_at(text.len().min(room.len()));
            let room = &mut room[..now.len()];
            room.copy_from_slice(now);
            if nul_as_nl {
                for byte in room.iter_mut().filter(|byte| **byte == b'\n') {
                    *byte = 0;
                }
            }
            self.len += now.len();
            text = later;
        }
        Ok(())
    }
}

pub struct LargeFileStore {
    fnum: i32,
    file: File,
    is_dos: bool,
    checkpoints: Vec<u64>,
    spans: SumTree<LineSpan>,
    /// The text of the `Owned` spans.
    pages: Pages,
    cache: Vec<CacheSlot>,
    clock: u64,
    /// A block could not be read in full, so some lines were served as empty ones.
    read_failed: bool,
    /// Marked 1-based line numbers for `:global` / `:vglobal`.
    marked: MarkedLines,
    recent: RecentSpans,
    /// The slot of `cache` used last.
    last_slot: usize,
    swap: SwapImage,
    layout: BlockLayout,
}

/// A span of a page that becomes one of `pages`.
fn new_page_span(pages: &mut Pages, page: OwnedPage) -> LineSpan {
    let (lines, bytes) = (page.len() as u32, page.byte_len());
    LineSpan::Owned {
        page: pages.add(page),
        lines,
        bytes,
    }
}

impl LargeFileStore {
    fn from_indexed(fnum: i32, idx: IndexedFile) -> Self {
        let mut pages = Pages::default();
        let byte_start = idx.checkpoints.first().copied().unwrap_or(0);
        let byte_end = idx.checkpoints.last().copied().unwrap_or(byte_start);
        let file_span = LineSpan::File {
            orig_start: 0,
            count: idx.line_count as u32,
            byte_start,
            byte_end,
        };
        // Match `ml_append_bulk_current` contract: trailing empty placeholder line N+1 that
        // `readfile` removes after handling any `tail`.
        let placeholder = new_page_span(&mut pages, OwnedPage::from_single_line(&[0u8]));
        Self {
            fnum,
            file: idx.file,
            is_dos: idx.is_dos,
            checkpoints: idx.checkpoints,
            spans: SumTree::new(vec![file_span, placeholder]),
            pages,
            cache: Vec::with_capacity(CACHE_SLOTS),
            clock: 0,
            read_failed: false,
            marked: MarkedLines::default(),
            recent: RecentSpans::default(),
            last_slot: 0,
            swap: SwapImage::new(),
            layout: BlockLayout::default(),
        }
    }

    #[inline]
    fn total_lines(&self) -> i32 {
        self.spans.total().lines as i32
    }

    /// Finds the span of 1-based `lnum`, and the 0-based line in it.
    #[inline]
    fn locate(&self, lnum: i32) -> Option<(SpanPath, usize)> {
        if let Some((place, line)) = self.recent.find(lnum) {
            return Some((place.path, line));
        }
        if lnum < 1 {
            return None;
        }
        let (path, line) = self
            .spans
            .find(|total| total.lines.into(), i64::from(lnum) - 1)?;
        Some((path, line as usize))
    }

    /// The slot of the cache that holds line `orig_line` of the file, and the line in it.
    #[inline]
    fn cached(&self, orig_line: u32) -> Option<(usize, usize)> {
        let find = |at: usize| Some((at, self.cache.get(at)?.index_of(orig_line)?));
        find(self.last_slot).or_else(|| (0..self.cache.len()).find_map(find))
    }

    /// Like `cached`, but reads the line if it is not there. `None` if that fails.
    #[inline]
    fn load(&mut self, orig_line: u32) -> Option<(usize, usize)> {
        let last = self.cache.get(self.last_slot);
        if let Some(index) = last.and_then(|slot| slot.index_of(orig_line)) {
            return Some((self.last_slot, index));
        }
        let (at, index) = match self.cached(orig_line) {
            Some(found) => found,
            None => {
                let at = self.load_block(orig_line / BLOCK_LINES);
                (at, self.cache[at].index_of(orig_line)?)
            }
        };
        self.clock = self.clock.wrapping_add(1);
        self.cache[at].last_used = self.clock;
        self.last_slot = at;
        Some((at, index))
    }

    /// Reads a block into the cache, and with it the next ones in the direction of reading.
    fn load_block(&mut self, block: u32) -> usize {
        let blocks = self.checkpoints.len() as u32 - 1;
        let (first, end) = match self.cache.get(self.last_slot) {
            Some(last) if last.first_block + last.lines.len() as u32 / BLOCK_LINES == block => {
                (block, block + BLOCKS_AHEAD)
            }
            Some(last) if last.first_block == block + 1 => {
                ((block + 1).saturating_sub(BLOCKS_AHEAD), block + 1)
            }
            _ => (block, block + 1),
        };
        let end = end.min(blocks);

        let at = if self.cache.len() < CACHE_SLOTS {
            self.cache.push(CacheSlot {
                first_block: first,
                last_used: 0,
                data: Page::default(),
                lines: Vec::with_capacity((BLOCK_LINES * BLOCKS_AHEAD) as usize),
            });
            self.cache.len() - 1
        } else {
            let ages = self.cache.iter().map(|slot| slot.last_used).enumerate();
            ages.min_by_key(|&(_, age)| age).map_or(0, |(at, _)| at)
        };
        let slot = &mut self.cache[at];
        slot.first_block = first;
        slot.lines.clear();
        let (Some(&start), Some(&stop)) = (
            self.checkpoints.get(first as usize),
            self.checkpoints.get(end as usize),
        ) else {
            return at;
        };

        let raw_len = stop.saturating_sub(start) as usize;
        if slot.data.capacity() > CACHE_SLOT_SHRINK_THRESHOLD || Page::strong_count(&slot.data) > 1
        {
            slot.data = Page::default();
        }
        let data = Page::make_mut(&mut slot.data);
        // The old text is overwritten, it need not be cleared.
        data.resize(raw_len, 0);
        let got = read_at_exact_or_eof(&self.file, data, start).unwrap_or(0);
        data.truncate(got);
        self.read_failed |= got < raw_len;

        let mut pos = 0usize;
        for nl in memchr::memchr_iter(b'\n', data) {
            let mut end = nl;
            if self.is_dos && end > pos && data[end - 1] == b'\r' {
                end -= 1;
            }
            slot.lines.push((pos as u32, (end - pos + 1) as u32));
            pos = nl + 1;
        }
        for &(s, l) in &slot.lines {
            data[(s + l - 1) as usize] = 0;
        }
        if pos < got {
            let mut end = got;
            if self.is_dos && end > pos && data[end - 1] == b'\r' {
                end -= 1;
                data[end] = 0;
            } else {
                data.push(0);
            }
            slot.lines.push((pos as u32, (end - pos + 1) as u32));
        }
        at
    }

    /// The text of the span of 1-based `lnum`, and the 0-based line in it. Remembers the span.
    #[inline]
    fn text_at(&mut self, lnum: i32) -> Option<(SpanText, usize)> {
        if let Some((place, line)) = self.recent.find(lnum) {
            return Some((place.text, line));
        }
        let (path, line) = self.locate(lnum)?;
        let span = self.spans.get(&path)?;
        self.recent
            .add(lnum - line as i32, span.len(), path, span.text());
        Some((span.text(), line))
    }

    /// The page with a line, and where the line is in it, with its NUL. `None` if there is no such line or
    /// it cannot be read.
    #[inline]
    fn get_line(&mut self, lnum: i32) -> Option<(Page, Range<usize>)> {
        let (text, off) = self.text_at(lnum)?;
        let orig_line = match text {
            SpanText::Page(page) => return Some(self.pages.get(page).held_line(off)),
            SpanText::File(orig_start) => orig_start + off as u32,
        };
        let (at, index) = self.load(orig_line)?;
        let slot = &self.cache[at];
        let (start, len) = slot.lines[index];
        let start = start as usize;
        Some((Page::clone(&slot.data), start..start + len as usize))
    }

    /// The text of a line without its NUL. Empty if there is no such line or it cannot be read.
    #[inline]
    fn line_bytes(&mut self, lnum: i32) -> &[u8] {
        let Some((text, off)) = self.text_at(lnum) else {
            return &[];
        };
        let orig_line = match text {
            SpanText::Page(page) => {
                let line = self.pages.get(page).line_slice(off);
                return &line[..line.len() - 1];
            }
            SpanText::File(orig_start) => orig_start + off as u32,
        };
        let Some((at, index)) = self.load(orig_line) else {
            return &[];
        };
        let slot = &self.cache[at];
        let (start, len) = slot.lines[index];
        &slot.data[start as usize..][..len as usize - 1]
    }

    /// A copy of the text of a line.
    fn line_text(&mut self, lnum: i32) -> Vec<u8> {
        self.line_bytes(lnum).to_vec()
    }

    /// Runs `ask` with the block layout, which reads the file through the store.
    fn with_layout<R>(&mut self, ask: impl FnOnce(&mut BlockLayout, &mut Self) -> R) -> R {
        let mut layout = std::mem::take(&mut self.layout);
        let answer = ask(&mut layout, self);
        self.layout = layout;
        answer
    }

    /// Tells the block layout about an edit whose effect on the blocks nobody asks for.
    #[inline]
    fn log_edit(&mut self, edit: Edit) {
        if self.layout.wait(edit) {
            self.with_layout(BlockLayout::apply_waiting);
        }
    }

    /// The length of a line in the file, if it can be told without reading.
    #[inline]
    fn orig_line_disk_len_cached(&self, orig_line: u32) -> Option<u64> {
        let (at, index) = self.cached(orig_line)?;
        let (_, len_with_nul) = self.cache[at].lines[index];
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

    /// The page at `path`, if it has room for another line.
    fn page_with_room(&self, path: Option<SpanPath>) -> Option<SpanPath> {
        path.filter(
            |path| matches!(self.spans.get(path), Some(&LineSpan::Owned { page, .. }) if !self.pages.get(page).is_full()),
        )
    }

    /// Changes the span at `path`, which starts at line `first`, to another one of the same lines.
    fn set_span(&mut self, path: &SpanPath, first: i32, new: LineSpan) {
        self.recent.set_text(first, new.text());
        self.spans.update(path, |span| *span = new);
    }

    /// Makes a span of a new page in front of `path`.
    fn insert_page(&mut self, path: &SpanPath, page: OwnedPage) {
        self.recent.clear();
        let span = new_page_span(&mut self.pages, page);
        self.spans.splice(path, 0, [span]);
    }

    /// Frees the pages whose lines are all in `lines`. The span at `path` starts at line `first`.
    fn release_pages(&mut self, path: &SpanPath, mut first: i32, lines: RangeInclusive<i32>) {
        for span in self.spans.iter_from(*path) {
            let next = first + span.len() as i32;
            if first > *lines.end() {
                break;
            }
            if let LineSpan::Owned { page, .. } = *span
                && first >= *lines.start()
                && next - 1 <= *lines.end()
            {
                self.pages.release(page);
            }
            first = next;
        }
    }

    /// Changes the page at `path`.
    fn edit_page<R>(
        &mut self,
        path: &SpanPath,
        edit: impl FnOnce(&mut OwnedPage) -> R,
    ) -> Option<R> {
        self.spans.update(path, |span| match span {
            LineSpan::Owned { page, lines, bytes } => {
                let page = self.pages.get_mut(*page);
                let result = edit(page);
                (*lines, *bytes) = (page.len() as u32, page.byte_len());
                Some(result)
            }
            LineSpan::File { .. } => None,
        })?
    }

    /// Moves the text of the page behind `path` into the page at `path` if one page can hold both.
    fn join_with_next(&mut self, path: &SpanPath) {
        let Some(next) = self.spans.next(path) else {
            return;
        };
        let (
            Some(&LineSpan::Owned { page, .. }),
            Some(&LineSpan::Owned {
                page: next_page, ..
            }),
        ) = (self.spans.get(path), self.spans.get(&next))
        else {
            return;
        };
        let (page, more) = (self.pages.get(page), self.pages.get(next_page));
        if page.len() + more.len() > OWNED_PAGE_MAX
            || page.byte_len() + more.byte_len() > OWNED_PAGE_BYTES
        {
            return;
        }
        let more = self.pages.release(next_page);
        self.edit_page(path, |page| page.extend_from_page(&more));
        self.recent.clear();
        self.spans.remove(&next, Some(&next.behind()));
    }

    fn replace_line(&mut self, lnum: i32, bytes_with_nul: &[u8]) {
        let Some((path, off)) = self.locate(lnum) else {
            return;
        };
        let (orig, cnt, b_start, b_end) = match self.spans.get(&path) {
            Some(&LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            }) => (orig_start, count, byte_start, byte_end),
            Some(LineSpan::Owned { .. }) => {
                let second = self.edit_page(&path, |page| {
                    page.replace_line(off, bytes_with_nul);
                    // Many lines that grew: the page must not grow with all of them.
                    (page.byte_len() > 2 * OWNED_PAGE_BYTES && page.len() > 1)
                        .then(|| page.split_half())
                });
                if let Some(Some(second)) = second {
                    self.insert_page(&path.behind(), second);
                }
                return;
            }
            None => return,
        };
        let off = off as u32;

        if cnt == 1 {
            let page = OwnedPage::from_single_line(bytes_with_nul);
            let span = new_page_span(&mut self.pages, page);
            self.set_span(&path, lnum, span);
            self.join_with_next(&path);
            if let Some(previous) = self
                .locate(lnum)
                .and_then(|(path, _)| self.spans.previous(&path))
            {
                self.join_with_next(&previous);
            }
            return;
        }
        if off == 0
            && let Some(previous) = self.page_with_room(self.spans.previous(&path))
        {
            // Replacing line after line downwards: the file span gives its first line to the page
            // in front of it.
            let next_start = self
                .orig_line_disk_len_cached(orig)
                .filter(|_| b_start != u64::MAX)
                .map(|len| b_start + len);
            let rest = self.make_file_span(orig + 1, cnt - 1, next_start, Some(b_end));
            self.edit_page(&previous, |page| page.push_line(bytes_with_nul));
            self.recent.border_moved(lnum, lnum + 1);
            self.set_span(&path, lnum + 1, rest);
            return;
        }
        if off == cnt - 1
            && let Some(next) = self.page_with_room(self.spans.next(&path))
        {
            let rest = self.make_file_span(orig, cnt - 1, Some(b_start), None);
            self.spans.update(&path, |span| *span = rest);
            self.edit_page(&next, |page| page.insert_line(0, bytes_with_nul));
            self.recent.border_moved(lnum + 1, lnum);
            return;
        }
        let mut parts = Vec::with_capacity(3);
        if off > 0 {
            parts.push(self.make_file_span(orig, off, Some(b_start), None));
        }
        let page = OwnedPage::from_single_line(bytes_with_nul);
        parts.push(new_page_span(&mut self.pages, page));
        if off + 1 < cnt {
            parts.push(self.make_file_span(orig + off + 1, cnt - off - 1, None, Some(b_end)));
        }
        self.recent.clear();
        self.spans.splice(&path, 1, parts);
    }

    fn insert_line(&mut self, after_lnum: i32, bytes_with_nul: &[u8]) {
        let after_lnum = after_lnum.clamp(0, self.total_lines());
        // `at`: the lines of the span that stay in front of the new one.
        let (path, at) = if after_lnum == 0 {
            (self.spans.first(), 0)
        } else {
            match self.locate(after_lnum) {
                Some((path, off)) => (path, off + 1),
                None => return,
            }
        };
        self.insert_into_span(&path, at, after_lnum, bytes_with_nul);
        self.marked.shift_insert(after_lnum, 1);
    }

    /// Inserts lines after `after_lnum`, which exists, and returns how many. Only the lines around
    /// the place are looked up: the others go straight into pages of their own.
    fn insert_lines<L: TerminatedLines + ?Sized>(
        &mut self,
        after_lnum: i32,
        mut lines: NewLines<'_, L>,
    ) -> i32 {
        let Some(first) = lines.next() else {
            return 0;
        };
        self.insert_line(after_lnum, first);
        if lines.is_empty() {
            return 1;
        }
        let mut last = after_lnum + 1;
        let Some((path, line)) = self.locate(last) else {
            return 1;
        };
        // The page that took the first line also takes the next ones.
        let filled = self.edit_page(&path, |page| {
            let count = page.fill(line + 1, &mut lines);
            let behind = line + 1 + count;
            let cut = !lines.is_empty() && behind < page.len();
            (count as i32, cut.then(|| page.split_off(behind)))
        });
        self.recent.clear();
        if let Some((count, behind)) = filled {
            last += count;
            if let Some(behind) = behind {
                self.insert_page(&path.behind(), behind);
            }
        }
        // One buffer grows for all pages; each page gets a copy without spare room.
        let mut page = OwnedPage::default();
        while !lines.is_empty() {
            page.drain_range(0, page.len());
            Page::make_mut(&mut page.data).clear();
            let count = page.fill(0, &mut lines);
            let Some((path, _)) = self.locate(last) else {
                break;
            };
            self.insert_page(&path.behind(), OwnedPage::from_copy(page.to_copy()));
            last += count as i32;
        }
        self.marked
            .shift_insert(after_lnum + 1, last - after_lnum - 1);
        last - after_lnum
    }

    fn insert_into_span(
        &mut self,
        path: &SpanPath,
        at: usize,
        after_lnum: i32,
        bytes_with_nul: &[u8],
    ) {
        let Some(&span) = self.spans.get(path) else {
            return;
        };
        let len = span.len() as usize;
        let file = match span {
            LineSpan::Owned { page, .. } if !self.pages.get(page).is_full() => {
                self.edit_page(path, |page| page.insert_line(at, bytes_with_nul));
                self.recent.resized(after_lnum - at as i32 + 1, 1);
                return;
            }
            LineSpan::Owned { .. } => None,
            LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            } => Some((orig_start, count, byte_start, byte_end)),
        };
        if at == len
            && let Some(next) = self.page_with_room(self.spans.next(path))
        {
            self.edit_page(&next, |page| page.insert_line(0, bytes_with_nul));
            self.recent.resized(after_lnum + 1, 1);
            return;
        }
        let line = || OwnedPage::from_single_line(bytes_with_nul);
        if at == 0 {
            self.insert_page(path, line());
        } else if at == len {
            // Bulk appends come here once per page; the lines of a full page are not copied.
            self.insert_page(&path.behind(), line());
        } else if let Some((orig, cnt, b_start, b_end)) = file {
            let before = at as u32;
            let cut = self.orig_line_byte_offset(orig + before);
            let parts = [
                self.make_file_span(orig, before, Some(b_start), cut),
                new_page_span(&mut self.pages, line()),
                self.make_file_span(orig + before, cnt - before, cut, Some(b_end)),
            ];
            self.recent.clear();
            self.spans.splice(path, 1, parts);
        } else {
            let second = self.edit_page(path, |page| {
                let mut second = page.split_half();
                match at.checked_sub(page.len()) {
                    Some(at) if at > 0 => second.insert_line(at, bytes_with_nul),
                    _ => page.insert_line(at, bytes_with_nul),
                };
                second
            });
            if let Some(second) = second {
                self.insert_page(&path.behind(), second);
            }
        }
    }

    /// Deletes lines `from..to` (0-based) of the span at `path`, not all of them. The span starts
    /// at line `first`.
    fn delete_in_span(&mut self, path: &SpanPath, first: i32, from: u32, to: u32) {
        let file = match self.spans.get(path) {
            Some(&LineSpan::File {
                orig_start,
                count,
                byte_start,
                byte_end,
            }) => (orig_start, count, byte_start, byte_end),
            Some(LineSpan::Owned { .. }) => {
                self.edit_page(path, |page| page.drain_range(from as usize, to as usize));
                return;
            }
            None => return,
        };
        let (orig, cnt, b_start, b_end) = file;
        let front = (from > 0).then(|| self.make_file_span(orig, from, Some(b_start), None));
        let back = (to < cnt).then(|| self.make_file_span(orig + to, cnt - to, None, Some(b_end)));
        match (front, back) {
            (Some(front), Some(back)) => {
                self.recent.clear();
                self.spans.splice(path, 1, [front, back]);
            }
            (Some(rest), None) | (None, Some(rest)) => {
                self.set_span(path, first, rest);
            }
            (None, None) => {}
        }
    }

    fn delete_range(&mut self, start: i32, end: i32) {
        if start < 1 || end < start || start > self.total_lines() {
            return;
        }
        let end = end.min(self.total_lines());
        let (Some((first, from)), Some((last, to))) = (self.locate(start), self.locate(end)) else {
            return;
        };
        let len = |path| self.spans.get(path).map_or(0, LineSpan::len);
        let (first_len, last_len) = (len(&first), len(&last));
        let (from, to) = (from as u32, to as u32 + 1);
        if first == last && to - from < first_len {
            self.delete_in_span(&first, start - from as i32, from, to);
            self.recent
                .resized(start - from as i32, from as i32 - to as i32);
        } else {
            self.recent.clear();
            self.release_pages(&first, start - from as i32, start..=end);
            // Shortening the two outer spans keeps their places.
            if from > 0 {
                self.delete_in_span(&first, start - from as i32, from, first_len);
            }
            if to < last_len {
                self.delete_in_span(&last, end + 1 - to as i32, 0, to);
            }
            let from = if from > 0 { first.behind() } else { first };
            let to = if to < last_len { last } else { last.behind() };
            self.spans.remove(&from, Some(&to));
        }
        self.marked.shift_delete(start, end);
        if self.total_lines() == 0 {
            self.recent.clear();
            let page = OwnedPage::from_single_line(&[0]);
            self.spans = SumTree::new(vec![new_page_span(&mut self.pages, page)]);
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
            && let Some((at, index)) = self.cached(orig_line)
        {
            let slot = &self.cache[at];
            let slot_start = *self.checkpoints.get(slot.first_block as usize)?;
            return Some(slot_start + u64::from(slot.lines[index].0));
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

    /// Streams lines `start..=end` (1-based) to `write_all` using 1 MiB `pread` -> write chunks
    /// for unmodified `LineSpan::File` runs and buffered writes for CoW `OwnedPage` runs.
    /// Honors `<C-c>` (`got_int`) per 1 MiB chunk.
    fn stream_write_range(
        &self,
        start: i32,
        end: i32,
        want_dos: bool,
        omit_last_eol: bool,
        mut write_all: impl FnMut(&[u8]) -> Result<(), ()>,
    ) -> Option<Result<u64, ()>> {
        if self.is_dos != want_dos || start < 1 || end < start || end > self.total_lines() {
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
        let mut max_file_end: u64 = 0;

        let req_start = (start - 1) as u32;
        let req_end = end as u32; // exclusive 0-based
        let (first, skipped) = self
            .spans
            .find(|total| total.lines.into(), req_start.into())?;
        let mut cur_line = req_start - skipped as u32;
        let mut plan: Vec<WritePiece<'_>> = Vec::new();
        let mut planned: u64 = 0;

        for sp in self.spans.iter_from(first) {
            let sp_len = sp.len();
            let sp_end = cur_line + sp_len;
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
                        planned += b_end - b_start;
                        plan.push(WritePiece::FileBytes {
                            byte_start: b_start,
                            byte_end: b_end,
                        });
                    }
                }
                &LineSpan::Owned { page, .. } => {
                    let page = self.pages.get(page);
                    planned += page.byte_len() + page.len() as u64;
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

        // Phase 2: Stream all pieces through one buffer via `write_all`.
        let mut out = OutBuffer {
            write_all: &mut write_all,
            buf: vec![0u8; planned.clamp(1, SCAN_CHUNK_BYTES as u64) as usize],
            len: 0,
            written: 0,
        };
        let eol_bytes: &[u8] = if want_dos { b"\r\n" } else { b"\n" };

        for piece in plan {
            match piece {
                WritePiece::FileBytes {
                    mut byte_start,
                    byte_end,
                } => {
                    while byte_start < byte_end {
                        let Ok(room) = out.room() else {
                            return Some(Err(()));
                        };
                        let to_read = ((byte_end - byte_start) as usize).min(room.len());
                        match read_at_exact_or_eof(&self.file, &mut room[..to_read], byte_start) {
                            None | Some(0) => return Some(Err(())),
                            Some(got) => {
                                out.len += got;
                                byte_start += got as u64;
                            }
                        }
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
                        let raw = page.text_of(lo + idx);
                        let has_nl = memchr::memchr(b'\n', raw).is_some();
                        if out.put(raw, has_nl).is_err()
                            || !(omit_final_eol && idx == last_idx)
                                && out.put(eol_bytes, false).is_err()
                        {
                            return Some(Err(()));
                        }
                    }
                }
            }
        }

        Some(out.flush().map(|()| out.written))
    }

    /// Reads the byte ranges that could not be read when their spans were made.
    fn resolve_unknown_spans(&mut self) {
        while self.spans.total().unknown > 0 {
            let Some((path, _)) = self.spans.find(|total| total.unknown.into(), 0) else {
                return;
            };
            let Some(&LineSpan::File {
                orig_start, count, ..
            }) = self.spans.get(&path)
            else {
                return;
            };
            let span = self.make_file_span(orig_start, count, None, None);
            if span.total().unknown > 0 {
                return;
            }
            self.spans.update(&path, |old| *old = span);
        }
    }

    /// Implements `find_line_or_offset` semantics for `LargeFileStore`:
    /// - When `n > 0`: returns 0-based byte offset of 1-based line `n` (or `-1` if out of range).
    /// - When `n == 0`: searches by 0-based byte offset `*off`, returns 1-based line number (or `-1`)
    ///   and writes the 0-based byte offset within that line to `*off`.
    fn find_offset(&mut self, n: i32, off: Option<&mut i32>, dos: i32, no_eol_last: bool) -> i32 {
        if n < 0 || n > self.total_lines() + 1 {
            return -1;
        }
        self.resolve_unknown_spans();
        let eol = 1 + i64::from(dos);
        let file_eol = 1 + i64::from(self.is_dos);
        if n > 0 {
            let size = self.bytes_before_line(n as u32 - 1, eol, file_eol);
            let missing = if no_eol_last && n > self.total_lines() {
                eol
            } else {
                0
            };
            return size.map_or(-1, |size| (size - missing) as i32);
        }
        let offset = off.as_deref().copied().map_or(0, i64::from);
        if offset <= 0 {
            return 1;
        }
        match self.line_at_byte(offset, eol, file_eol) {
            Some((line, in_line)) => {
                if let Some(off) = off {
                    *off = in_line as i32;
                }
                line as i32 + 1
            }
            None => -1,
        }
    }

    /// The bytes in front of 0-based `line`, which may be the one behind the last.
    fn bytes_before_line(&self, line: u32, eol: i64, file_eol: i64) -> Option<i64> {
        let total = self.spans.total();
        if line >= total.lines {
            return (total.unknown == 0).then(|| total.byte_size(eol, file_eol));
        }
        if line == 0 {
            return Some(0);
        }
        let (path, lines) = self.locate(line as i32 + 1)?;
        let before = self.spans.total_before(&path);
        if before.unknown > 0 {
            return None;
        }
        let size = before.byte_size(eol, file_eol);
        let lines = lines as u32;
        if lines == 0 {
            return Some(size);
        }
        Some(match self.spans.get(&path)? {
            LineSpan::File {
                orig_start,
                byte_start,
                ..
            } => {
                let end = self.orig_line_byte_offset(orig_start + lines)?;
                let bytes = end.checked_sub(*byte_start)? as i64;
                size + bytes + i64::from(lines) * (eol - file_eol)
            }
            &LineSpan::Owned { page, .. } => self
                .pages
                .get(page)
                .lines
                .iter()
                .take(lines as usize)
                .fold(size, |size, &(_, len)| size + i64::from(len) + eol - 1),
        })
    }

    /// The 0-based line that holds the byte at `offset`, and where in the line it is.
    fn line_at_byte(&self, offset: i64, eol: i64, file_eol: i64) -> Option<(u32, i64)> {
        let (path, mut rest) = self
            .spans
            .find(|total| total.byte_size(eol, file_eol), offset)?;
        let before = self.spans.total_before(&path);
        if before.unknown > 0 {
            return None;
        }
        let mut line = before.lines;
        match *self.spans.get(&path)? {
            LineSpan::Owned { page, .. } => {
                for &(_, len) in &self.pages.get(page).lines {
                    let len = i64::from(len) + eol - 1;
                    if rest < len {
                        return Some((line, rest));
                    }
                    rest -= len;
                    line += 1;
                }
                None
            }
            LineSpan::File {
                orig_start,
                count,
                byte_start,
                ..
            } => {
                // The last block that starts at or before the byte.
                let size_before = |orig: u32, start: u64| {
                    start as i64 - byte_start as i64
                        + i64::from(orig - orig_start) * (eol - file_eol)
                };
                let first_block = orig_start / BLOCK_LINES;
                let last_block = (orig_start + count - 1) / BLOCK_LINES;
                let blocks = self
                    .checkpoints
                    .get(first_block as usize + 1..=last_block as usize)?;
                let (mut low, mut high) = (0, blocks.len());
                while low < high {
                    let middle = low + (high - low) / 2;
                    let orig = (first_block + 1 + middle as u32) * BLOCK_LINES;
                    if size_before(orig, blocks[middle]) <= rest {
                        low = middle + 1;
                    } else {
                        high = middle;
                    }
                }
                let block = first_block + low as u32;
                let from = (block * BLOCK_LINES).max(orig_start);
                let to = ((block + 1) * BLOCK_LINES).min(orig_start + count);
                let start = self.orig_line_byte_offset(from)?;
                let end = self.orig_line_byte_offset(to)?;
                let mut text = vec![0u8; end.checked_sub(start)? as usize];
                if read_at_exact_or_eof(&self.file, &mut text, start)? < text.len() {
                    return None;
                }
                rest -= size_before(from, start);
                line += from - orig_start;
                let mut line_start = 0;
                for newline in memchr::memchr_iter(b'\n', &text) {
                    let len = (newline + 1 - line_start) as i64 + eol - file_eol;
                    if rest < len {
                        return Some((line, rest));
                    }
                    rest -= len;
                    line += 1;
                    line_start = newline + 1;
                }
                None
            }
        }
    }

    /// Builds a read-only search snapshot over 1-based `[start_lnum..=end_lnum]` suitable
    /// for multi-threaded `pread` + SIMD scanning in `parallel_search`.
    fn build_search_snapshot(
        &self,
        start_lnum: i32,
        end_lnum: i32,
    ) -> Option<LargeFileSearchSnapshot> {
        let hi_limit = end_lnum.min(self.total_lines());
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
        let (first, skipped) = self
            .spans
            .find(|total| total.lines.into(), req_start.into())?;
        let mut cur_line = req_start - skipped as u32;

        // Target ~4096 lines (~300-512 KiB) per FileChunk, aligned to `BLOCK_LINES` checkpoints.
        const CHUNK_LINES: u32 = BLOCK_LINES * 64;

        for sp in self.spans.iter_from(first) {
            let sp_len = sp.len();
            let sp_end = cur_line + sp_len;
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
                &LineSpan::Owned { page, .. } => {
                    let page = self.pages.get(page);
                    let cloned = if sub_lo == 0 && sub_hi as usize == page.len() {
                        page.to_copy()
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
        page: PageCopy,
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
/// Caller must invoke on the main editor thread with live `buf` after flushing any dirty line.
pub fn search_snapshot(
    buf: *mut c_void,
    start_lnum: i32,
    end_lnum: i32,
) -> Option<LargeFileSearchSnapshot> {
    if !has_active() {
        return None;
    }
    let buffer = LiveBuffer::find(buf)?;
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

/// The page with line `lnum` of a buffer with a `LargeFileStore`, and where the line is in it, with its
/// NUL. A line that is out of range or cannot be read is an empty one.
#[inline]
pub fn get_line(buf: LiveBuffer<'_>, lnum: i32) -> Option<(Page, Range<usize>)> {
    if !has_active() {
        return None;
    }
    let fnum = buf.number();
    STORES.with_borrow_mut(|reg| {
        let s = reg.get_mut(buf.as_ptr() as usize, fnum)?;
        Some(
            s.get_line(lnum)
                .unwrap_or_else(|| (Page::new(vec![0]), 0..1)),
        )
    })
}

/// All bytes of a line that stands at `start` in `data` with `len` bytes, its NUL included.
fn stored_bytes(data: &[u8], start: u32, len: u32) -> &[u8] {
    let start = start as usize;
    &data[start..start + (len as usize).saturating_sub(1)]
}

/// Iterates `count` consecutive 1-based lines starting at `start_lnum` from `buf`'s
/// `LargeFileStore` under a single `STORES` borrow (`WS-R1` batch `nvim_buf_get_lines`).
/// Gives `cb` the offset and the text of each line. False when `buf` is no large file.
///
/// A dirty line has to be flushed before.
pub fn for_each_line_range(
    buffer: LiveBuffer<'_>,
    start_lnum: i32,
    count: usize,
    mut cb: impl FnMut(usize, &[u8]),
) -> bool {
    if !has_active() {
        return false;
    }
    let fnum = buffer.number();
    STORES.with_borrow_mut(|reg| {
        let Some(s) = reg.get_mut(buffer.as_ptr() as usize, fnum) else {
            return false;
        };
        let mut emitted = 0usize;
        if count == 0 {
            return true;
        }
        let Some((first, mut off)) = s.locate(start_lnum) else {
            for i in 0..count {
                cb(i, &s.line_text(start_lnum + i as i32));
            }
            return true;
        };
        let mut next = Some(first);
        while emitted < count
            && let Some(path) = next
            && let Some(span) = s.spans.get(&path)
        {
            let take = (span.len() as usize - off).min(count - emitted);
            match span {
                &LineSpan::Owned { page, .. } => {
                    let page = s.pages.get(page);
                    for &(st, ln) in &page.lines[off..off + take] {
                        cb(emitted, stored_bytes(&page.data, st, ln));
                        emitted += 1;
                    }
                }
                LineSpan::File { orig_start, .. } => {
                    let mut orig_cur = *orig_start + off as u32;
                    let mut rem = take;
                    // Bulk sequential read fast path: stream large contiguous `File` runs
                    // in 256 KiB `pread` chunks without thrashing the 64-line LRU cache.
                    if rem >= (BLOCK_LINES * BLOCKS_AHEAD) as usize * 4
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
                            let Some(got) =
                                read_at_exact_or_eof(&s.file, &mut buf[..to_read], file_off)
                            else {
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
                                    cb(emitted, &chunk[pos..end]);
                                } else {
                                    carry.extend_from_slice(&chunk[pos..nl]);
                                    if s.is_dos && carry.last() == Some(&b'\r') {
                                        carry.pop();
                                    }
                                    cb(emitted, &carry);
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
                                cb(emitted, b"");
                                emitted += 1;
                                rem -= 1;
                            }
                        }
                    }
                    while rem > 0 {
                        let Some((at, index)) = s.load(orig_cur) else {
                            cb(emitted, b"");
                            emitted += 1;
                            orig_cur += 1;
                            rem -= 1;
                            continue;
                        };
                        let slot = &s.cache[at];
                        let here = (slot.lines.len() - index).min(rem);
                        for &(st, ln) in &slot.lines[index..index + here] {
                            cb(emitted, stored_bytes(&slot.data, st, ln));
                            emitted += 1;
                        }
                        orig_cur += here as u32;
                        rem -= here;
                    }
                }
            }
            off = 0;
            next = s.spans.next(&path);
        }
        while emitted < count {
            cb(emitted, b"");
            emitted += 1;
        }
        true
    })
}

impl FileLines for LargeFileStore {
    fn load(&mut self, loader: &mut Loader) {
        let start = self.checkpoints.first().copied().unwrap_or(0);
        let end = self.checkpoints.last().copied().unwrap_or(start);
        let mut chunk = vec![0; SCAN_CHUNK_BYTES];
        let (mut at, mut line_start) = (start, start);
        let mut cr_before = false;
        while at < end {
            let want = (end - at).min(SCAN_CHUNK_BYTES as u64) as usize;
            let got = read_at_exact_or_eof(&self.file, &mut chunk[..want], at).unwrap_or(0);
            if got == 0 {
                self.read_failed = true;
                return;
            }
            for nl in memchr::memchr_iter(b'\n', &chunk[..got]) {
                let cr = match nl {
                    0 => cr_before,
                    _ => chunk[nl - 1] == b'\r',
                };
                let next = at + nl as u64 + 1;
                loader.add((next - line_start) as u32 - u32::from(self.is_dos && cr));
                line_start = next;
            }
            cr_before = chunk[got - 1] == b'\r';
            at += got as u64;
        }
    }

    fn sizes(&mut self, first: u32, count: u32) -> Vec<u32> {
        let mut size = |line| {
            let (at, index) = LargeFileStore::load(self, line)?;
            Some(self.cache[at].lines[index].1)
        };
        (first..first + count)
            .map(|line| size(line).unwrap_or(1))
            .collect()
    }
}

/// Replaces 1-based line `lnum` in `buf`'s `LargeFileStore`. Returns the old text if nvim would
/// have to move the line to another place in its memline; only looked at with `watched`.
/// Otherwise `counted` says which counts of deleted text begin to leave replacements open with this
/// one, or is `None` if deleted text is not counted now.
pub(crate) fn replace_line(
    store: StoreKey,
    lnum: i32,
    bytes_with_nul: &[u8],
    watched: bool,
    counted: Option<[bool; 2]>,
) -> Option<Vec<u8>> {
    with_store(store, |s| {
        let (line, size) = (lnum as u32, bytes_with_nul.len() as u32);
        let edit = Edit::Replace {
            line,
            size,
            counted: counted.is_some(),
        };
        let old = if watched {
            let moved = s.with_layout(|layout, file| layout.apply(edit, file));
            moved.then(|| s.line_text(lnum))
        } else {
            s.layout.leave_open(counted.unwrap_or_default());
            s.log_edit(edit);
            None
        };
        s.replace_line(lnum, bytes_with_nul);
        old
    })?
}

/// Inserts the lines `range` of `lines` after line `after_lnum` (`0` = before line 1) in `buf`'s
/// `LargeFileStore`. Returns how many.
pub(crate) fn insert_lines(
    buf: LiveBuffer<'_>,
    after_lnum: i32,
    lines: &(impl TerminatedLines + ?Sized),
    range: Range<usize>,
) -> i32 {
    with_store(StoreKey::of(buf), |s| {
        if range.len() == 1 {
            let mut built = LineBuffer::new();
            let line = lines.terminated(range.start, &mut built);
            let (after, size) = (after_lnum as u32, line.len() as u32);
            s.log_edit(Edit::Insert { after, size });
            s.insert_line(after_lnum, line);
            return 1;
        }
        // The layout only reads the file, so it may learn of a line before the spans have it.
        s.with_layout(|layout, s| {
            let mut too_many_wait = false;
            let count = s.insert_lines(
                after_lnum,
                NewLines {
                    lines,
                    range,
                    built: LineBuffer::new(),
                    after: after_lnum as u32,
                    layout,
                    too_many_wait: &mut too_many_wait,
                },
            );
            if too_many_wait {
                layout.apply_waiting(s);
            }
            count
        })
    })
    .unwrap_or(0)
}

/// Deletes 1-based inclusive range `start..=end` from `buf`'s `LargeFileStore`.
pub fn delete_range(buf: LiveBuffer<'_>, start: i32, end: i32) -> bool {
    with_store(StoreKey::of(buf), |s| {
        let (first, count) = (start as u32, (end - start + 1) as u32);
        s.log_edit(Edit::Delete { first, count });
        s.delete_range(start, end);
    })
    .is_some()
}

/// Deletes line `lnum` (1-based) from `buf`'s `LargeFileStore` and gives its text with a NUL behind
/// it, which `built` holds: nothing may be allocated for the editor while the store is in use.
pub fn take_line<'b>(
    buf: LiveBuffer<'_>,
    lnum: i32,
    built: &'b mut LineBuffer,
) -> Option<&'b [u8]> {
    with_store(StoreKey::of(buf), |s| {
        let text = built.terminate(s.line_bytes(lnum));
        s.log_edit(Edit::Delete {
            first: lnum as u32,
            count: 1,
        });
        s.delete_range(lnum, lnum);
        text
    })
}

/// The replacements that the count of deleted `text` has left open: nobody knows yet whether nvim
/// would have counted the old line once more. Only for a count that has left some open.
pub fn uncounted(buf: LiveBuffer<'_>, text: DeletedText) -> Replacements {
    with_store(StoreKey::of(buf), |s| s.layout.uncounted(text)).unwrap_or_default()
}

/// What nvim would have counted once more for these replacements. May read the whole file.
pub fn old_sizes(buf: LiveBuffer<'_>, of: Replacements) -> usize {
    if of.is_empty() {
        return 0;
    }
    with_store(StoreKey::of(buf), |s| {
        s.with_layout(|layout, file| layout.old_sizes(of, file))
    })
    .unwrap_or(0)
}

/// Names the store of a buffer without holding on to the buffer.
#[derive(Clone, Copy)]
pub(crate) struct StoreKey {
    address: usize,
    fnum: i32,
}

impl StoreKey {
    pub(crate) fn of(buf: LiveBuffer<'_>) -> Self {
        Self {
            address: buf.as_ptr() as usize,
            fnum: buf.number(),
        }
    }
}

/// Runs `edit` with the store, if there is one.
#[inline]
fn with_store<R>(store: StoreKey, edit: impl FnOnce(&mut LargeFileStore) -> R) -> Option<R> {
    if !has_active() {
        return None;
    }
    STORES.with_borrow_mut(|reg| reg.get_mut(store.address, store.fnum).map(edit))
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

/// Implements `find_line_or_offset` for a `LargeFileStore`-backed buffer.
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
    STORES.with_borrow_mut(|reg| {
        let s = reg.get_mut(buf.as_ptr() as usize, fnum)?;
        Some(s.find_offset(n, off, dos, no_eol_last))
    })
}

/// Streams lines `start..=end` (1-based) of a `LargeFileStore`-backed buffer directly to
/// `write_all` using 1 MiB `pread` -> write chunks for unmodified `LineSpan::File` runs.
pub fn stream_write_to(
    buffer: LiveBuffer<'_>,
    start: i32,
    end: i32,
    want_dos: bool,
    omit_last_eol: bool,
    write_all: impl FnMut(&[u8]) -> Result<(), ()>,
) -> Option<Result<u64, ()>> {
    if !has_active() {
        return None;
    }
    let fnum = buffer.number();
    STORES.with_borrow(|reg| {
        let s = reg.get(buffer.as_ptr() as usize, fnum)?;
        s.stream_write_range(start, end, want_dos, omit_last_eol, write_all)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn store(text: &[u8]) -> (File, LargeFileStore) {
        let dir = PrivateDir::create_in(&std::env::temp_dir()).expect("private directory");
        let path = dir.0.join("source");
        std::fs::write(&path, text).expect("write the source");
        let source = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .expect("open the source");
        let idx = index_fd_streaming(&source, 0, text.len() as u64, text.contains(&b'\r'), true)
            .expect("index the source");
        (source, LargeFileStore::from_indexed(1, idx))
    }

    fn insert(s: &mut LargeFileStore, after: usize, lines: &[&[u8]]) -> i32 {
        let new = NewLines {
            lines,
            range: 0..lines.len(),
            built: LineBuffer::new(),
            after: after as u32,
            layout: &mut BlockLayout::default(),
            too_many_wait: &mut false,
        };
        s.insert_lines(after as i32, new)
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
        let mut out = File::open("/dev/null").expect("open the null device");
        assert_eq!(
            s.stream_write_range(1, 1000, false, false, |chunk| out
                .write_all(chunk)
                .map_err(|_| ())),
            Some(Err(()))
        );
    }

    /// Every operation of the store against a plain list of lines.
    fn random_edits_match_a_list(eol: &str) {
        let mut seed = 5u32;
        let mut random = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % below.max(1)
        };
        let mut model: Vec<Vec<u8>> = (0..20_000)
            .map(|i| format!("line {i} {}", "x".repeat(i % 90)).into_bytes())
            .collect();
        let mut text = Vec::new();
        for line in &model {
            text.extend_from_slice(line);
            text.extend_from_slice(eol.as_bytes());
        }
        let (_source, mut s) = store(&text);
        model.push(Vec::new());
        for round in 0..12_000 {
            let len = if random(200) == 0 {
                90_000
            } else {
                random(120)
            };
            let mut new = format!("edit {round} ").into_bytes();
            new.resize(new.len() + len, b'y');
            let with_nul = [&new[..], b"\0"].concat();
            // Scattered edits, and runs of edits next to each other.
            let at = if round % 100 < 40 {
                (round / 100 * 137 + round % 100) % model.len()
            } else {
                random(model.len())
            };
            match random(8) {
                0..=2 => {
                    s.replace_line(at as i32 + 1, &with_nul);
                    model[at] = new;
                }
                3 => {
                    s.insert_line(at as i32 + 1, &with_nul);
                    model.insert(at + 1, new);
                }
                4 => {
                    let count = random(if round % 20 == 0 { 1_500 } else { 4 });
                    let short: Vec<Vec<u8>> = (0..count)
                        .map(|i| format!("{round} {i}\0").into_bytes())
                        .collect();
                    let lines: Vec<&[u8]> = [&with_nul[..]]
                        .into_iter()
                        .chain(short.iter().map(Vec::as_slice))
                        .collect();
                    let after = at + usize::from(round % 3 != 0);
                    assert_eq!(insert(&mut s, after, &lines), lines.len() as i32);
                    let added = lines.iter().map(|line| line[..line.len() - 1].to_vec());
                    model.splice(after..after, added);
                }
                5 => {
                    let at = if at % 2 == 0 { 0 } else { model.len() };
                    s.insert_line(at as i32, &with_nul);
                    model.insert(at, new);
                }
                _ => {
                    let end =
                        (at + random(if round % 50 == 0 { 250 } else { 4 })).min(model.len() - 1);
                    s.delete_range(at as i32 + 1, end as i32 + 1);
                    model.drain(at..=end);
                    if model.is_empty() {
                        model.push(Vec::new());
                    }
                }
            }
            assert_eq!(s.total_lines() as usize, model.len());
            let probe = random(model.len());
            // The lines around the change too: their spans are remembered.
            for probe in (at.saturating_sub(2)..(at + 3).min(model.len())).chain([probe]) {
                assert_eq!(
                    line(&mut s, probe as i32 + 1),
                    model[probe],
                    "round {round}"
                );
            }
            if round % 60 == 0 {
                for dos in [0, 1] {
                    let size = |line: &Vec<u8>| line.len() as i32 + 1 + dos;
                    let before: i32 = model[..probe].iter().map(size).sum();
                    assert_eq!(s.find_offset(probe as i32 + 1, None, dos, false), before);
                    let inside = random(size(&model[probe]) as usize) as i32;
                    let mut offset = before + inside;
                    let found = s.find_offset(0, Some(&mut offset), dos, false);
                    if before + inside > 0 {
                        assert_eq!((found, offset), (probe as i32 + 1, inside));
                    }
                }
            }
        }
        for (i, expected) in model.iter().enumerate() {
            assert_eq!(&line(&mut s, i as i32 + 1), expected);
        }
        let spans = s.spans.iter_from(s.spans.first());
        let page_spans = spans.filter(|span| matches!(span, LineSpan::Owned { .. }));
        assert_eq!(s.pages.in_use(), page_spans.count());
    }

    #[test]
    fn random_edits_of_unix_text_match_a_list() {
        random_edits_match_a_list("\n");
    }

    #[test]
    fn random_edits_of_dos_text_match_a_list() {
        random_edits_match_a_list("\r\n");
    }
}
