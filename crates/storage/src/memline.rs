//! Cached lines and block-tree traversal compose the Rust memfile controller directly.
use crate::chunk_index::{CHUNK_HALF, CHUNK_MAX, ChunkIndex, Extent, Located};
use crate::large_file::{self, Replacements, StoreKey};
use crate::memfile::{Block, BlockId, BlockNr, Dirty, MemFile, SwapError};
use crate::upcalls::{
    reovim_upcall_l2_ml_error, reovim_upcall_l2_ml_open_buffer, reovim_upcall_l3_utf_head_off,
    reovim_upcall_l3_utfc_ptr2len,
};
use reovim_base::{
    Position,
    allocation::{int_length, reovim_xfree, reovim_xmalloc, reovim_xmemdupz, reovim_xrealloc},
    deleted_text::{DeletedBytes, DeletedCounts, DeletedText},
    garray::string_len,
    text::FileFormat,
    text_unicode::utflen_slice,
    typed_refs::{
        BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, buf, buffer_file_format,
    },
};

use core::{
    ffi::{CStr, c_void},
    mem,
    ops::Range,
    ptr,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
mod lines;
pub use lines::{CacheFlags, Lines};
pub(crate) mod text_blocks;

static LOWEST_MARKED: AtomicI32 = AtomicI32::new(0);
static RECURSIVE: AtomicI32 = AtomicI32::new(0);
static QUESTIONS: [u8; 4] = *b"???\0";
static FLUSHING: AtomicBool = AtomicBool::new(false);
const MARK: u32 = 1 << 31;
pub const MASK: u32 = !MARK;
pub const DATA: u16 = 0x6461;
pub const POINTER: u16 = 0x7074;
// `buf_T` field offsets (buffer_defs.h).
pub const B_FLUSH_COUNT: usize = 12744;

static EDIT_GENERATION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

#[inline]
pub fn edit_generation() -> u64 {
    EDIT_GENERATION.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
fn bump_edit_generation() {
    EDIT_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}
pub const B_P_FIXEOL: usize = 10384;
pub const B_P_BIN: usize = 10136;
pub const B_P_EOL: usize = 10380;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stack {
    pub number: i64,
    pub low: i32,
    pub high: i32,
    pub index: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub number: i64,
    pub count: i32,
    pub old_line: i32,
    pub pages: i32,
}
#[repr(C)]
pub struct PointerBlock {
    pub id: u16,
    pub count: u16,
    pub maximum: u16,
    pub entries: [Entry; 0],
}
#[repr(C)]
pub struct DataBlock {
    pub id: u16,
    pub free: u32,
    pub start: u32,
    pub end: u32,
    pub count: i64,
    pub indices: [u32; 0],
}
pub(crate) const DATA_HEADER_BYTES: usize = mem::offset_of!(DataBlock, indices);
pub(crate) const POINTER_HEADER_BYTES: usize = mem::offset_of!(PointerBlock, entries);
const ENTRY_BYTES: usize = mem::size_of::<Entry>();
/// `offsetof(buf_T, b_ml)`.
pub const LINES_OFFSET: usize = 8;
const BUF_LINES_STRUCT: FieldOffset<BufferTag, Lines> = FieldOffset::new(LINES_OFFSET);
/// `offsetof(buf_T, b_prev_line_count)`.
pub const PREVIOUS_LINES: usize = 12648;

/// Returns a borrowed live mutable view of the current buffer when non-null.
#[inline]
pub(crate) fn current_live_mut<'a>() -> Option<LiveBufferMut<'a>> {
    reovim_base::live_state::current_buffer_mut()
}

/// Borrows the embedded [`Lines`] controller inside a live mutable buffer.
#[inline]
pub fn lines_mut<'a>(buf: &'a mut LiveBufferMut<'_>) -> &'a mut Lines {
    // SAFETY: `LiveBufferMut` guarantees `buf` is live for `'a` and `LINES_OFFSET` matches `buf_T.b_ml`.
    unsafe { &mut *buf.field_ptr(BUF_LINES_STRUCT) }
}

const BUF_FILE: FieldOffset<BufferTag, Option<Box<MemFile>>> =
    FieldOffset::new(crate::memfile::BUFFER_MEMFILE);

/// The memfile of a loaded buffer. Nothing that runs editor code or uses the editor's allocator may
/// be called while it is borrowed.
#[inline]
pub fn buffer_file<'a>(buf: &'a LiveBuffer<'_>) -> Option<&'a MemFile> {
    // SAFETY: the buffer is live and `b_ml.ml_mfp` is at this offset, as `Lines::file`.
    unsafe { &*buf.field_ptr(BUF_FILE) }.as_deref()
}

#[inline]
fn is_large_file(buf: &LiveBufferMut<'_>) -> bool {
    crate::large_file::is_active(buf.as_ref())
}

#[inline]
fn ml_error(kind: i32, buf: &LiveBufferMut<'_>, arg: i64) {
    // SAFETY: `LiveBufferMut` guarantees `buf.as_ptr()` is a live `buf_T*` for error reporting.
    unsafe { reovim_upcall_l2_ml_error(kind, buf.as_ptr(), arg) }
}

#[inline]
pub(crate) fn sha256_update(ctx: &mut reovim_base::sha256::Context, bytes: &[u8]) {
    // SAFETY: `ctx` is uniquely borrowed and `bytes` is readable for `bytes.len()` bytes.
    unsafe { reovim_base::sha256::reovim_sha256_update(ctx, bytes.as_ptr(), bytes.len()) }
}

#[inline]
/// A new line in the allocator of the line cache: the `parts` one behind the other, then a NUL.
fn new_line(parts: &[&[u8]]) -> *mut u8 {
    let len = parts.iter().map(|part| part.len()).sum::<usize>();
    // SAFETY: `reovim_xmalloc` returns `len + 1` writable bytes, and the parts together have `len`.
    unsafe {
        let line = reovim_xmalloc(len + 1).cast::<u8>();
        let mut end = line;
        for part in parts {
            ptr::copy_nonoverlapping(part.as_ptr(), end, part.len());
            end = end.add(part.len());
        }
        *end = 0;
        line
    }
}

/// The part of `range` that a line of `len` bytes has.
fn range_in(len: usize, range: Range<usize>) -> Range<usize> {
    let end = range.end.min(len);
    range.start.min(end)..end
}

/// Puts `with` in place of the bytes `range` of the line of `len` bytes at the start of `line`,
/// which has room for the result and its NUL. The bytes in front of `range` stay where they are.
fn splice_in_place(line: &mut [u8], len: usize, range: Range<usize>, with: &[u8]) {
    let end = range.start + with.len();
    if end != range.end {
        line.copy_within(range.end..=len, end);
    }
    line[range.start..end].copy_from_slice(with);
}

/// An owned copy of the cached line.
fn dup_cached(buf: &mut LiveBufferMut<'_>) -> *mut u8 {
    // The allocator may release the blocks of `buf`, so its lines must not be borrowed meanwhile.
    let text: *const [u8] = lines_mut(buf).cached_text();
    // SAFETY: the cached line is an allocation or in the locked block; the allocator frees neither.
    new_line(&[unsafe { &*text }])
}

#[inline]
fn free_raw_bytes(ptr: *mut u8) {
    if !ptr.is_null() {
        // SAFETY: Caller transfers ownership of a heap-allocated `xmalloc`/`xmemdup` line buffer.
        unsafe { reovim_xfree(ptr.cast()) };
    }
}

/// Reads the `N` bytes at `at` of a header.
#[inline(always)]
fn field<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes[at..][..N].try_into().unwrap()
}

/// The header of a data block, laid out in the swap file as [`DataBlock`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataHeader {
    pub id: u16,
    pub free: u32,
    pub start: u32,
    pub end: u32,
    pub count: i64,
}

impl DataHeader {
    /// Whatever the block says about itself; `None` if it is too short for a header.
    #[inline]
    pub fn read(block: &[u8]) -> Option<Self> {
        let bytes = block.first_chunk::<DATA_HEADER_BYTES>()?;
        Some(Self {
            id: u16::from_ne_bytes(field(bytes, mem::offset_of!(DataBlock, id))),
            free: u32::from_ne_bytes(field(bytes, mem::offset_of!(DataBlock, free))),
            start: u32::from_ne_bytes(field(bytes, mem::offset_of!(DataBlock, start))),
            end: u32::from_ne_bytes(field(bytes, mem::offset_of!(DataBlock, end))),
            count: i64::from_ne_bytes(field(bytes, mem::offset_of!(DataBlock, count))),
        })
    }

    /// Writes the fields and leaves the padding between them.
    ///
    /// # Panics
    /// If the block is too short for a header.
    #[inline]
    pub fn write(self, block: &mut [u8]) {
        let mut put = |at: usize, value: &[u8]| block[at..][..value.len()].copy_from_slice(value);
        put(mem::offset_of!(DataBlock, id), &self.id.to_ne_bytes());
        put(mem::offset_of!(DataBlock, free), &self.free.to_ne_bytes());
        put(mem::offset_of!(DataBlock, start), &self.start.to_ne_bytes());
        put(mem::offset_of!(DataBlock, end), &self.end.to_ne_bytes());
        put(mem::offset_of!(DataBlock, count), &self.count.to_ne_bytes());
    }
}

/// The header of a pointer block, laid out in the swap file as [`PointerBlock`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerHeader {
    pub id: u16,
    pub count: u16,
    pub maximum: u16,
}

impl PointerHeader {
    /// Whatever the block says about itself; `None` if it is too short for a header.
    #[inline]
    pub fn read(block: &[u8]) -> Option<Self> {
        let bytes = block.first_chunk::<POINTER_HEADER_BYTES>()?;
        Some(Self {
            id: u16::from_ne_bytes(field(bytes, mem::offset_of!(PointerBlock, id))),
            count: u16::from_ne_bytes(field(bytes, mem::offset_of!(PointerBlock, count))),
            maximum: u16::from_ne_bytes(field(bytes, mem::offset_of!(PointerBlock, maximum))),
        })
    }

    /// Writes the fields and leaves the padding behind them.
    ///
    /// # Panics
    /// If the block is too short for a header.
    #[inline]
    pub fn write(self, block: &mut [u8]) {
        let mut put =
            |at: usize, value: u16| block[at..][..2].copy_from_slice(&value.to_ne_bytes());
        put(mem::offset_of!(PointerBlock, id), self.id);
        put(mem::offset_of!(PointerBlock, count), self.count);
        put(mem::offset_of!(PointerBlock, maximum), self.maximum);
    }
}

impl Entry {
    /// `count` alone.
    #[inline]
    fn line_count(bytes: &[u8; ENTRY_BYTES]) -> i32 {
        i32::from_ne_bytes(field(bytes, mem::offset_of!(Entry, count)))
    }

    #[inline]
    pub fn read(bytes: &[u8; ENTRY_BYTES]) -> Self {
        Self {
            number: i64::from_ne_bytes(field(bytes, mem::offset_of!(Entry, number))),
            count: i32::from_ne_bytes(field(bytes, mem::offset_of!(Entry, count))),
            old_line: i32::from_ne_bytes(field(bytes, mem::offset_of!(Entry, old_line))),
            pages: i32::from_ne_bytes(field(bytes, mem::offset_of!(Entry, pages))),
        }
    }

    /// Writes the fields and leaves the padding behind them.
    #[inline]
    pub fn write(self, bytes: &mut [u8; ENTRY_BYTES]) {
        let mut put = |at: usize, value: &[u8]| bytes[at..][..value.len()].copy_from_slice(value);
        put(mem::offset_of!(Entry, number), &self.number.to_ne_bytes());
        put(mem::offset_of!(Entry, count), &self.count.to_ne_bytes());
        put(
            mem::offset_of!(Entry, old_line),
            &self.old_line.to_ne_bytes(),
        );
        put(mem::offset_of!(Entry, pages), &self.pages.to_ne_bytes());
    }
}

/// A data block: its header and the bytes behind it up to its end. Offsets of lines count from
/// the start of the block.
pub struct LockedDataBlock<'a> {
    number: i64,
    pages: i32,
    header: &'a mut [u8; DATA_HEADER_BYTES],
    body: &'a mut [u8],
}

impl<'a> LockedDataBlock<'a> {
    /// `None` if the block is not a data block or does not hold what its header says.
    #[inline]
    pub fn new(block: &'a mut Block) -> Option<Self> {
        let (number, pages) = (block.number().0, block.pages() as i32);
        let data = block.data_mut();
        let header = DataHeader::read(data)?;
        if header.id != DATA {
            return None;
        }
        let (header, body) = data
            .get_mut(..header.end as usize)?
            .split_first_chunk_mut()?;
        Some(Self {
            number,
            pages,
            header,
            body,
        })
    }

    #[inline]
    fn addr_range(&self) -> (usize, usize) {
        let start = self.header.as_ptr() as usize;
        (start, start + self.end() as usize)
    }

    #[inline]
    fn end(&self) -> u32 {
        (DATA_HEADER_BYTES + self.body.len()) as u32
    }

    #[inline]
    fn free(&self) -> u32 {
        u32::from_ne_bytes(field(self.header, mem::offset_of!(DataBlock, free)))
    }

    #[inline]
    fn set_free(&mut self, free: u32) {
        self.header[mem::offset_of!(DataBlock, free)..][..4].copy_from_slice(&free.to_ne_bytes());
    }

    #[inline]
    fn start(&self) -> u32 {
        u32::from_ne_bytes(field(self.header, mem::offset_of!(DataBlock, start)))
    }

    #[inline]
    fn set_start(&mut self, start: u32) {
        self.header[mem::offset_of!(DataBlock, start)..][..4].copy_from_slice(&start.to_ne_bytes());
    }

    #[inline]
    fn stored_count(&self) -> i64 {
        i64::from_ne_bytes(field(self.header, mem::offset_of!(DataBlock, count)))
    }

    #[inline]
    fn set_count(&mut self, count: i64) {
        self.header[mem::offset_of!(DataBlock, count)..][..8].copy_from_slice(&count.to_ne_bytes());
    }

    /// Number of lines.
    #[inline]
    pub fn count(&self) -> usize {
        self.stored_count().max(0) as usize
    }

    #[inline]
    fn index(&self, i: usize) -> u32 {
        let off = i * 4;
        u32::from_ne_bytes(self.body[off..off + 4].try_into().unwrap())
    }

    #[inline]
    fn set_index(&mut self, i: usize, val: u32) {
        let off = i * 4;
        self.body[off..off + 4].copy_from_slice(&val.to_ne_bytes());
    }

    #[inline]
    fn indices_chunks_mut(&mut self, count: usize) -> &mut [[u8; 4]] {
        self.body[..count * 4].as_chunks_mut::<4>().0
    }

    #[inline]
    fn line_end(&self, i: usize) -> usize {
        if i == 0 {
            self.end() as usize
        } else {
            (self.index(i - 1) & MASK) as usize
        }
    }

    #[inline]
    fn line_span(&self, i: usize) -> (usize, usize) {
        let start = (self.index(i) & MASK) as usize;
        let end = self.line_end(i);
        (start, end - start)
    }

    /// Line `i` of the block with its NUL.
    #[inline]
    pub fn line_bytes(&self, i: usize) -> &[u8] {
        let (start, len) = self.line_span(i);
        let rel = start - DATA_HEADER_BYTES;
        &self.body[rel..rel + len]
    }

    #[inline]
    fn line_mut_ptr(&mut self, start_in_d: usize) -> *mut u8 {
        let rel = start_in_d - DATA_HEADER_BYTES;
        self.body[rel..].as_mut_ptr()
    }

    #[inline]
    fn range_bytes(&self, start_index: usize, end_index: usize) -> i32 {
        self.line_end(start_index) as i32 - (self.index(end_index) & MASK) as i32
    }

    #[inline]
    fn is_marked(&self, i: usize) -> bool {
        self.index(i) & MARK != 0
    }

    #[inline]
    fn set_mark(&mut self, i: usize) {
        let v = self.index(i) | MARK;
        self.set_index(i, v);
    }

    #[inline]
    fn pop_first_marked(&mut self, count: usize, start_index: usize) -> Option<usize> {
        if start_index >= count {
            return None;
        }
        for (offset, slot) in self.indices_chunks_mut(count)[start_index..]
            .iter_mut()
            .enumerate()
        {
            let v = u32::from_ne_bytes(*slot);
            if v & MARK != 0 {
                *slot = (v & MASK).to_ne_bytes();
                return Some(start_index + offset);
            }
        }
        None
    }

    #[inline]
    fn clear_marked(&mut self, count: usize, start_index: usize) -> bool {
        if start_index >= count {
            return false;
        }
        let mut cleared = false;
        for slot in &mut self.indices_chunks_mut(count)[start_index..] {
            let v = u32::from_ne_bytes(*slot);
            if v & MARK != 0 {
                *slot = (v & MASK).to_ne_bytes();
                cleared = true;
            }
        }
        cleared
    }

    fn find_offset_in_block(
        &self,
        count: usize,
        start_index: usize,
        offset: i64,
        dos: i64,
    ) -> (usize, i64, bool) {
        let mut breaks = 0;
        for i in start_index..count {
            if offset < breaks + i64::from(self.range_bytes(start_index, i)) + dos {
                return (i, breaks, false);
            }
            breaks += dos;
        }
        (count - 1, breaks, true)
    }

    /// Replaces line `index` in place if `self.free() >= extra`.
    fn replace_in_place(
        &mut self,
        count: usize,
        index: usize,
        new_bytes: &[u8],
        write_nul_byte: bool,
    ) -> Option<(usize, i32)> {
        let len_with_nul = new_bytes.len() + usize::from(write_nul_byte);
        let (start, old_len) = self.line_span(index);
        if len_with_nul > old_len + self.free() as usize {
            return None;
        }
        let extra = len_with_nul as i32 - old_len as i32;
        if extra != 0 && index + 1 < count {
            let src_rel = self.start() as usize - DATA_HEADER_BYTES;
            let end_rel = start - DATA_HEADER_BYTES;
            let dst_rel = (src_rel as isize - extra as isize) as usize;
            self.body.copy_within(src_rel..end_rel, dst_rel);
            for slot in &mut self.indices_chunks_mut(count)[index + 1..] {
                let v = u32::from_ne_bytes(*slot).wrapping_sub(extra as u32);
                *slot = v.to_ne_bytes();
            }
        }
        let updated_idx = self.index(index).wrapping_sub(extra as u32);
        self.set_index(index, updated_idx);
        self.set_free(self.free().wrapping_sub(extra as u32));
        self.set_start(self.start().wrapping_sub(extra as u32));
        let new_start = (start as isize - extra as isize) as usize;
        let write_rel = new_start - DATA_HEADER_BYTES;
        self.body[write_rel..write_rel + new_bytes.len()].copy_from_slice(new_bytes);
        if write_nul_byte {
            self.body[write_rel + new_bytes.len()] = 0;
        }
        Some((new_start, extra))
    }

    /// Inserts `text` (including its NUL terminator) after slot `index` (`-1` means prepend).
    fn insert_line_at(&mut self, count: i32, index: i32, text: &[u8], mark: bool) {
        let len = text.len();
        let len_u32 = len as u32;
        let needed = len_u32 + 4;
        self.set_start(self.start().wrapping_sub(len_u32));
        self.set_free(self.free().wrapping_sub(needed));
        self.set_count(self.stored_count() + 1);
        let slot = (index + 1) as usize;
        let write_start = if count > index + 1 {
            let offset = if index < 0 {
                self.end() as usize
            } else {
                (self.index(index as usize) & MASK) as usize
            };
            let old_start_rel = self.start() as usize + len - DATA_HEADER_BYTES;
            let dst_rel = self.start() as usize - DATA_HEADER_BYTES;
            let end_rel = offset - DATA_HEADER_BYTES;
            self.body.copy_within(old_start_rel..end_rel, dst_rel);
            let chunks = self.indices_chunks_mut(count as usize + 1);
            chunks.copy_within(slot..count as usize, slot + 1);
            for chunk in &mut chunks[slot + 1..] {
                *chunk = u32::from_ne_bytes(*chunk)
                    .wrapping_sub(len_u32)
                    .to_ne_bytes();
            }
            (offset - len) as u32
        } else {
            self.start()
        };
        let write_rel = write_start as usize - DATA_HEADER_BYTES;
        self.body[write_rel..write_rel + len].copy_from_slice(text);
        self.set_index(
            slot,
            if mark {
                write_start | MARK
            } else {
                write_start
            },
        );
    }

    fn prepend_raw_line(&mut self, text: &[u8], mark: bool) {
        let len = text.len() as u32;
        self.set_start(self.start().wrapping_sub(len));
        self.set_free(self.free().wrapping_sub(len + 4));
        let s = self.start();
        self.set_index(0, if mark { s | MARK } else { s });
        let rel = s as usize - DATA_HEADER_BYTES;
        self.body[rel..rel + text.len()].copy_from_slice(text);
    }

    fn append_raw_line(&mut self, slot: usize, text: &[u8], mark: bool) {
        let len = text.len() as u32;
        self.set_start(self.start().wrapping_sub(len));
        self.set_free(self.free().wrapping_sub(len + 4));
        let s = self.start();
        self.set_index(slot, if mark { s | MARK } else { s });
        let rel = s as usize - DATA_HEADER_BYTES;
        self.body[rel..rel + text.len()].copy_from_slice(text);
    }

    fn delete_range_at(&mut self, blk_count: usize, index: usize, k: usize, total_bytes: u32) {
        let text_start = self.start() as usize;
        let lo_start = (self.index(index + k - 1) & MASK) as usize;
        let src_rel = text_start - DATA_HEADER_BYTES;
        let end_rel = lo_start - DATA_HEADER_BYTES;
        let dst_rel = text_start + total_bytes as usize - DATA_HEADER_BYTES;
        if end_rel > src_rel {
            self.body.copy_within(src_rel..end_rel, dst_rel);
        }
        let slots = self.indices_chunks_mut(blk_count);
        slots.copy_within(index + k.., index);
        for slot in &mut slots[index..blk_count - k] {
            *slot = u32::from_ne_bytes(*slot)
                .wrapping_add(total_bytes)
                .to_ne_bytes();
        }
        self.set_free(self.free().wrapping_add(total_bytes + 4 * k as u32));
        self.set_start(self.start().wrapping_add(total_bytes));
        self.set_count(self.stored_count() - k as i64);
    }
}

/// A pointer block: its header and room for the entries it can have.
pub struct LockedPointerBlock<'a> {
    number: i64,
    count: usize,
    header: &'a mut [u8; POINTER_HEADER_BYTES],
    entries: &'a mut [[u8; ENTRY_BYTES]],
}

impl<'a> LockedPointerBlock<'a> {
    /// `None` if the block is not a pointer block or does not hold what its header says.
    #[inline]
    pub fn new(block: &'a mut Block) -> Option<Self> {
        let number = block.number().0;
        let data = block.data_mut();
        let PointerHeader { id, count, maximum } = PointerHeader::read(data)?;
        if id != POINTER || count > maximum {
            return None;
        }
        let (header, entries) = data.split_first_chunk_mut()?;
        let entries = entries.as_chunks_mut().0.get_mut(..usize::from(maximum))?;
        Some(Self {
            number,
            count: usize::from(count),
            header,
            entries,
        })
    }

    #[inline]
    fn set_count(&mut self, count: usize) {
        self.count = count;
        self.header[mem::offset_of!(PointerBlock, count)..][..2]
            .copy_from_slice(&(count as u16).to_ne_bytes());
    }

    #[inline]
    fn has_room(&self) -> bool {
        self.count < self.entries.len()
    }

    /// The entries in use, as they are in the block.
    #[inline]
    fn active(&self) -> &[[u8; ENTRY_BYTES]] {
        &self.entries[..self.count]
    }

    /// The entries in use.
    #[inline]
    pub fn active_entries(&self) -> impl Iterator<Item = Entry> {
        self.active().iter().map(Entry::read)
    }

    /// Changes entry `index`, which must be in use.
    #[inline]
    pub fn update_active(&mut self, index: usize, change: impl FnOnce(&mut Entry)) {
        assert!(index < self.count);
        self.update(index, change);
    }

    #[inline]
    fn update(&mut self, index: usize, change: impl FnOnce(&mut Entry)) {
        let bytes = &mut self.entries[index];
        let mut entry = Entry::read(bytes);
        change(&mut entry);
        entry.write(bytes);
    }

    /// Makes entry `index` point to the `lines` lines below `child`; `old_line` 0 keeps the old
    /// line number that the entry has.
    fn point_to(&mut self, index: usize, child: Child, old_line: i32) {
        self.update(index, |entry| {
            entry.number = child.number;
            entry.count = child.lines;
            entry.pages = child.pages;
            if old_line != 0 {
                entry.old_line = old_line;
            }
        });
    }
}

/// A block and how many lines are in it or below it.
#[derive(Clone, Copy)]
struct Child {
    number: i64,
    lines: i32,
    pages: i32,
}

enum TreeBlock<'a> {
    Data,
    Pointer(LockedPointerBlock<'a>),
}

impl<'a> TreeBlock<'a> {
    /// `None` if the block is neither a data nor a pointer block, or does not hold what its header
    /// says.
    #[inline]
    fn new(block: &'a mut Block) -> Option<Self> {
        if DataHeader::read(block.data())?.id == DATA {
            LockedDataBlock::new(block).map(|_| Self::Data)
        } else {
            LockedPointerBlock::new(block).map(Self::Pointer)
        }
    }
}

/// Why there is no block for a line.
enum Lost {
    /// A block that the tree names does not exist.
    NoBlock,
    Unreadable(SwapError),
    /// The tree is wrong: the number of the message for [`ml_error`] and the value in it.
    Broken {
        message: i32,
        value: i64,
    },
}

impl Lost {
    #[cold]
    #[inline(never)]
    fn report(&self, buf: &mut LiveBufferMut<'_>) {
        match self {
            Self::NoBlock => {}
            Self::Unreadable(error) => error.report(),
            Self::Broken { message, value } => ml_error(*message, buf, *value),
        }
    }
}

/// Size of a new data block.
#[derive(Clone, Copy, Debug)]
pub enum NewDataSize {
    Pages(i64),
    MinBytes(i64),
}

impl Lines {
    #[inline]
    fn free_cached_text(&mut self) {
        free_raw_bytes(self.text);
        self.text = ptr::null_mut();
    }

    /// The cache takes the new text of line `n` over, which it owns when `owned`. Every way to
    /// replace a line ends here: a buffer whose line was replaced has a line, also when the old
    /// and the new text are both empty, so the empty flag goes with the old cache flags.
    fn take_replaced_line(&mut self, n: i32, text: *mut u8, len_with_nul: i32, owned: bool) {
        self.text = text;
        self.text_length = len_with_nul;
        self.number = n;
        self.holds_line();
        self.clear_cache(CacheFlags::OWNED);
        if owned {
            self.set_cache(CacheFlags::LINE_DIRTY);
        }
    }

    /// Puts `with` in place of the bytes `range` of the cached line `n`, which the cache owns
    /// afterwards. `range` is cut to the line.
    ///
    /// Bound: a line the cache owns already copies `with` and the text behind `range`, and the
    /// whole line only when it outgrows the size class of its allocation. A line that is still in
    /// its block, or a line `n` that does not exist (`???`), is copied once, up to a NUL
    /// ([`line_text`]).
    fn splice_cached(&mut self, n: i32, range: Range<usize>, with: &[u8]) {
        let exists = n <= self.count() && self.file.is_some();
        let owned = exists && self.number == n && self.cache_is(CacheFlags::OWNED);
        let old = match (exists, owned) {
            (false, _) => b"???",
            (true, false) => line_text(self.cached_text()),
            (true, true) => self.cached_text(),
        };
        let len = old.len();
        let range = range_in(len, range);
        let new_len = len - range.len() + with.len();
        if !owned {
            let text = new_line(&[&old[..range.start], with, &old[range.end..]]);
            if self.cache_is(CacheFlags::OWNED) {
                self.free_cached_text();
            }
            self.take_replaced_line(n, text, int_length(new_len + 1), true);
            return;
        }
        if new_len > len {
            // SAFETY: The cache owns `text`, so it is an allocation of its own with `len + 1` bytes
            // in use. It gets `new_len + 1` bytes, and those that are new are set.
            unsafe {
                self.text = reovim_xrealloc(self.text.cast(), new_len + 1).cast();
                self.text.add(len + 1).write_bytes(0, new_len - len);
            }
        }
        // SAFETY: The allocation holds the longer of the old and the new line with its NUL, and
        // `self` is borrowed for as long as the slice is.
        let line = unsafe { core::slice::from_raw_parts_mut(self.text, len.max(new_len) + 1) };
        splice_in_place(line, len, range, with);
        self.take_replaced_line(n, self.text, int_length(new_len + 1), true);
    }

    /// Whether the cache owns the text at `address`: an edited line, freed when it leaves the cache.
    fn owns_text_at(&self, address: usize) -> bool {
        let start = self.text as usize;
        self.cache_is(CacheFlags::OWNED)
            && (start..start + self.text_length.max(0) as usize).contains(&address)
    }

    /// Borrows the valid cached bytes of `self.text`.
    fn cached_bytes(&self) -> &[u8] {
        if self.text.is_null() {
            return &[];
        }
        // SAFETY: When `self.text` is non-null inside an open `Lines` cache, it points to a
        // NUL-terminated line buffer of at least `self.text_length` bytes when `text_length > 0`.
        unsafe {
            if self.text_length > 0 {
                core::slice::from_raw_parts(self.text, self.text_length as usize)
            } else {
                CStr::from_ptr(self.text.cast()).to_bytes_with_nul()
            }
        }
    }

    /// The cached line with the NUL that ends it; an empty line is that NUL alone. The length is
    /// known, so this does not read the text.
    fn cached_line(&self) -> &[u8] {
        match self.cached_bytes() {
            [] | [0, ..] => b"\0",
            line => line,
        }
    }

    /// The text to use for line `n` after it was read: when there is no such line, the text that nvim
    /// has for it.
    fn line_after_read(&self, n: i32) -> &[u8] {
        if self.file.is_none() {
            b"\0"
        } else if n > self.count() {
            b"???\0"
        } else {
            self.cached_line()
        }
    }

    /// [`Self::cached_line`] without its NUL.
    fn cached_text(&self) -> &[u8] {
        let line = self.cached_line();
        &line[..line.len() - 1]
    }

    /// Data block `id` of the file, which must be locked.
    #[inline]
    pub fn data_block(&mut self, id: BlockId) -> Option<LockedDataBlock<'_>> {
        LockedDataBlock::new(self.file.as_deref_mut()?.block_mut(id))
    }

    /// Pointer block `id` of the file, which must be locked.
    #[inline]
    pub fn pointer_block(&mut self, id: BlockId) -> Option<LockedPointerBlock<'_>> {
        LockedPointerBlock::new(self.file.as_deref_mut()?.block_mut(id))
    }

    fn data_blocks(&mut self, ids: [BlockId; 2]) -> Option<[LockedDataBlock<'_>; 2]> {
        let [left, right] = self.file.as_deref_mut()?.blocks_mut(ids);
        Some([LockedDataBlock::new(left)?, LockedDataBlock::new(right)?])
    }

    fn pointer_blocks(&mut self, ids: [BlockId; 2]) -> Option<[LockedPointerBlock<'_>; 2]> {
        let [left, right] = self.file.as_deref_mut()?.blocks_mut(ids);
        Some([
            LockedPointerBlock::new(left)?,
            LockedPointerBlock::new(right)?,
        ])
    }

    /// The locked block if line `n` is in it; the block then gets `added` lines more.
    #[inline]
    fn locked_block_of(&mut self, n: i32, added: i32) -> Option<BlockId> {
        let id = self.locked?;
        if n < self.low || n > self.high {
            return None;
        }
        self.added += added;
        self.high += added;
        Some(id)
    }

    /// Goes down the tree to the data block of line `n` and locks it. The way starts at the lowest
    /// block of the last way that has the line, or at the root. `added` lines more are counted in
    /// every entry on the way, which then starts at the root.
    ///
    /// Each pointer block on the way costs one look at the block table, one check of its header and
    /// one pass over its entries. When this fails, `top` tells how many entries were changed.
    #[inline(never)]
    fn lock_block_of(&mut self, n: i32, added: i32) -> Result<BlockId, Lost> {
        let count = self.count();
        let file = self.file.as_deref_mut().ok_or(Lost::NoBlock)?;
        let stack: &mut Vec<Stack> = self.stack.get_or_insert_default();
        let mut step = Stack {
            number: 1,
            low: 1,
            high: count,
            index: 0,
        };
        let level = (added == 0).then(|| find_stack_level(&stack[..self.top], n));
        self.top = 0;
        if let Some(level) = level.flatten() {
            step = stack[level];
            self.top = level;
        }
        let mut pages = 1;
        loop {
            let (id, block) = file
                .fetch(BlockNr(step.number), pages)
                .map_err(Lost::Unreadable)?
                .ok_or(Lost::NoBlock)?;
            step.high += added;
            let mut node = match TreeBlock::new(block) {
                Some(TreeBlock::Pointer(node)) => node,
                Some(TreeBlock::Data) => {
                    block.lock();
                    self.locked = Some(id);
                    self.low = step.low;
                    self.high = step.high;
                    self.added = 0;
                    self.clear_cache(CacheFlags::BLOCK_CHANGED);
                    return Ok(id);
                }
                None => {
                    return Err(Lost::Broken {
                        message: 2,
                        value: 0,
                    });
                }
            };
            let Some((index, low, high)) = find_pointer_entry(node.active(), step.low, n) else {
                return Err(if n > count {
                    Lost::Broken {
                        message: 3,
                        value: i64::from(n - count),
                    }
                } else {
                    Lost::Broken {
                        message: 4,
                        value: step.number,
                    }
                });
            };
            let entry = Entry::read(&node.entries[index]);
            if added != 0 {
                node.update(index, |entry| entry.count += added);
                block.mark_dirty();
                file.note_change();
            }
            let mut child = entry.number;
            if child < 0 {
                child = file.translate_delete(BlockNr(child)).0;
                if child != entry.number {
                    let block = file.block_mut(id);
                    if let Some(mut node) = LockedPointerBlock::new(block) {
                        node.update(index, |entry| entry.number = child);
                    }
                    block.mark_dirty();
                    file.note_change();
                }
            }
            step.index = index as i32;
            match stack.get_mut(self.top) {
                Some(place) => *place = step,
                None => stack.push(step),
            }
            self.top += 1;
            step = Stack {
                number: child,
                low,
                high,
                index: 0,
            };
            pages = entry.pages as u32;
        }
    }

    /// Counts `added` lines more in every entry that the stack names.
    fn count_on_stack(&mut self, added: i32) -> Result<(), Lost> {
        let file = self.file.as_deref_mut().ok_or(Lost::NoBlock)?;
        let stack = self
            .stack
            .as_deref_mut()
            .map_or(&mut [][..], Vec::as_mut_slice);
        for step in stack[..self.top].iter_mut().rev() {
            let (_, block) = file
                .fetch(BlockNr(step.number), 1)
                .map_err(Lost::Unreadable)?
                .ok_or(Lost::NoBlock)?;
            let mut node = LockedPointerBlock::new(block).ok_or(Lost::Broken {
                message: 5,
                value: 0,
            })?;
            node.update_active(step.index as usize, |entry| entry.count += added);
            block.mark_dirty();
            file.note_change();
            step.high += added;
        }
        Ok(())
    }

    /// Writes the changed line in the cache over its line in the locked block `id`. Returns how many
    /// bytes longer it is than the old one, or `None` if the block has no room for that.
    fn store_cached_line(&mut self, id: BlockId) -> Option<i32> {
        let mut file = self.file.take()?;
        let block = file.block_mut(id);
        // The caller of `ml_replace` can give a line of this very block, whose bytes will move.
        let in_block = block
            .data()
            .as_ptr_range()
            .contains(&self.text.cast_const());
        let copy = in_block.then(|| self.cached_bytes().to_vec());
        let stored = LockedDataBlock::new(block).and_then(|mut block| {
            let count = (self.high - self.low + 1) as usize;
            let index = (self.number - self.low) as usize;
            let text = copy.as_deref().unwrap_or_else(|| self.cached_bytes());
            block.replace_in_place(count, index, text, false)
        });
        self.file = Some(file);
        let (_, extra) = stored?;
        self.set_cache(CacheFlags::BLOCK_CHANGED);
        Some(extra)
    }

    fn stack_allocated_mut(&mut self) -> &mut [Stack] {
        self.stack.as_deref_mut().map_or(&mut [], Vec::as_mut_slice)
    }

    fn stack_slice_mut(&mut self) -> &mut [Stack] {
        let top = self.top;
        &mut self.stack_allocated_mut()[..top]
    }

    /// Stops keeping the byte offsets of the lines.
    fn drop_chunks(&mut self) {
        self.chunks = None;
        self.chunk_count = -1;
    }
}

/// Locks block `number` of the memfile. A swap file that cannot be read is reported.
#[inline]
pub fn get_block(buf: &mut LiveBufferMut<'_>, number: i64, pages: u32) -> Option<BlockId> {
    let result = lines_mut(buf)
        .file
        .as_deref_mut()?
        .get(BlockNr(number), pages);
    result.unwrap_or_else(|error| {
        error.report();
        None
    })
}

/// Unlocks block `id`, or reports that it was not locked.
#[inline]
pub fn put_block(buf: &mut LiveBufferMut<'_>, id: BlockId, dirty: bool, infile: bool) {
    let result = lines_mut(buf)
        .file
        .as_deref_mut()
        .map_or(Ok(()), |file| file.put(id, dirty, infile));
    if let Err(error) = result {
        error.report();
    }
}

#[inline]
fn free_block(buf: &mut LiveBufferMut<'_>, id: BlockId) {
    if let Some(file) = &mut lines_mut(buf).file {
        file.free(id);
    }
}

/// A new locked data block without lines.
pub fn new_data_block(file: &mut MemFile, negative: bool, size: NewDataSize) -> BlockId {
    let page = i64::from(file.page_size());
    let pages = match size {
        NewDataSize::Pages(pages) => {
            assert!(pages >= 0);
            pages
        }
        NewDataSize::MinBytes(needed) => (needed + DATA_HEADER_BYTES as i64 + page - 1) / page,
    };
    let end = (pages as u32).wrapping_mul(file.page_size());
    let id = file.new_block(negative, pages as u32);
    DataHeader {
        id: DATA,
        free: datablock_initial_free(end),
        start: end,
        end,
        count: 0,
    }
    .write(file.block_mut(id).data_mut());
    id
}

/// A new locked pointer block of one page without entries.
pub fn new_pointer_block(file: &mut MemFile) -> BlockId {
    let maximum = pointer_block_max_entries(file.page_size());
    let id = file.new_block(false, 1);
    PointerHeader {
        id: POINTER,
        count: 0,
        maximum,
    }
    .write(file.block_mut(id).data_mut());
    id
}

/// Which of the first blocks of a new memfile did not get its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstBlock {
    Header,
    Pointer,
    Data,
}

/// Adds the pointer block and the data block of a buffer with one empty line behind block 0. The
/// data block stays locked.
pub fn add_first_blocks(file: &mut MemFile) -> Result<(), FirstBlock> {
    let pointer = new_pointer_block(file);
    if file.block(pointer).number() != BlockNr(1) {
        return Err(FirstBlock::Pointer);
    }
    let mut block = LockedPointerBlock::new(file.block_mut(pointer)).ok_or(FirstBlock::Pointer)?;
    block.set_count(1);
    let child = Child {
        number: 2,
        lines: 1,
        pages: 1,
    };
    block.point_to(0, child, 1);
    // It was locked by `new_pointer_block`.
    let _ = file.put(pointer, true, false);
    let data = new_data_block(file, false, NewDataSize::Pages(1));
    if file.block(data).number() != BlockNr(2) {
        return Err(FirstBlock::Data);
    }
    let mut block = LockedDataBlock::new(file.block_mut(data)).ok_or(FirstBlock::Data)?;
    block.append_raw_line(0, b"\0", false);
    block.set_count(1);
    Ok(())
}

/// Ends the time in which the changes of `buf` are not written to its swap file.
pub fn allow_sync(buf: &mut LiveBufferMut<'_>) {
    if let Some(file) = &mut lines_mut(buf).file
        && file.dirty() == Dirty::NoSync
    {
        file.set_dirty(Dirty::Yes);
    }
}

/// Takes the memfile out of `buf` and frees what else its memline holds.
pub fn take_memfile(buf: &mut LiveBufferMut<'_>) -> Option<Box<MemFile>> {
    let l = lines_mut(buf);
    let file = l.file.take()?;
    l.locked = None;
    if l.number != 0 && l.cache_is(CacheFlags::OWNED) {
        l.free_cached_text();
    }
    l.stack = None;
    l.chunks = None;
    Some(file)
}
#[inline(always)]
pub fn recursive() -> i32 {
    RECURSIVE.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn add_recursive(delta: i32) {
    RECURSIVE.fetch_add(delta, Ordering::Relaxed);
}
#[inline(always)]
pub fn questions() -> *mut u8 {
    QUESTIONS.as_ptr().cast_mut()
}
#[inline(always)]
pub fn flushing() -> bool {
    FLUSHING.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_flushing(v: bool) {
    FLUSHING.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub fn lowest() -> i32 {
    LOWEST_MARKED.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_lowest(v: i32) {
    LOWEST_MARKED.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub const fn allocate_lines() -> bool {
    false
}
/// Encodes the low 32 bits of `n` as little-endian bytes for swap headers.
#[inline]
pub const fn long_to_le4(n: i64) -> [u8; 4] {
    (n as u32).to_le_bytes()
}

/// Decodes 4 little-endian bytes into an unsigned 32-bit value widened to `i64`.
#[inline]
pub const fn le4_to_long(bytes: [u8; 4]) -> i64 {
    u32::from_le_bytes(bytes) as i64
}

/// Validates the swap header discriminator bytes (`"b0"`).
#[inline]
pub fn zero_block_has_valid_id(z: &ZeroBlock) -> bool {
    z.id == *b"b0"
}

/// Validates that all fixed-width C string fields in `ZeroBlock` are NUL-terminated.
#[inline]
pub fn zero_block_has_valid_strings(z: &ZeroBlock) -> bool {
    z.version.contains(&0)
        && z.user.contains(&0)
        && z.hostname.contains(&0)
        && z.filename[..890].contains(&0)
}

/// Returns `1` if any magic sentinel in `ZeroBlock` mismatches, `0` if all match.
#[inline]
pub fn zero_block_magic_wrong(z: &ZeroBlock) -> i32 {
    i32::from(
        z.magic_long != 0x30313233
            || z.magic_int != 0x20212223
            || z.magic_short != 0x1213
            || z.magic_char != 0x55,
    )
}

/// Returns the byte length up to the first NUL byte in `bytes`, or `bytes.len()`.
#[inline]
pub(crate) fn bounded_cstr_len(bytes: &[u8]) -> usize {
    memchr::memchr(0, bytes).unwrap_or(bytes.len())
}

/// Returns the initial free byte count of a freshly allocated `DataBlock` of `block_bytes` bytes.
#[inline]
pub(crate) fn datablock_initial_free(block_bytes: u32) -> u32 {
    block_bytes.wrapping_sub(mem::offset_of!(DataBlock, indices) as u32)
}

/// Returns the maximum number of `Entry` records that fit in a `PointerBlock` of `page_size` bytes.
#[inline]
pub(crate) fn pointer_block_max_entries(page_size: u32) -> u16 {
    ((page_size as usize - mem::offset_of!(PointerBlock, entries)) / mem::size_of::<Entry>()) as u16
}

/// Returns the exclusive end byte offset of line slot `index` inside a `DataBlock`.
#[inline]
#[cfg(test)]
pub(crate) fn datablock_line_end(indices: &[u32], block_end: u32, index: usize) -> i32 {
    if index == 0 {
        block_end as i32
    } else {
        (indices[index - 1] & MASK) as i32
    }
}

/// Returns `(start_offset, len_with_nul)` for line slot `index` inside a `DataBlock`.
#[inline]
#[cfg(test)]
pub(crate) fn datablock_line_span(indices: &[u32], block_end: u32, index: usize) -> (i32, i32) {
    let start = (indices[index] & MASK) as i32;
    let end = datablock_line_end(indices, block_end, index);
    (start, end - start)
}

/// Returns the total byte span (including NUL terminators) for lines `start_index..=end_index`.
#[inline]
#[cfg(test)]
pub(crate) fn datablock_range_bytes(
    indices: &[u32],
    block_end: u32,
    start_index: usize,
    end_index: usize,
) -> i32 {
    datablock_line_end(indices, block_end, start_index) - (indices[end_index] & MASK) as i32
}

/// Subtracts `delta` (wrapping) from every offset slot in `indices`.
/// Finds and clears the first `MARK`-flagged slot in `indices[start_index..]`, returning its index.
#[inline]
#[cfg(test)]
pub(crate) fn datablock_pop_first_marked(indices: &mut [u32], start_index: usize) -> Option<usize> {
    for (offset, slot) in indices.get_mut(start_index..)?.iter_mut().enumerate() {
        if *slot & MARK != 0 {
            *slot &= MASK;
            return Some(start_index + offset);
        }
    }
    None
}

/// Clears all `MARK` bits in `indices[start_index..]`, returning whether any slot was marked.
#[inline]
#[cfg(test)]
pub(crate) fn datablock_clear_marked(indices: &mut [u32], start_index: usize) -> bool {
    let Some(tail) = indices.get_mut(start_index..) else {
        return false;
    };
    let mut cleared = false;
    for slot in tail {
        if *slot & MARK != 0 {
            *slot &= MASK;
            cleared = true;
        }
    }
    cleared
}

/// Finds the highest stack frame in `stack` whose `low..=high` range contains `line`.
#[inline]
pub(crate) fn find_stack_level(stack: &[Stack], line: i32) -> Option<usize> {
    stack
        .iter()
        .rposition(|frame| frame.low <= line && frame.high >= line)
}

/// Finds the child entry in a `PointerBlock` whose cumulative line range contains `line`.
/// Returns `Some((entry_index, child_low, child_high))`. Eight entries at a time are left behind by
/// their sum.
#[inline]
pub(crate) fn find_pointer_entry(
    entries: &[[u8; ENTRY_BYTES]],
    mut low: i32,
    line: i32,
) -> Option<(usize, i32, i32)> {
    let mut first = 0;
    for group in entries.as_chunks::<8>().0 {
        let lines: i32 = group.iter().map(Entry::line_count).sum();
        if low + lines > line {
            break;
        }
        low += lines;
        first += group.len();
    }
    for (index, entry) in (first..).zip(&entries[first..]) {
        let count = Entry::line_count(entry);
        low += count;
        if low > line {
            return Some((index, low - count, low - 1));
        }
    }
    None
}

pub unsafe fn lines(b: *mut c_void) -> *mut Lines {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { BufferRef::from_raw_unchecked(b).raw_field(LINES_OFFSET) }
}
fn error_line(buf: &mut LiveBufferMut<'_>, n: i32) -> *mut u8 {
    let l = lines_mut(buf);
    l.text_length = 4;
    l.number = n;
    questions()
}

/// Returns the NUL-terminated line `n` as a borrowed byte slice (without trailing NUL).
pub fn ml_get_line_bytes<'a>(buf: &'a mut LiveBufferMut<'_>, n: i32) -> &'a [u8] {
    let line = ml_get_line_with_nul(buf, n);
    &line[..line.len() - 1]
}

/// Line `n` with the NUL that ends it, for changes in place that keep its length. `None` when there
/// is no such line.
pub fn ml_line_mut<'a>(buf: &'a mut LiveBufferMut<'_>, n: i32) -> Option<&'a mut [u8]> {
    let text = ml_get_impl_live(buf, n, true);
    let l = lines_mut(buf);
    let held = l.file.is_some() && n <= l.count() && l.number == n.max(1) && l.text == text;
    let len = usize::try_from(l.text_length).ok()?;
    if !held || text.is_null() || len == 0 {
        return None;
    }
    // SAFETY: The cache holds line `n`, just made writable, in `text_length` bytes, and `buf` is
    // borrowed for as long as the slice is.
    Some(unsafe { core::slice::from_raw_parts_mut(text, len) })
}

/// The byte offset of the start of line `n`, as the splices of the line give it: 0 when the buffer
/// has no text to count.
pub fn ml_line_start(buf: &mut LiveBufferMut<'_>, n: i32) -> i32 {
    let offset = ml_find_offset_live(buf, n, None, true, 0);
    if offset < 0 && lines_mut(buf).chunks.is_none() {
        0
    } else {
        offset
    }
}

/// Line `n` with the NUL that ends it, for the character functions that stop at that NUL.
pub(crate) fn ml_get_line_with_nul<'a>(buf: &'a mut LiveBufferMut<'_>, n: i32) -> &'a [u8] {
    ml_get_impl_live(buf, n, false);
    ml_line_again(buf, n)
}

/// [`ml_get_line_with_nul`] for a line that was just read: when there is no such line, the error is
/// not given a second time.
pub(crate) fn ml_line_again<'a>(buf: &'a mut LiveBufferMut<'_>, n: i32) -> &'a [u8] {
    if lines_mut(buf).number != n {
        ml_get_impl_live(buf, n, false);
    }
    lines_mut(buf).line_after_read(n)
}

/// The number of bytes from the start of the character around byte `at` to that byte. `line` ends
/// with its NUL.
pub(crate) fn head_offset(line: &[u8], at: usize) -> i32 {
    let rest = &line[at..];
    assert_eq!(line.last(), Some(&0));
    // SAFETY: `rest` is a tail of `line`, which ends with its NUL.
    unsafe { reovim_upcall_l3_utf_head_off(line.as_ptr(), rest.as_ptr()) }
}

/// Duplicates line `n` as a newly allocated NUL-terminated C string.
pub(crate) fn ml_dup_line(buf: &mut LiveBufferMut<'_>, n: i32) -> *mut u8 {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_none() {
        return new_line(&[b""]);
    }
    if n > l.count() {
        return new_line(&[b"???"]);
    }
    dup_cached(buf)
}

fn ml_get_impl_live(buf: &mut LiveBufferMut<'_>, n: i32, change: bool) -> *mut u8 {
    let l = lines_mut(buf);
    // The existing cache is valid only after the original range/file checks.
    // Read hits perform no callback, flush, ownership change or retained lookup.
    if !change && read_cache_hit(l, n) {
        return l.text;
    }
    ml_get_impl_slow(buf, n, change)
}

/// Write access to the line cache in `buf`. Every reader of a line needs it, because a line that is
/// not cached replaces the one that is.
#[inline(always)]
fn cache_of(buf: LiveBuffer<'_>) -> LiveBufferMut<'_> {
    // SAFETY: `buf` is a live buffer, and only the editor thread uses the line cache. The readers
    // below lend a line for one closure, so none is borrowed here from an earlier read.
    unsafe { buf.raw().as_live_mut() }
}

/// The line cache of `buf`, to look for a line in it.
#[inline(always)]
fn cached_lines_of<'a>(buf: LiveBuffer<'a>) -> &'a Lines {
    // SAFETY: `buf` is live for `'a` and `b_ml` is at this offset. Only the readers below use this;
    // they lend the text for one closure and keep no reference to the cache over a change of it.
    unsafe { &*buf.field_ptr(BUF_LINES_STRUCT) }
}

/// Line `n` with the NUL that ends it. This is one call for every reader, so that only the closure of
/// the reader is inlined in the loop around it. A line in the cache needs no write access.
#[inline(never)]
fn read_line<'a>(buf: LiveBuffer<'a>, n: i32) -> &'a [u8] {
    let lines = cached_lines_of(buf);
    if read_cache_hit(lines, n) && lines.text_length > 0 {
        return lines.cached_line();
    }
    read_uncached_line(buf, n)
}

/// [`read_line`] for a line that is not in the cache. It is a function of its own so that the one
/// for a cached line needs no stack frame.
#[inline(never)]
fn read_uncached_line<'a>(buf: LiveBuffer<'a>, n: i32) -> &'a [u8] {
    fetch_line(buf, n);
    let lines = cached_lines_of(buf);
    if !read_cache_hit(lines, n) && lines.number != n {
        fetch_line(buf, n);
    }
    cached_lines_of(buf).line_after_read(n)
}

/// Puts line `n`, which is not in the cache, there. The address is that of its text, or of the text
/// for a line that does not exist.
fn fetch_line(buf: LiveBuffer<'_>, n: i32) -> *mut u8 {
    ml_get_impl_slow(&mut cache_of(buf), n, false)
}

/// Lends line `n` of `buf` to `f`, without the NUL that ends it. The line is valid until the next
/// read of the buffer, so `f` must copy it before it reads another line.
#[inline]
pub fn with_buf_line<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    with_buf_line_cstr(buf, n, |line| f(&line[..line.len() - 1]))
}

/// [`with_buf_line`] with the NUL that ends the line.
#[inline]
pub fn with_buf_line_cstr<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    f(read_line(buf, n))
}

/// The number of bytes of line `n`, without its NUL.
#[inline]
pub fn buf_line_len(buf: LiveBuffer<'_>, n: i32) -> i32 {
    with_buf_line(buf, n, |line| line.len() as i32)
}

/// The address of line `n`, for the callers that keep a position in the line over calls which can
/// read the buffer. It is valid until the next line is read; reading through it is unsafe. It is not
/// inlined: the drawing loops that call it once per line would keep their locals farther away.
#[inline(never)]
pub fn buf_line_ptr(buf: LiveBuffer<'_>, n: i32) -> *mut u8 {
    let lines = cached_lines_of(buf);
    if read_cache_hit(lines, n) {
        return lines.text;
    }
    fetch_line(buf, n)
}

/// Whether line `n` is in the cache, so that a read returns it as is.
#[inline(always)]
fn read_cache_hit(l: &Lines, n: i32) -> bool {
    l.file.is_some()
        && n <= l.count()
        && l.number == n.max(1)
        && (!allocate_lines() || l.cache_is(CacheFlags::OWNED))
}

#[inline(never)]
fn ml_get_impl_slow(buf: &mut LiveBufferMut<'_>, mut n: i32, change: bool) -> *mut u8 {
    {
        let l = lines_mut(buf);
        if l.file.is_none() {
            l.text_length = 1;
            return c"".as_ptr().cast_mut().cast();
        }
        if n > l.count() {
            if recursive() == 0 {
                add_recursive(1);
                ml_error(0, buf, i64::from(n));
                add_recursive(-1);
            }
            ml_flush_live(buf, false);
            return error_line(buf, n);
        }
    }
    n = n.max(1);
    if is_large_file(buf) {
        if lines_mut(buf).number != n {
            if lines_mut(buf).cache_is(CacheFlags::OWNED) {
                ml_flush_live(buf, false);
            }
            let Some((ptr, len_with_nul)) = crate::large_file::get_line(buf.as_ref(), n) else {
                return error_line(buf, n);
            };
            let l = lines_mut(buf);
            l.text = ptr;
            l.text_length = int_length(len_with_nul);
            l.number = n;
            l.byte_offset = 0;
            l.clear_cache(CacheFlags::OWNED);
        }
        if change {
            let need_dup = {
                let l = lines_mut(buf);
                !l.cache_is(CacheFlags::OWNED)
            };
            if need_dup {
                let duped = dup_cached(buf);
                lines_mut(buf).text = duped;
            }
            lines_mut(buf).set_cache(CacheFlags::OWNED | CacheFlags::BLOCK_CHANGED);
            ml_deleted_cached_line(buf);
        }
        return lines_mut(buf).text;
    }
    if lines_mut(buf).number != n {
        let next_byte_offset = {
            let l = lines_mut(buf);
            if !flushing()
                && l.number == n - 1
                && l.byte_offset > 0
                && l.chunks.is_some()
                && l.text_length > 0
            {
                l.byte_offset
                    .checked_add(l.text_length as usize)
                    .filter(|&off| off <= i32::MAX as usize)
                    .unwrap_or(0)
            } else {
                0
            }
        };
        ml_flush_live(buf, false);
        let Some(handle) = find_in_tree(buf, n, 0x13) else {
            if recursive() == 0 {
                add_recursive(1);
                ml_error(1, buf, i64::from(n));
                add_recursive(-1);
            }
            return error_line(buf, n);
        };
        let l = lines_mut(buf);
        let index = (n - l.low) as usize;
        let Some((text, length)) = l.data_block(handle).map(|mut db| {
            let (start, length) = db.line_span(index);
            (db.line_mut_ptr(start), length)
        }) else {
            return error_line(buf, n);
        };
        l.text = text;
        l.text_length = length as i32;
        l.number = n;
        l.byte_offset = if next_byte_offset > 0 && !flushing() && l.chunks.is_some() {
            next_byte_offset
        } else {
            0
        };
        l.clear_cache(CacheFlags::OWNED);
    }
    if change {
        let l = lines_mut(buf);
        l.set_cache(CacheFlags::BLOCK_CHANGED);
        if allocate_lines() && l.cache_is(CacheFlags::ALLOCATED) {
            l.set_cache(CacheFlags::LINE_DIRTY);
        }
        ml_deleted_cached_line(buf);
    }
    if allocate_lines() && !lines_mut(buf).cache_is(CacheFlags::OWNED) {
        let duped = dup_cached(buf);
        let l = lines_mut(buf);
        l.text = duped;
        l.set_cache(CacheFlags::ALLOCATED);
        if change {
            l.set_cache(CacheFlags::LINE_DIRTY);
        }
    }
    lines_mut(buf).text
}

fn ml_get_length_live(buf: &mut LiveBufferMut<'_>, n: i32) -> i32 {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_none() {
        return 0;
    }
    if n > l.count() {
        assert!(l.text_length > 0);
        return l.text_length - 1;
    }
    if l.cached_bytes().first() == Some(&0) {
        0
    } else {
        assert!(l.text_length > 0);
        l.text_length - 1
    }
}

/// The bytes of deleted lines since this count started, and the replaced lines that may add some.
/// Nothing is left open while somebody listens.
pub fn deleted_bytes(buf: LiveBuffer<'_>, text: DeletedText) -> (usize, Replacements) {
    let bytes = match buf.read(buf::DELETED).bytes(text) {
        DeletedBytes::Settled(bytes) => return (bytes, Replacements::default()),
        DeletedBytes::Open(bytes) => bytes,
    };
    let uncounted = large_file::uncounted(buf, text);
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) == 0 {
        return (bytes, uncounted);
    }
    let more_bytes = large_file::old_sizes(buf, uncounted);
    (bytes + more_bytes, Replacements::default())
}

fn ml_deleted_len_live(buf: &mut LiveBufferMut<'_>, text: &[u8]) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    let utf_sizes = buf
        .read(buf::DELETED)
        .utf_sizes_wanted()
        .then(|| utflen_slice(text));
    ml_add_deleted(buf, text.len(), utf_sizes);
}

/// Counts the cached line as deleted, before it is changed in place. An operator does this once per
/// changed character, so the line is neither copied nor searched for its end: the length is known.
fn ml_deleted_cached_line(buf: &mut LiveBufferMut<'_>) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    let need_utf_sizes = buf.read(buf::DELETED).utf_sizes_wanted();
    let text = lines_mut(buf).cached_text();
    let len = text.len();
    let utf_sizes = need_utf_sizes.then(|| utflen_slice(text));
    ml_add_deleted(buf, len, utf_sizes);
}

/// Adds one deleted line of `len` bytes, and its (codepoints, UTF-16 units) if they are counted.
fn ml_add_deleted(buf: &mut LiveBufferMut<'_>, len: usize, utf_sizes: Option<(usize, usize)>) {
    let utf_sizes = utf_sizes.map(|(points, units)| (points + 1, units + 1));
    buf.update(buf::DELETED, |deleted| deleted.add(len + 1, utf_sizes));
}

/// # Safety
/// b is live; input text is terminated and len follows Native's -1 or nonnegative prefix contract.
pub unsafe extern "C" fn reovim_ml_deleted_len(b: *mut c_void, text: *mut u8, len: isize) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    // SAFETY: Caller guarantees `b` is live and `text` obeys Native's `-1` or nonnegative length contract.
    let Some((mut buf, bytes)) = (unsafe {
        LiveBufferMut::from_raw(b).map(|buf| {
            let slice = if (0..=16).contains(&len) {
                let raw = core::slice::from_raw_parts(text, len as usize);
                &raw[..bounded_cstr_len(raw)]
            } else if len >= 0 {
                let bounded_len = reovim_base::libc_ext::strnlen(text.cast(), len as usize);
                core::slice::from_raw_parts(text, bounded_len)
            } else if len == -1 {
                CStr::from_ptr(text.cast()).to_bytes()
            } else {
                &[]
            };
            (buf, slice)
        })
    }) else {
        return;
    };
    ml_deleted_len_live(&mut buf, bytes);
}

/// The deleted bytes, codepoints and UTF-16 units since the last call.
pub fn ml_flush_deleted_live(buf: &mut LiveBufferMut<'_>) -> (usize, usize, usize) {
    let (bytes, _) = deleted_bytes(buf.as_ref(), DeletedText::Lines);
    buf.update(buf::DELETED, |deleted| {
        let (points, units) = deleted.utf_sizes();
        deleted.restart(DeletedText::Lines);
        (bytes, points, units)
    })
}

/// # Safety
/// Counter outputs are writable/disjoint and the buffer owns deleted-length counters.
pub unsafe extern "C" fn reovim_ml_flush_deleted(
    b: *mut c_void,
    points: *mut usize,
    units: *mut usize,
) -> usize {
    // SAFETY: Caller guarantees `b` is live and `points`/`units` are disjoint writable pointers.
    let Some((mut buf, out_points, out_units)) =
        (unsafe { LiveBufferMut::from_raw(b).map(|buf| (buf, &mut *points, &mut *units)) })
    else {
        return 0;
    };
    let (bytes, pts, unt) = ml_flush_deleted_live(&mut buf);
    *out_points = pts;
    *out_units = unt;
    bytes
}

/// Locks and returns the data block of line `n`, and unlocks the one that was locked. `action`:
/// 0x11 a line is deleted from the block, 0x12 one is added, 0x13 neither; without 0x10 a block
/// that is locked already is unlocked first, and 2 does only that.
pub fn ml_find_live(buf: &mut LiveBufferMut<'_>, n: i32, action: i32) -> Option<BlockId> {
    if is_large_file(buf) {
        return None;
    }
    find_in_tree(buf, n, action)
}

/// [`ml_find_live`] for a buffer whose lines are in blocks. A line of the locked block, the usual
/// case, is found here without a call.
#[inline]
fn find_in_tree(buf: &mut LiveBufferMut<'_>, n: i32, action: i32) -> Option<BlockId> {
    let added = match action {
        0x11 => -1,
        0x12 => 1,
        _ => 0,
    };
    if action & 0x10 != 0
        && let Some(id) = lines_mut(buf).locked_block_of(n, added)
    {
        return Some(id);
    }
    find_other_block(buf, n, action, added)
}

/// Unlocks the locked block and, unless `action` is 2, locks the one of line `n`.
#[inline(never)]
fn find_other_block(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    action: i32,
    added: i32,
) -> Option<BlockId> {
    if let Some(id) = lines_mut(buf).locked.take() {
        unlock_block(buf, id);
    }
    if action == 2 {
        return None;
    }
    match lines_mut(buf).lock_block_of(n, added) {
        Ok(id) => Some(id),
        Err(lost) => {
            lost.report(buf);
            if added != 0 {
                ml_lineadd_live(buf, -added);
            }
            lines_mut(buf).top = 0;
            None
        }
    }
}

/// Locks and returns the data block of line `n` as [`ml_find_live`] does, but says nothing when it
/// cannot be read or the tree is wrong.
fn find_block_quietly(buf: &mut LiveBufferMut<'_>, n: i32) -> Option<BlockId> {
    if let Some(id) = lines_mut(buf).locked_block_of(n, 0) {
        return Some(id);
    }
    if let Some(id) = lines_mut(buf).locked.take() {
        unlock_block(buf, id);
    }
    let l = lines_mut(buf);
    let found = l.lock_block_of(n, 0).ok();
    if found.is_none() {
        l.top = 0;
    }
    found
}

/// Unlocks the data block `id`, and counts the lines that it got while it was locked above it.
fn unlock_block(buf: &mut LiveBufferMut<'_>, id: BlockId) {
    let l = lines_mut(buf);
    let dirty = l.cache_is(CacheFlags::BLOCK_DIRTY);
    let positive = l.cache_is(CacheFlags::BLOCK_POSITIVE);
    let added = l.added;
    put_block(buf, id, dirty, positive);
    if added != 0 {
        ml_lineadd_live(buf, added);
    }
}

fn ml_lineadd_live(buf: &mut LiveBufferMut<'_>, count: i32) {
    if let Err(lost) = lines_mut(buf).count_on_stack(count) {
        lost.report(buf);
    }
}

fn flush_large_file_cached_bytes(buf: &mut LiveBufferMut<'_>) {
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    bump_edit_generation();
    let watched = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
    let counted = (!watched && reovim_base::editor_globals::inhibit_delete_count() == 0)
        .then(|| buf.update(buf::DELETED, DeletedCounts::leave_open));
    let store = StoreKey::of(buf.as_ref());
    let l = lines_mut(buf);
    let old = large_file::replace_line(store, l.number, l.cached_bytes(), watched, counted);
    if let Some(old) = old {
        ml_deleted_len_live(buf, &old);
    }
    let l = lines_mut(buf);
    l.set_cache(CacheFlags::BLOCK_CHANGED);
    l.drop_chunks();
}

/// Flushes a dirty cached current line (`ML_LINE_DIRTY`) into `LargeFileStore` and releases
/// the cached line buffer (matching `reovim_ml_flush` invariants) so `large_file::stream_write_fd`
/// observes the latest edit without leaking `(*l).text`.
pub fn sync_dirty_large_file_line(buf: &mut LiveBufferMut<'_>) {
    if !is_large_file(buf) {
        return;
    }
    {
        let l = lines_mut(buf);
        if l.number == 0
            || l.file.is_none()
            || !l.cache_is(CacheFlags::LINE_DIRTY)
            || l.text.is_null()
        {
            return;
        }
    }
    flush_large_file_cached_bytes(buf);
    let l = lines_mut(buf);
    if l.cache_is(CacheFlags::OWNED) {
        l.free_cached_text();
    }
    l.clear_cache(CacheFlags::OWNED);
    l.byte_offset = 0;
    l.number = 0;
}

/// Replaces line `n` in-place inside its locked `DataBlock` when `free >= extra`.
/// Returns `Some((dst, extra))` with the written NUL-terminated line in `db` and the byte-length
/// delta so the caller can update `(*l).text_length` *before* calling `reovim_ml_update_chunk`,
/// or `None` if the block lacks free space and the caller must fall back to append+delete / dirty cache.
#[inline]
fn datablock_replace_in_place(
    buf: &mut LiveBufferMut<'_>,
    handle: BlockId,
    n: i32,
    new_bytes: &[u8],
    write_nul_byte: bool,
) -> Option<(*mut u8, i32)> {
    let (low, high) = {
        let l = lines_mut(buf);
        (l.low, l.high)
    };
    let count = (high - low + 1) as usize;
    let index = (n - low) as usize;
    let (dst, extra) = {
        let mut db = lines_mut(buf).data_block(handle)?;
        let (new_start, extra) = db.replace_in_place(count, index, new_bytes, write_nul_byte)?;
        (db.line_mut_ptr(new_start), extra)
    };
    lines_mut(buf).set_cache(CacheFlags::BLOCK_CHANGED);
    bump_edit_generation();
    Some((dst, extra))
}

pub fn ml_flush_live(buf: &mut LiveBufferMut<'_>, noalloc: bool) {
    {
        let l = lines_mut(buf);
        if l.number == 0 || l.file.is_none() {
            return;
        }
    }
    if is_large_file(buf) {
        if lines_mut(buf).cache_is(CacheFlags::LINE_DIRTY) {
            if flushing() {
                return;
            }
            set_flushing(true);
            flush_large_file_cached_bytes(buf);
            set_flushing(false);
        }
        let l = lines_mut(buf);
        if !noalloc && l.cache_is(CacheFlags::OWNED) {
            l.free_cached_text();
        }
        l.clear_cache(CacheFlags::OWNED);
        l.byte_offset = 0;
        l.number = 0;
        return;
    }
    if lines_mut(buf).cache_is(CacheFlags::LINE_DIRTY) {
        if flushing() {
            return;
        }
        set_flushing(true);
        let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
        buf.write(buf::FLUSH_COUNT, flush_count);
        bump_edit_generation();
        let (n, text_ptr) = {
            let l = lines_mut(buf);
            (l.number, l.text)
        };
        if let Some(handle) = find_in_tree(buf, n, 0x13) {
            if let Some(extra) = lines_mut(buf).store_cached_line(handle) {
                bump_edit_generation();
                if extra != 0 {
                    update_chunk(buf, n, extra, 3);
                }
            } else {
                let l = lines_mut(buf);
                let index = (n - l.low) as usize;
                let marked = l.data_block(handle).is_some_and(|db| db.is_marked(index));
                let text = l.cached_bytes().to_vec();
                ml_append_live(buf, n, &text, if marked { 2 } else { 0 });
                ml_delete_live(buf, n, 0);
            }
        } else {
            ml_error(6, buf, i64::from(n));
        }
        if !noalloc {
            free_raw_bytes(text_ptr);
        }
        set_flushing(false);
    } else if lines_mut(buf).cache_is(CacheFlags::ALLOCATED) {
        assert!(!noalloc);
        lines_mut(buf).free_cached_text();
    }
    let l = lines_mut(buf);
    l.clear_cache(CacheFlags::OWNED);
    l.number = 0;
    l.byte_offset = 0;
}

/// # Safety
/// Dirty cached text ownership, noalloc and recursion follow Native's original flush contract.
pub unsafe extern "C-unwind" fn reovim_ml_flush(b: *mut c_void, noalloc: bool) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    ml_flush_live(&mut buf, noalloc);
}

/// Starts the replacement of line `n`: another edited line leaves the cache, and the text line `n`
/// has now is counted as deleted. An edited line has it in the cache, its block still holds the
/// text from before the edit, so this must come before the cached text is dropped.
fn ml_begin_replace(buf: &mut LiveBufferMut<'_>, n: i32) {
    if lines_mut(buf).number != n {
        ml_flush_live(buf, false);
    }
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0 {
        ml_count_deleted_line(buf, n);
    }
}

/// Counts the text line `n` has now as deleted.
fn ml_count_deleted_line(buf: &mut LiveBufferMut<'_>, n: i32) {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_none() {
        ml_deleted_len_live(buf, b"");
    } else if n > l.count() {
        ml_deleted_len_live(buf, b"???");
    } else {
        ml_deleted_cached_line(buf);
    }
}

/// Edits line `n` in the line cache: `with` takes the place of the bytes `range`, which is cut to
/// the line. The text that goes away is not counted as deleted and nobody is told about the change:
/// the caller does what it needs of that (`change::inserted_bytes`). False when the buffer has no
/// lines and could not be opened.
///
/// The block of the line keeps the old text until the cache is flushed, as after `ml_replace()`, so
/// the layout of the blocks does not depend on how a line was edited.
///
/// Bound: the first edit of a line copies it. After that an edit copies `with` and the text behind
/// `range`, and the whole line only when it outgrows the size class of its allocation: never more
/// than the copy of the whole line that `ml_replace()` needs for every edit.
pub fn replace_in_line(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    range: Range<usize>,
    with: &[u8],
) -> bool {
    if !ensure_open(buf) {
        return false;
    }
    // Another edited line leaves the cache here.
    ml_line_again(buf, n);
    lines_mut(buf).splice_cached(n, range, with);
    bump_edit_generation();
    true
}

/// [`replace_in_line`] that counts the old text of the line as deleted, as `ml_replace()` does, when
/// somebody listens to the buffer; the count reads the whole line only if it needs codepoints.
pub fn splice_line(buf: &mut LiveBufferMut<'_>, n: i32, range: Range<usize>, with: &[u8]) -> bool {
    if !ensure_open(buf) {
        return false;
    }
    ml_begin_replace(buf, n);
    replace_in_line(buf, n, range, with)
}

/// Makes `text`, which holds no NUL, line `n`: [`splice_line`] over the whole line. The cache owns a
/// copy of `text`, and an edited line gives its allocation to it. Bound: one copy of `text`.
pub fn replace_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8]) -> bool {
    splice_line(buf, n, 0..usize::MAX, text)
}

/// Counts the cached line of `buf` as deleted if it was edited since it was read, listeners or not:
/// `del_bytes()` does that before it shortens such a line in place. False for an unedited line.
pub(crate) fn count_edited_line(buf: &mut LiveBufferMut<'_>) -> bool {
    let edited = lines_mut(buf).cache_is(CacheFlags::LINE_DIRTY);
    if edited {
        ml_deleted_cached_line(buf);
    }
    edited
}

/// Second half of a replacement that `ml_begin_replace` started: the cache takes `text` over.
fn ml_replace_finish_owned(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    text: *mut u8,
    len_with_nul: i32,
    noalloc: bool,
) -> i32 {
    let l = lines_mut(buf);
    if l.cache_is(CacheFlags::OWNED) {
        l.free_cached_text();
    }
    l.take_replaced_line(n, text, len_with_nul, true);
    bump_edit_generation();
    if noalloc {
        ml_flush_live(buf, true);
    }
    1
}

/// The block of line `n` when the replacement text at `text_addr` can be written into it directly.
/// `ml_begin_replace` ran, and the cache does not own that text.
fn ml_prepare_in_place_replace(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    text_addr: usize,
) -> Option<BlockId> {
    let count = lines_mut(buf).count();
    if n < 1 || n > count {
        // No block holds such a line: Native only caches the text, and reports it when it flushes.
        return None;
    }
    let l = lines_mut(buf);
    if l.cache_is(CacheFlags::OWNED) {
        l.free_cached_text();
        l.clear_cache(CacheFlags::OWNED);
    }
    let handle = ml_find_live(buf, n, 0x13)?;
    let aliases_block = lines_mut(buf).data_block(handle).is_none_or(|db| {
        let (blk_start, blk_end) = db.addr_range();
        text_addr >= blk_start && text_addr < blk_end
    });
    (!aliases_block).then_some(handle)
}

fn ml_replace_in_place_commit(
    buf: &mut LiveBufferMut<'_>,
    handle: BlockId,
    n: i32,
    new_bytes: &[u8],
) -> bool {
    let l = lines_mut(buf);
    if l.chunks.is_none() && l.chunk_count != -1 {
        // The byte offsets start with the first change of the text size that leaves the cache:
        // an edit undone before that leaves none, which line2byte() shows.
        let index = (n - l.low) as usize;
        let same_size = l
            .data_block(handle)
            .is_some_and(|db| db.line_span(index).1 == new_bytes.len() + 1);
        if !same_size {
            return false;
        }
    }
    let Some((dst, extra)) = datablock_replace_in_place(buf, handle, n, new_bytes, true) else {
        return false;
    };
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    let new_len = int_length(new_bytes.len() + 1);
    let l = lines_mut(buf);
    l.take_replaced_line(n, dst, new_len, false);
    l.byte_offset = 0;
    if extra != 0 {
        update_chunk(buf, n, extra, 3);
    }
    true
}

/// # Safety
/// Replacement ownership/copy/noalloc and change callback ordering match Native.
pub unsafe extern "C-unwind" fn reovim_ml_replace(
    b: *mut c_void,
    n: i32,
    mut text: *mut u8,
    length: usize,
    copy: bool,
    noalloc: bool,
) -> i32 {
    if text.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid buffer, line, and host pointers.
    unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if !ensure_open(&mut buf) {
            return 0;
        }
        let in_place = copy
            && !noalloc
            && !is_large_file(&buf)
            && !lines_mut(&mut buf).owns_text_at(text as usize);
        if copy && !in_place {
            assert!(!noalloc);
            text = reovim_xmemdupz(text.cast(), length).cast();
        }
        ml_begin_replace(&mut buf, n);
        if in_place {
            if let Some(handle) = ml_prepare_in_place_replace(&mut buf, n, text as usize) {
                let new_slice = core::slice::from_raw_parts(text, length);
                if ml_replace_in_place_commit(&mut buf, handle, n, new_slice) {
                    return 1;
                }
            }
            text = reovim_xmemdupz(text.cast(), length).cast();
        }
        ml_replace_finish_owned(&mut buf, n, text, int_length(length + 1), noalloc)
    }
}

fn ml_mark_live(buf: &mut LiveBufferMut<'_>, n: i32) {
    {
        let l = lines_mut(buf);
        if n < 1 || n > l.count() || l.file.is_none() {
            return;
        }
    }
    if lowest() == 0 || lowest() > n {
        set_lowest(n);
    }
    if crate::large_file::set_marked(buf.as_ref(), n, true) {
        lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        return;
    }
    let Some(handle) = ml_find_live(buf, n, 0x13) else {
        return;
    };
    let index = (n - lines_mut(buf).low) as usize;
    if let Some(mut db) = lines_mut(buf).data_block(handle) {
        db.set_mark(index);
    }
    lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
}

/// Marks line `n` of the current buffer for `:global`.
pub fn reovim_ml_mark(n: i32) {
    let Some(mut buf) = current_live_mut() else {
        return;
    };
    ml_mark_live(&mut buf, n);
}

fn ml_first_marked_live(buf: &mut LiveBufferMut<'_>) -> i32 {
    if lines_mut(buf).file.is_none() {
        return 0;
    }
    let mut n = lowest();
    if n <= 0 {
        return 0;
    }
    if let Some(found) = crate::large_file::pop_first_marked(buf.as_ref(), n.max(1)) {
        if found > 0 {
            lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
            set_lowest(found + 1);
        }
        return found;
    }
    while n <= lines_mut(buf).count() {
        let Some(handle) = ml_find_live(buf, n, 0x13) else {
            return 0;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let count = (high - low + 1) as usize;
        let found_idx = lines_mut(buf)
            .data_block(handle)
            .and_then(|mut db| db.pop_first_marked(count, (n - low).max(0) as usize));
        if let Some(found_idx) = found_idx {
            let found_line = low + found_idx as i32;
            lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
            set_lowest(found_line + 1);
            return found_line;
        }
        n = high + 1;
    }
    0
}

/// Unmarks the first marked line of the current buffer and returns its number, or 0 without one.
pub fn reovim_ml_first_marked() -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_first_marked_live(&mut buf)
}

fn ml_clear_marked_live(buf: &mut LiveBufferMut<'_>) {
    if lines_mut(buf).file.is_none() {
        return;
    }
    let mut n = lowest();
    if n <= 0 {
        return;
    }
    if crate::large_file::clear_marked(buf.as_ref()) {
        lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        set_lowest(0);
        return;
    }
    while n <= lines_mut(buf).count() {
        let Some(handle) = ml_find_live(buf, n, 0x13) else {
            return;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let count = (high - low + 1) as usize;
        let cleared = lines_mut(buf)
            .data_block(handle)
            .is_some_and(|mut db| db.clear_marked(count, (n - low).max(0) as usize));
        if cleared {
            lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        }
        n = high + 1;
    }
    set_lowest(0);
}

/// Removes the marks left in the current buffer.
pub fn reovim_ml_clear_marked() {
    let Some(mut buf) = current_live_mut() else {
        return;
    };
    ml_clear_marked_live(&mut buf);
}
#[repr(C)]
pub struct ZeroBlock {
    pub id: [u8; 2],
    pub version: [u8; 10],
    pub page_size: [u8; 4],
    pub mtime: [u8; 4],
    pub inode: [u8; 4],
    pub pid: [u8; 4],
    pub user: [u8; 40],
    pub hostname: [u8; 40],
    pub filename: [u8; 900],
    pub magic_long: i64,
    pub magic_int: i32,
    pub magic_short: i16,
    pub magic_char: i8,
}

const ZERO_BLOCK_BYTES: usize = mem::size_of::<ZeroBlock>();

impl ZeroBlock {
    /// The name of the original file. As in nvim a name that fills its field goes on in the number
    /// behind it.
    pub fn file_name(&self) -> Vec<u8> {
        let name = self.filename.iter().copied();
        name.chain(self.magic_long.to_ne_bytes())
            .take_while(|&byte| byte != 0)
            .collect()
    }

    /// A header of zeros.
    pub const fn empty() -> Self {
        Self {
            id: [0; 2],
            version: [0; 10],
            page_size: [0; 4],
            mtime: [0; 4],
            inode: [0; 4],
            pid: [0; 4],
            user: [0; 40],
            hostname: [0; 40],
            filename: [0; 900],
            magic_long: 0,
            magic_int: 0,
            magic_short: 0,
            magic_char: 0,
        }
    }

    /// Whatever block 0 says; `None` if it is too short for a header.
    pub fn read(block: &[u8]) -> Option<Self> {
        let bytes = block.first_chunk::<ZERO_BLOCK_BYTES>()?;
        Some(Self {
            id: field(bytes, mem::offset_of!(ZeroBlock, id)),
            version: field(bytes, mem::offset_of!(ZeroBlock, version)),
            page_size: field(bytes, mem::offset_of!(ZeroBlock, page_size)),
            mtime: field(bytes, mem::offset_of!(ZeroBlock, mtime)),
            inode: field(bytes, mem::offset_of!(ZeroBlock, inode)),
            pid: field(bytes, mem::offset_of!(ZeroBlock, pid)),
            user: field(bytes, mem::offset_of!(ZeroBlock, user)),
            hostname: field(bytes, mem::offset_of!(ZeroBlock, hostname)),
            filename: field(bytes, mem::offset_of!(ZeroBlock, filename)),
            magic_long: i64::from_ne_bytes(field(bytes, mem::offset_of!(ZeroBlock, magic_long))),
            magic_int: i32::from_ne_bytes(field(bytes, mem::offset_of!(ZeroBlock, magic_int))),
            magic_short: i16::from_ne_bytes(field(bytes, mem::offset_of!(ZeroBlock, magic_short))),
            magic_char: i8::from_ne_bytes(field(bytes, mem::offset_of!(ZeroBlock, magic_char))),
        })
    }

    /// Writes the fields and leaves the padding behind them.
    ///
    /// # Panics
    /// If the block is too short for a header.
    pub fn write(&self, block: &mut [u8]) {
        let mut put = |at: usize, value: &[u8]| block[at..][..value.len()].copy_from_slice(value);
        put(mem::offset_of!(ZeroBlock, id), &self.id);
        put(mem::offset_of!(ZeroBlock, version), &self.version);
        put(mem::offset_of!(ZeroBlock, page_size), &self.page_size);
        put(mem::offset_of!(ZeroBlock, mtime), &self.mtime);
        put(mem::offset_of!(ZeroBlock, inode), &self.inode);
        put(mem::offset_of!(ZeroBlock, pid), &self.pid);
        put(mem::offset_of!(ZeroBlock, user), &self.user);
        put(mem::offset_of!(ZeroBlock, hostname), &self.hostname);
        put(mem::offset_of!(ZeroBlock, filename), &self.filename);
        put(
            mem::offset_of!(ZeroBlock, magic_long),
            &self.magic_long.to_ne_bytes(),
        );
        put(
            mem::offset_of!(ZeroBlock, magic_int),
            &self.magic_int.to_ne_bytes(),
        );
        put(
            mem::offset_of!(ZeroBlock, magic_short),
            &self.magic_short.to_ne_bytes(),
        );
        put(
            mem::offset_of!(ZeroBlock, magic_char),
            &self.magic_char.to_ne_bytes(),
        );
    }
}

pub extern "C-unwind" fn reovim_ml_get(n: i32) -> *mut u8 {
    let Some(mut buf) = current_live_mut() else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, n, false)
}
/// # Safety
/// The mutable line's lifetime ends at the same flush boundary as Native.
pub unsafe extern "C-unwind" fn reovim_ml_get_mut(b: *mut c_void, n: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, n, true)
}
pub extern "C-unwind" fn reovim_ml_length(n: i32) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_get_length_live(&mut buf, n)
}
pub extern "C" fn reovim_ml_allocated() -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    i32::from(lines_mut(&mut buf).cache_is(CacheFlags::LINE_DIRTY))
}
/// # Safety
/// Current buffer and deleted text obey the Native length-count contract.
pub unsafe extern "C" fn reovim_ml_current_deleted(text: *mut u8, len: isize) {
    // SAFETY: Caller guarantees `curbuf` is live and `text` obeys Native's length contract.
    unsafe { reovim_ml_deleted_len(reovim_base::live_state::current_buffer_ptr(), text, len) }
}
/// # Safety
/// Replacement text may be NULL; otherwise it is terminated and follows Native ownership rules.
pub unsafe extern "C-unwind" fn reovim_ml_replace_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    copy: bool,
    noalloc: bool,
) -> i32 {
    if text.is_null() {
        return 0;
    }
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let len = string_len(text);
        reovim_ml_replace(b, n, text, len, copy, noalloc)
    }
}
/// # Safety
/// Current buffer and text ownership obey ml_replace's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_replace_current(
    n: i32,
    text: *mut u8,
    copy: bool,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        reovim_ml_replace_buf(
            reovim_base::live_state::current_buffer_ptr(),
            n,
            text,
            copy,
            false,
        )
    }
}
/// # Safety
/// Current buffer and text length/ownership obey ml_replace_len's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_replace_current_len(
    n: i32,
    text: *mut u8,
    len: usize,
    copy: bool,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        reovim_ml_replace(
            reovim_base::live_state::current_buffer_ptr(),
            n,
            text,
            len,
            copy,
            false,
        )
    }
}
/// The text of a stored line, which ends at the first NUL. The last line of a file read with
/// `++bad=drop` can have more bytes: those that were dropped are behind a NUL and count in the
/// length of the line (line2byte()) until something replaces it.
pub fn line_text(line: &[u8]) -> &[u8] {
    &line[..memchr::memchr(0, line).unwrap_or(line.len())]
}

/// Replaces line `n` of the current buffer by `text`, which holds no NUL (`line_text`). False when
/// there is no such line.
pub fn replace_current_line(n: i32, text: &[u8]) -> bool {
    replace_same_len_in_place(n, text)
        || current_live_mut()
            .is_some_and(|mut buf| ml_replace_bytes_live(&mut buf, n, text, false) != 0)
}

/// Whether `buf` has lines to replace. A buffer without them, at startup or after it was unloaded, is
/// opened when it is the current one; the line cache and block stack of a closed one are freed memory.
fn ensure_open(buf: &mut LiveBufferMut<'_>) -> bool {
    lines_mut(buf).file.is_some()
        || (reovim_upcall_l2_ml_open_buffer() != 0 && lines_mut(buf).file.is_some())
}

/// Makes `text` line `n` of a buffer that mirrors something else (a terminal screen). A line that
/// has this text already is not written again, but it is a line of the buffer from now on.
pub fn ml_mirror_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8]) {
    // Replacement counts the old bytes and Unicode lengths for attached listeners.
    let counted = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
    if !counted && ml_get_line_bytes(buf, n) == text {
        lines_mut(buf).holds_line();
    } else {
        ml_replace_bytes_live(buf, n, text, false);
    }
}

/// An undo went back to the state in which the buffer had no lines, unless something else left a
/// line with text.
pub fn ml_undone_to_no_lines(buf: &mut LiveBufferMut<'_>) {
    if lines_mut(buf).count() == 1 && ml_get_line_bytes(buf, 1).is_empty() {
        lines_mut(buf).lost_last_line();
    }
}

/// The buffer forgets its lines and its memfile, which another buffer owns now.
pub fn ml_forget_lines(buf: &mut LiveBufferMut<'_>) {
    let l = lines_mut(buf);
    l.file = None;
    l.open_without_lines();
}

/// The memline of the buffer was closed: it is not loaded and holds no line at all.
pub fn ml_unloaded(buf: &mut LiveBufferMut<'_>) {
    lines_mut(buf).unload();
}

/// The buffer that was closed gets lines again soon: until then user code finds one empty line.
pub fn ml_loads_again(buf: &mut LiveBufferMut<'_>) {
    lines_mut(buf).load_again();
}

fn ml_replace_bytes_live(buf: &mut LiveBufferMut<'_>, n: i32, bytes: &[u8], noalloc: bool) -> i32 {
    if !ensure_open(buf) {
        return 0;
    }
    ml_begin_replace(buf, n);
    if !noalloc
        && !is_large_file(buf)
        && let Some(handle) = ml_prepare_in_place_replace(buf, n, bytes.as_ptr() as usize)
        && ml_replace_in_place_commit(buf, handle, n, bytes)
    {
        return 1;
    }
    ml_replace_finish_owned(
        buf,
        n,
        new_line(&[bytes]),
        int_length(bytes.len() + 1),
        noalloc,
    )
}

/// Overwrites line `n` in place inside its memline data block when its byte length is unchanged
/// and no `on_bytes` update callbacks or dirty/allocated cached line flags are active.
/// Returns `true` if replaced in place, `false` if the caller should fall back to `ml_replace`.
fn replace_same_len_in_place(n: i32, new_bytes: &[u8]) -> bool {
    let Some(mut buf) = current_live_mut() else {
        return false;
    };
    let expected_len = int_length(new_bytes.len() + 1);
    {
        let updates_active = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
        let l = lines_mut(&mut buf);
        if l.number != n
            || l.cache_is(CacheFlags::OWNED)
            || l.file.is_none()
            || l.text_length != expected_len
            || updates_active
        {
            return false;
        }
    }
    let Some(handle) = ml_find_live(&mut buf, n, 0x13) else {
        return false;
    };
    let (low, _high) = {
        let l = lines_mut(&mut buf);
        (l.low, l.high)
    };
    let index = (n - low) as usize;
    let old = {
        let Some(mut db) = lines_mut(&mut buf).data_block(handle) else {
            return false;
        };
        let (start, old_len) = db.line_span(index);
        if old_len as i32 != expected_len {
            return false;
        }
        let rel = start - DATA_HEADER_BYTES;
        db.body[rel..rel + new_bytes.len()].copy_from_slice(new_bytes);
        db.line_mut_ptr(start)
    };
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    bump_edit_generation();
    let l = lines_mut(&mut buf);
    l.take_replaced_line(n, old, expected_len, false);
    l.set_cache(CacheFlags::BLOCK_CHANGED);
    true
}

/// Adds lines below line `n`, which exists, of a buffer with a `LargeFileStore`. Not inlined, so
/// that the callers for one line in a data block keep a small stack frame.
#[inline(never)]
fn append_large_file_lines(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    lines: &(impl TerminatedLines + ?Sized),
    range: core::ops::Range<usize>,
) -> i32 {
    let added = large_file::insert_lines(buf.as_ref(), n, lines, range);
    if added == 0 {
        return 0;
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        let count = lines_mut(buf).count();
        buf.write(buf::PREV_LINE_COUNT, count);
    }
    let l = lines_mut(buf);
    l.set_cache(CacheFlags::BLOCK_CHANGED);
    l.lines_added(added);
    l.number = 0;
    l.drop_chunks();
    added
}

fn ml_append_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    let len = int_length(text.len());
    {
        let l = lines_mut(buf);
        if n > l.count() || l.file.is_none() {
            return 0;
        }
    }
    if lowest() != 0 && lowest() > n {
        set_lowest(n + 1);
    }
    if is_large_file(buf) {
        ml_flush_live(buf, false);
        let added = append_large_file_lines(buf, n, &[text][..], 0..1);
        if added != 0 && flags & 2 != 0 {
            crate::large_file::set_marked(buf.as_ref(), n + 1, true);
        }
        return added;
    }
    let mut needed = i64::from(len) + 4;
    let mut handle = match find_in_tree(buf, if n == 0 { 1 } else { n }, 0x12) {
        Some(h) => h,
        None => return 0,
    };
    let mut index = if n == 0 { -1 } else { n - lines_mut(buf).low };
    let mut count = {
        let l = lines_mut(buf);
        l.high - l.low
    };
    let marked = flags & 2 != 0;
    let l = lines_mut(buf);
    let total = l.count();
    let Some(mut db) = l.data_block(handle) else {
        return 0;
    };
    let mut fits_in_block = i64::from(db.free()) >= needed;
    if fits_in_block {
        db.insert_line_at(count, index, text, marked);
    } else if index == count - 1 && n < total {
        // The block is full and the line comes last in it: it can also be the first of the next.
        l.added -= 1;
        l.high -= 1;
        handle = match find_in_tree(buf, n + 1, 0x12) {
            Some(h) => h,
            None => return 0,
        };
        index = -1;
        let l = lines_mut(buf);
        count = l.high - l.low;
        if let Some(mut db) = l.data_block(handle) {
            fits_in_block = i64::from(db.free()) >= needed;
            if fits_in_block {
                db.insert_line_at(count, index, text, marked);
            }
        }
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, total);
    }
    lines_mut(buf).lines_added(1);
    if fits_in_block {
        let l = lines_mut(buf);
        l.set_cache(CacheFlags::BLOCK_DIRTY);
        if flags & 1 == 0 {
            l.set_cache(CacheFlags::BLOCK_POSITIVE);
        }
    } else {
        let (moved, in_left, data_moved, total_moved);
        if index < 0 {
            moved = 0;
            in_left = true;
            data_moved = 0;
            total_moved = 0;
        } else {
            moved = count - index - 1;
            if moved == 0 {
                in_left = false;
                data_moved = 0;
                total_moved = 0;
            } else {
                let Some(db) = lines_mut(buf).data_block(handle) else {
                    return 0;
                };
                data_moved = ((db.index(index as usize) & MASK) - db.start()) as i32;
                total_moved = data_moved + moved * 4;
                if i64::from(db.free()) + i64::from(total_moved) >= needed {
                    in_left = true;
                    needed = i64::from(total_moved);
                } else {
                    in_left = false;
                    needed += i64::from(total_moved);
                }
            }
        }
        let Some(file) = &mut lines_mut(buf).file else {
            return 0;
        };
        let new_handle = new_data_block(file, flags & 1 != 0, NewDataSize::MinBytes(needed));
        let (left_h, right_h, mut left_count, mut right_count) = if index < 0 {
            (new_handle, handle, 0, count)
        } else {
            (handle, new_handle, count, 0)
        };
        let (mut left, mut right);
        {
            let Some([mut dl, mut dr]) = lines_mut(buf).data_blocks([left_h, right_h]) else {
                return 0;
            };
            if !in_left {
                dr.prepend_raw_line(text, flags & 2 != 0);
                right_count += 1;
            }
            if moved != 0 {
                let dr_new_start = dr.start().wrapping_sub(data_moved as u32);
                dr.set_start(dr_new_start);
                dr.set_free(dr.free().wrapping_sub(total_moved as u32));
                let dl_rel = dl.start() as usize - DATA_HEADER_BYTES;
                let dr_rel = dr_new_start as usize - DATA_HEADER_BYTES;
                let moved_bytes = data_moved as usize;
                dr.body[dr_rel..dr_rel + moved_bytes]
                    .copy_from_slice(&dl.body[dl_rel..dl_rel + moved_bytes]);
                let offset = dr_new_start.wrapping_sub(dl.start());
                dl.set_start(dl.start().wrapping_add(data_moved as u32));
                dl.set_free(dl.free().wrapping_add(total_moved as u32));
                for (to, from) in
                    (right_count as usize..).zip((index + 1) as usize..left_count as usize)
                {
                    dr.set_index(to, dl.index(from).wrapping_add(offset));
                }
                right_count += moved;
                left_count -= moved;
            }
            if in_left {
                dl.append_raw_line(left_count as usize, text, flags & 2 != 0);
                left_count += 1;
            }
            dl.set_count(i64::from(left_count));
            dr.set_count(i64::from(right_count));
            left = Child {
                number: dl.number,
                lines: left_count,
                pages: dl.pages,
            };
            right = Child {
                number: dr.number,
                lines: right_count,
                pages: dr.pages,
            };
        }
        let (mut old_left, mut old_right) = if index < 0 {
            (n + 1, 0)
        } else {
            (0, if in_left { n + 2 } else { n + 1 })
        };
        if moved != 0 || in_left {
            lines_mut(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        }
        if flags & 1 == 0 && index >= 0 && in_left {
            lines_mut(buf).set_cache(CacheFlags::BLOCK_POSITIVE);
        }
        let new_put = if index < 0 { left_h } else { right_h };
        put_block(buf, new_put, true, false);
        let lineadd = {
            let l = lines_mut(buf);
            let a = l.added;
            l.added = 0;
            a
        };
        ml_find_live(buf, 0, 2);
        let mut depth = lines_mut(buf).top;
        while depth > 0 {
            let (frame_nr, branch) = {
                let l = lines_mut(buf);
                let frame = &l.stack_slice_mut()[depth - 1];
                (frame.number, frame.index)
            };
            let Some(mut ptr_h) = get_block(buf, frame_nr, 1) else {
                return 0;
            };
            let room_in_parent = match lines_mut(buf).pointer_block(ptr_h) {
                Some(pb) => pb.has_room(),
                None => {
                    ml_error(7, buf, 0);
                    put_block(buf, ptr_h, false, false);
                    return 0;
                }
            };
            if room_in_parent {
                {
                    let Some(mut pb) = lines_mut(buf).pointer_block(ptr_h) else {
                        return 0;
                    };
                    let p_count = pb.count;
                    let branch_u = branch as usize;
                    if branch_u + 1 < p_count {
                        pb.entries.copy_within(branch_u + 1..p_count, branch_u + 2);
                    }
                    pb.set_count(p_count + 1);
                    pb.point_to(branch_u, left, old_left);
                    pb.point_to(branch_u + 1, right, old_right);
                }
                put_block(buf, ptr_h, true, false);
                lines_mut(buf).top = depth;
                if lineadd != 0 {
                    lines_mut(buf).top -= 1;
                    ml_lineadd_live(buf, lineadd);
                    let l = lines_mut(buf);
                    let top = l.top;
                    l.top += 1;
                    l.stack_allocated_mut()[top].high += lineadd;
                }
                break;
            }
            let np_h = loop {
                let Some(file) = &mut lines_mut(buf).file else {
                    return 0;
                };
                let new_pointer_h = new_pointer_block(file);
                if file.block(ptr_h).number() != BlockNr(1) {
                    break new_pointer_h;
                }
                let buf_total = lines_mut(buf).count();
                {
                    let Some([mut p, mut np]) =
                        lines_mut(buf).pointer_blocks([ptr_h, new_pointer_h])
                    else {
                        return 0;
                    };
                    np.set_count(p.count);
                    np.entries[..p.count].copy_from_slice(&p.entries[..p.count]);
                    p.set_count(1);
                    p.update(0, |entry| {
                        *entry = Entry {
                            number: np.number,
                            count: buf_total,
                            old_line: 1,
                            pages: 1,
                        };
                    });
                }
                put_block(buf, ptr_h, true, false);
                ptr_h = new_pointer_h;
                lines_mut(buf).stack_allocated_mut()[depth - 1].index = 0;
                depth += 1;
            };
            {
                let Some([mut p, mut np]) = lines_mut(buf).pointer_blocks([ptr_h, np_h]) else {
                    return 0;
                };
                let branch_u = branch as usize;
                let total_moved_u = p.count - branch_u - 1;
                if total_moved_u != 0 {
                    np.entries[..total_moved_u]
                        .copy_from_slice(&p.entries[branch_u + 1..branch_u + 1 + total_moved_u]);
                    np.set_count(total_moved_u);
                    p.set_count(p.count - (total_moved_u - 1));
                    p.point_to(branch_u + 1, right, old_right);
                } else {
                    np.set_count(1);
                    np.point_to(0, right, old_right);
                }
                p.point_to(branch_u, left, old_left);
                old_left = 0;
                old_right = 0;
                let child = |block: &LockedPointerBlock<'_>| Child {
                    number: block.number,
                    lines: block.active_entries().map(|entry| entry.count).sum(),
                    pages: 1,
                };
                right = child(&np);
                left = child(&p);
            }
            put_block(buf, ptr_h, true, false);
            put_block(buf, np_h, true, false);
            depth -= 1;
        }
        if depth == 0 {
            ml_error(8, buf, 0);
            lines_mut(buf).top = 0;
        }
    }
    update_chunk(buf, n + 1, len, 1);
    bump_edit_generation();
    1
}

fn record_large_file_deleted_line(buf: &mut LiveBufferMut<'_>, lnum: i32) {
    if reovim_base::editor_globals::inhibit_delete_count() == 0
        && lnum >= 1
        && lnum <= lines_mut(buf).count()
    {
        let need_utf_sizes = buf.read(buf::DELETED).utf_sizes_wanted();
        let text = ml_get_line_bytes(buf, lnum);
        let len = text.len();
        let utf_sizes = need_utf_sizes.then(|| utflen_slice(text));
        ml_add_deleted(buf, len, utf_sizes);
    }
}

fn ml_delete_live(buf: &mut LiveBufferMut<'_>, n: i32, flags: i32) -> i32 {
    if lowest() != 0 && lowest() > n {
        set_lowest(lowest() - 1);
    }
    if lines_mut(buf).count() == 1 {
        if flags & 1 != 0 {
            ml_error(9, buf, 0);
        }
        let ret = ml_replace_bytes_live(buf, 1, b"", false);
        lines_mut(buf).lost_last_line();
        return ret;
    }
    if lines_mut(buf).file.is_none() {
        return 0;
    }
    if is_large_file(buf) {
        ml_flush_live(buf, false);
        record_large_file_deleted_line(buf, n);
        if !crate::large_file::delete_range(buf.as_ref(), n, n) {
            return 0;
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let count = lines_mut(buf).count();
            buf.write(buf::PREV_LINE_COUNT, count);
        }
        let l = lines_mut(buf);
        l.lines_deleted(1);
        l.number = 0;
        l.set_cache(CacheFlags::BLOCK_CHANGED);
        l.drop_chunks();
        return 1;
    }
    let Some(handle) = find_in_tree(buf, n, 0x11) else {
        return 0;
    };
    let (count, index) = {
        let l = lines_mut(buf);
        (l.high - l.low + 2, (n - l.low) as usize)
    };
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        let cur_count = lines_mut(buf).count();
        buf.write(buf::PREV_LINE_COUNT, cur_count);
    }
    lines_mut(buf).lines_deleted(1);
    let need_utf_sizes = buf.read(buf::DELETED).utf_sizes_wanted();
    let (size, utf_sizes) = {
        let Some(mut db) = lines_mut(buf).data_block(handle) else {
            return 0;
        };
        let line = db.line_bytes(index);
        let (_, text) = line.split_last().expect("a line ends in a NUL");
        let size = line.len() as i32;
        let utf_sizes = need_utf_sizes.then(|| utflen_slice(text));
        if count != 1 {
            db.delete_range_at(count as usize, index, 1, size as u32);
        }
        (size, utf_sizes)
    };
    if reovim_base::editor_globals::inhibit_delete_count() == 0 {
        ml_add_deleted(buf, size as usize - 1, utf_sizes);
    }
    if count == 1 {
        lines_mut(buf).locked = None;
        free_block(buf, handle);
        if !collapse_empty_block_ancestors(buf) {
            return 0;
        }
    } else {
        lines_mut(buf).set_cache(CacheFlags::BLOCK_CHANGED);
    }
    update_chunk(buf, n, size, 2);
    bump_edit_generation();
    1
}

fn collapse_empty_block_ancestors(buf: &mut LiveBufferMut<'_>) -> bool {
    for index in (0..lines_mut(buf).top).rev() {
        let (frame_nr, p_idx) = {
            let l = lines_mut(buf);
            let frame = &l.stack_slice_mut()[index];
            let (frame_nr, p_idx) = (frame.number, frame.index);
            l.top = index;
            (frame_nr, p_idx)
        };
        let Some(p_handle) = get_block(buf, frame_nr, 1) else {
            lines_mut(buf).top = 0;
            return false;
        };
        let p_count = {
            let Some(mut pb) = lines_mut(buf).pointer_block(p_handle) else {
                put_block(buf, p_handle, false, false);
                ml_error(10, buf, 0);
                lines_mut(buf).top = 0;
                return false;
            };
            let p_count = pb.count - 1;
            pb.set_count(p_count);
            if p_count != 0 && p_count != p_idx as usize {
                pb.entries
                    .copy_within(p_idx as usize + 1..p_count + 1, p_idx as usize);
            }
            p_count
        };
        if p_count == 0 {
            free_block(buf, p_handle);
        } else {
            put_block(buf, p_handle, true, false);
            let added = lines_mut(buf).added;
            if added != 0 {
                ml_lineadd_live(buf, added);
                let l = lines_mut(buf);
                l.top = index + 1;
                l.stack_slice_mut()[index].high += added;
            } else {
                lines_mut(buf).top = index + 1;
            }
            return true;
        }
    }
    lines_mut(buf).top = 0;
    true
}

/// # Safety
/// Delete follows Native block-tree collapse, cached-count and single-line replacement contracts.
pub unsafe extern "C-unwind" fn reovim_ml_delete_impl(b: *mut c_void, n: i32, flags: i32) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    ml_delete_live(&mut buf, n, flags)
}

/// # Safety
/// `b` is null or a live buffer.
pub unsafe extern "C-unwind" fn reovim_ml_update_chunk(
    b: *mut c_void,
    line: i32,
    len: i32,
    kind: i32,
) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    update_chunk(&mut buf, line, len, kind);
}
/// Keeps the byte offsets of the lines up to date: line `line` was added (`kind` 1), is taken out
/// (2), both with `len` bytes, or got `len` more bytes (3).
fn update_chunk(buf: &mut LiveBufferMut<'_>, line: i32, len: i32, kind: i32) {
    let l = lines_mut(buf);
    if l.chunk_count == -1 || len == 0 {
        return;
    }
    if kind == 3 && l.count() == 1 {
        // The text of an empty buffer is set.
        let text = Extent::new(1, i64::from(l.text_length));
        l.chunks = Some(Box::new(ChunkIndex::new(text)));
        return;
    }
    let count = l.count();
    let chunks = l
        .chunks
        .get_or_insert_with(|| Box::new(ChunkIndex::new(Extent::new(1, 1))));
    match kind {
        1 => {
            let at = chunks.add_line(line, len);
            if at.chunk.lines >= CHUNK_MAX {
                split_chunk(buf, at);
            } else if at.chunk.lines >= CHUNK_HALF && chunks.is_last(at.index) && count - line <= 1
            {
                split_last_line(buf, at, line);
            }
        }
        2 => chunks.remove(line, Extent::new(1, i64::from(len))),
        _ => chunks.resize_line(line, len),
    }
}

/// Splits the full chunk `at` behind its first `CHUNK_HALF` lines.
fn split_chunk(buf: &mut LiveBufferMut<'_>, at: Located) {
    let mut line = at.before.lines + 1;
    let mut first = Extent::default();
    while line < lines_mut(buf).count() && first.lines < CHUNK_HALF {
        let Some(handle) = ml_find_live(buf, line, 0x13) else {
            lines_mut(buf).drop_chunks();
            return;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let taken = (high - line + 1).min(CHUNK_HALF - first.lines);
        let index = (line - low) as usize;
        let bytes = lines_mut(buf).data_block(handle).map_or(0, |db| {
            i64::from(db.range_bytes(index, index + taken as usize - 1))
        });
        first += Extent::new(taken, bytes);
        line = high + 1;
    }
    if let Some(chunks) = &mut lines_mut(buf).chunks {
        chunks.split(at.index, first);
    }
}

/// Starts a new last chunk after line `line` was added at the end of the text, or in front of
/// its last line. A line that is still behind it goes to the new chunk.
fn split_last_line(buf: &mut LiveBufferMut<'_>, at: Located, line: i32) {
    let count = lines_mut(buf).count();
    let mut first = at.chunk;
    if line != count {
        let Some(handle) = ml_find_live(buf, count, 0x13) else {
            lines_mut(buf).drop_chunks();
            return;
        };
        let bytes = lines_mut(buf)
            .data_block(handle)
            .map_or(0, |db| db.line_span(db.count() - 1).1);
        first -= Extent::new(1, bytes as i64);
    }
    if let Some(chunks) = &mut lines_mut(buf).chunks {
        chunks.split(at.index, first);
    }
}

fn ml_find_offset_live(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    mut off: Option<&mut i32>,
    no_ff: bool,
    dos: i32,
) -> i32 {
    let cache = {
        let l = lines_mut(buf);
        n != 0 && dos == 0 && l.number == n
    };
    if n == 0 || lines_mut(buf).number < n || !no_ff {
        let is_cur = current_live_mut().is_none_or(|cur| cur.as_ptr() == buf.as_ptr());
        if is_cur {
            ml_flush_live(buf, false);
        } else if let Some(mut cur) = current_live_mut() {
            ml_flush_live(&mut cur, false);
        }
    } else if cache && lines_mut(buf).byte_offset > 0 {
        return lines_mut(buf).byte_offset as i32;
    }
    if is_large_file(buf) {
        if current_live_mut().is_some_and(|cur| cur.as_ptr() != buf.as_ptr()) {
            ml_flush_live(buf, false);
        }
        let no_eol_last =
            (buf.read(buf::FIXEOL) == 0 || buf.read(buf::BINARY) != 0) && buf.read(buf::EOL) == 0;
        if let Some(res) =
            crate::large_file::find_offset(buf.as_ref(), n, off.as_deref_mut(), dos, no_eol_last)
        {
            return res;
        }
    }
    {
        let l = lines_mut(buf);
        if l.chunks.is_none() || n < 0 {
            if no_ff && l.file.is_some() && matches!(n, 1 | 2) {
                return n - 1;
            }
            return -1;
        }
    }
    if n == 0 {
        let offset = off.as_deref().copied().unwrap_or(0);
        if offset <= 0 {
            return 1;
        }
        let Some((line, column)) = find_line_at_byte(buf, i64::from(offset), i64::from(dos)) else {
            return -1;
        };
        if let Some(out) = off {
            *out = column;
        }
        return line;
    }
    let Some(mut size) = bytes_before_line(buf, n) else {
        return -1;
    };
    if dos != 0 {
        size += i64::from(n - 1);
    }
    let count = lines_mut(buf).count();
    if (buf.read(buf::FIXEOL) == 0 || buf.read(buf::BINARY) != 0)
        && buf.read(buf::EOL) == 0
        && n > count
    {
        size -= i64::from(dos + 1);
    }
    let size = size as i32;
    if cache && size > 0 {
        lines_mut(buf).byte_offset = size as usize;
    }
    size
}

/// The number of bytes in front of line `n`, counting one for each line break. `None` for a line
/// that is not there; the one behind the last line is.
fn bytes_before_line(buf: &mut LiveBufferMut<'_>, n: i32) -> Option<i64> {
    let mut text = lines_mut(buf).chunks.as_mut()?.text_before_line(n);
    while text.lines + 1 < n {
        let line = text.lines + 1;
        if line > lines_mut(buf).count() {
            return None;
        }
        let handle = ml_find_live(buf, line, 0x13)?;
        let l = lines_mut(buf);
        let (low, last) = (l.low, l.high.min(n - 1));
        let bytes = l
            .data_block(handle)?
            .range_bytes((line - low) as usize, (last - low) as usize);
        l.chunks.as_mut()?.set_mark(text);
        text += Extent::new(last - line + 1, i64::from(bytes));
    }
    Some(text.bytes)
}

/// The line that has byte `offset` (counted from 1), and the column of that byte in it. A line
/// break counts for `dos` more bytes than the one it always has.
fn find_line_at_byte(buf: &mut LiveBufferMut<'_>, offset: i64, dos: i64) -> Option<(i32, i32)> {
    let text = lines_mut(buf)
        .chunks
        .as_ref()?
        .text_before_byte(offset, dos);
    let mut line = text.lines + 1;
    let mut size = text.bytes + i64::from(text.lines) * dos;
    loop {
        if line > lines_mut(buf).count() {
            return None;
        }
        let handle = ml_find_live(buf, line, 0x13)?;
        let l = lines_mut(buf);
        let start = (line - l.low) as usize;
        let count = (l.high - l.low + 1) as usize;
        let block = l.data_block(handle)?;
        let (index, passed_breaks, behind) =
            block.find_offset_in_block(count, start, offset - size, dos);
        let bytes = i64::from(block.range_bytes(start, index));
        size += passed_breaks + bytes;
        if size >= offset {
            let column = if size + dos == offset {
                0
            } else if index == start {
                offset - size + bytes
            } else {
                offset - size + bytes - i64::from(block.range_bytes(start, index - 1))
            };
            let line = line + (index - start) as i32 + i32::from(behind);
            return (line <= l.count()).then_some((line, column as i32));
        }
        line = l.high + 1;
    }
}

/// The byte offset of line `n`, or for `n` 0 the line with the byte `off`, which becomes the column of
/// that byte. The line breaks count as 'fileformat' says, unless `no_ff`. -1 when there is no answer.
pub fn find_line_or_offset(buf: LiveBuffer<'_>, n: i32, off: Option<&mut i32>, no_ff: bool) -> i32 {
    let dos = i32::from(!no_ff && buffer_file_format(Some(buf)) == FileFormat::Dos);
    ml_find_offset_live(&mut cache_of(buf), n, off, no_ff, dos)
}

// Position iteration shares the same cached-line controller as text mutation.
/// The text at `pos` in the current buffer.
pub extern "C-unwind" fn reovim_ml_position(pos: &Position) -> *mut u8 {
    let Some(mut buf) = current_live_mut() else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, pos.line, false).wrapping_add(pos.col as usize)
}
/// The number of bytes from `pos` to the end of its line.
pub extern "C-unwind" fn reovim_ml_position_length(pos: &Position) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_get_length_live(&mut buf, pos.line) - pos.col
}
/// The character at `pos`, 0 at the end of the line and for `MAXCOL`.
pub extern "C-unwind" fn reovim_ml_position_char(pos: &Position) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    let line_len = ml_get_length_live(&mut buf, pos.line);
    if pos.col == i32::MAX || pos.col > line_len || pos.col < 0 {
        return 0;
    }
    let l = lines_mut(&mut buf);
    let bytes: &[u8] = if l.file.is_none() {
        b""
    } else if pos.line > l.count() {
        b"???"
    } else {
        l.cached_bytes()
    };
    let tail = bytes.get(pos.col as usize..).unwrap_or(&[]);
    reovim_base::utf8::decode_with_length_slice(tail).1
}
/// Per-line chunk update for `k` deleted lines, as `reovim_ml_delete_impl` does.
fn delete_block_lines_one_by_one(buf: &mut LiveBufferMut<'_>, first: i32, sizes: &[i32]) {
    for &sz in sizes {
        update_chunk(buf, first, sz, 2);
    }
}

/// Updates `(*l).chunks` when deleting `k` contiguous lines starting at `first`
/// from `DataBlock` (`RS-088`).
fn update_chunk_delete_block(
    buf: &mut LiveBufferMut<'_>,
    first: i32,
    k: i32,
    total_bytes: i32,
    sizes: &[i32],
) {
    let l = lines_mut(buf);
    if l.chunk_count == -1 || total_bytes == 0 {
        return;
    }
    let Some(chunks) = &mut l.chunks else {
        // `update_chunk` makes the chunks on first use; preserve parity.
        delete_block_lines_one_by_one(buf, first, sizes);
        return;
    };
    if first + k <= chunks.locate(first).next_line() {
        // Fast path: all `k` deleted lines lie within one chunk.
        chunks.remove(first, Extent::new(k, i64::from(total_bytes)));
        return;
    }
    // Straddle fallback: update each line across the chunk boundary.
    delete_block_lines_one_by_one(buf, first, sizes);
}

fn ml_delete_range_live(buf: &mut LiveBufferMut<'_>, first: i32, count: i32, flags: i32) -> i32 {
    if count <= 0 || first < 1 {
        return 0;
    }
    bump_edit_generation();
    ml_flush_live(buf, false);
    if is_large_file(buf) {
        let cur_count = lines_mut(buf).count();
        if lines_mut(buf).has_no_lines() || first > cur_count {
            return 0;
        }
        let avail = (cur_count - first + 1).min(count);
        let mut k = avail;
        if k >= cur_count {
            // Leave 1 line for `ml_delete_live` to handle the empty-buffer sentinel.
            k = cur_count - 1;
        }
        let mut deleted = 0;
        if k > 0 {
            let end = first + k - 1;
            if reovim_base::editor_globals::inhibit_delete_count() == 0 {
                for ln in first..=end {
                    record_large_file_deleted_line(buf, ln);
                }
            }
            if crate::large_file::delete_range(buf.as_ref(), first, end) {
                if lowest() != 0 && lowest() > first {
                    set_lowest((lowest() - k).max(first));
                }
                if buf.read(buf::PREV_LINE_COUNT) == 0 {
                    buf.write(buf::PREV_LINE_COUNT, cur_count);
                }
                let l = lines_mut(buf);
                l.lines_deleted(k);
                l.number = 0;
                l.set_cache(CacheFlags::BLOCK_CHANGED);
                l.drop_chunks();
                deleted += k;
            }
        }
        if deleted < avail && ml_delete_live(buf, first, flags) != 0 {
            deleted += 1;
        }
        return deleted;
    }
    let mut deleted = 0;
    while deleted < count {
        let (no_lines, cur_count, has_file) = {
            let l = lines_mut(buf);
            (l.has_no_lines(), l.count(), l.file.is_some())
        };
        if no_lines || first > cur_count {
            break;
        }
        let remaining = count - deleted;
        if cur_count == 1 || remaining == 1 {
            if ml_delete_live(buf, first, flags) == 0 {
                break;
            }
            deleted += 1;
            continue;
        }
        if !has_file {
            break;
        }
        let Some(handle) = ml_find_live(buf, first, 0x01) else {
            break;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let blk_count = high - low + 1;
        let index = first - low;
        // Leave at least 1 line for `ml_delete_live` to handle the empty-buffer sentinel.
        let k = remaining.min(blk_count - index).min(cur_count - 1);
        if k <= 1 {
            if ml_delete_live(buf, first, flags) == 0 {
                break;
            }
            deleted += 1;
            continue;
        }
        let need_codepoints = buf.read(buf::DELETED).utf_sizes_wanted();
        let inhibit = reovim_base::editor_globals::inhibit_delete_count() != 0;
        let need_straddle_sizes = {
            let l = lines_mut(buf);
            l.chunk_count != -1
                && l.chunks
                    .as_mut()
                    .is_none_or(|chunks| first + k > chunks.locate(first).next_line())
        };
        let (total_bytes, utf_sizes, straddle_sizes) = {
            let Some(db) = lines_mut(buf).data_block(handle) else {
                break;
            };
            let total_bytes = db.range_bytes(index as usize, (index + k - 1) as usize) as u32;
            let utf_sizes = (!inhibit && need_codepoints).then(|| {
                (index..index + k).fold((0, 0), |(points, units), slot| {
                    let (_, size) = db.line_span(slot as usize);
                    let of_line = utflen_slice(&db.line_bytes(slot as usize)[..size - 1]);
                    (points + of_line.0 + 1, units + of_line.1 + 1)
                })
            });
            let sizes = if need_straddle_sizes && total_bytes != 0 {
                let mut s = Vec::with_capacity(k as usize);
                for j in 0..k {
                    let (_, sz) = db.line_span((index + j) as usize);
                    s.push(sz as i32);
                }
                s
            } else {
                Vec::new()
            };
            (total_bytes, utf_sizes, sizes)
        };
        if !inhibit {
            buf.update(buf::DELETED, |deleted| {
                deleted.add(total_bytes as usize, utf_sizes)
            });
        }
        // Update chunks BEFORE mutating `DataBlock` indices (needed if straddling a chunk).
        update_chunk_delete_block(buf, first, k, total_bytes as i32, &straddle_sizes);
        if lowest() != 0 && lowest() > first {
            set_lowest((lowest() - k).max(first));
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let cur = lines_mut(buf).count();
            buf.write(buf::PREV_LINE_COUNT, cur);
        }
        {
            let l = lines_mut(buf);
            l.lines_deleted(k);
            l.added -= k;
            l.high -= k;
        }
        if k == blk_count {
            lines_mut(buf).locked = None;
            free_block(buf, handle);
            if !collapse_empty_block_ancestors(buf) {
                return deleted;
            }
        } else {
            if let Some(mut db) = lines_mut(buf).data_block(handle) {
                db.delete_range_at(blk_count as usize, index as usize, k as usize, total_bytes);
            }
            lines_mut(buf).set_cache(CacheFlags::BLOCK_CHANGED);
        }
        deleted += k;
    }
    deleted
}

/// Deletes `count` lines from `first` on as undo does, the last one first. It matters when that empties
/// the buffer: line 1 is then the one that is not deleted but replaced by an empty line.
pub fn delete_lines_backwards(buf: &mut LiveBufferMut<'_>, first: i32, count: i32) {
    if count >= lines_mut(buf).count() {
        ml_delete_range_live(buf, 2, count - 1, 0);
        ml_flush_live(buf, false);
        ml_delete_live(buf, 1, 0);
    } else {
        ml_delete_range_live(buf, first, count, 0);
    }
}

/// Bulk-deletes up to `count` contiguous lines starting at 1-based `first` (`RS-088`).
/// Returns the number of lines deleted.
/// # Safety
/// `b` and `host` are live and follow Native memline delete ownership contracts.
pub unsafe fn reovim_ml_delete_range(b: *mut c_void, first: i32, count: i32, flags: i32) -> i32 {
    // SAFETY: Caller guarantees live `b` and `host` on the main editor thread.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    ml_delete_range_live(&mut buf, first, count, flags)
}

/// Lines for [`append_current_lines`].
pub trait TerminatedLines {
    /// The line `index` with the NUL that ends it. A source that does not hold it like that
    /// builds it in `built`, which is the same for all lines.
    fn terminated<'b>(&'b self, index: usize, built: &'b mut LineBuffer) -> &'b [u8];
}

impl TerminatedLines for [&[u8]] {
    fn terminated<'b>(&'b self, index: usize, _built: &'b mut LineBuffer) -> &'b [u8] {
        self[index]
    }
}

/// Where a line gets its NUL. A short one needs no allocation.
pub struct LineBuffer {
    short: [u8; 128],
    long: Vec<u8>,
}

impl LineBuffer {
    pub const fn new() -> Self {
        Self {
            short: [0; 128],
            long: Vec::new(),
        }
    }

    /// An empty line to write the text and the NUL to.
    pub fn empty(&mut self) -> &mut Vec<u8> {
        self.long.clear();
        &mut self.long
    }

    /// `text` with a NUL behind it. Not inlined, so that a source that holds its lines with
    /// their NULs stays small enough for that.
    #[inline(never)]
    pub fn terminate(&mut self, text: &[u8]) -> &[u8] {
        if let Some(line) = self.short.get_mut(..=text.len()) {
            let (nul, copy) = line.split_last_mut().expect("it has a byte for the NUL");
            copy.copy_from_slice(text);
            *nul = 0;
            return line;
        }
        self.long.clear();
        self.long.extend_from_slice(text);
        self.long.push(0);
        &self.long
    }
}

impl Default for LineBuffer {
    fn default() -> Self {
        Self::new()
    }
}

/// Adds the lines `range` of `lines` below line `after` of the current buffer, with one flush and
/// open check for all of them (`RS-097`/`RS-130`). Returns how many were added.
pub fn append_current_lines(
    after: i32,
    lines: &impl TerminatedLines,
    range: core::ops::Range<usize>,
) -> usize {
    let Some(mut buf) = current_live_mut().filter(|_| !range.is_empty()) else {
        return 0;
    };
    if !ensure_open(&mut buf) || after > lines_mut(&mut buf).count() {
        return 0;
    }
    if lines_mut(&mut buf).number != 0 {
        ml_flush_live(&mut buf, false);
    }
    if let Some(added) = append_lines_at_once(&mut buf, after, lines, range.clone()) {
        return added;
    }
    let mut built = LineBuffer::new();
    (after..)
        .zip(range)
        .take_while(|&(n, index)| {
            let line = lines.terminated(index, &mut built);
            assert_eq!(line.last(), Some(&0), "a line ends with its NUL");
            ml_append_live(&mut buf, n, line, 0) != 0
        })
        .count()
}

/// Adds the lines `range` of `lines` below line `after` in one operation, and returns how many.
/// `None` if the text of `buf` is in data blocks, which take their lines one by one.
pub fn append_lines_at_once(
    buf: &mut LiveBufferMut<'_>,
    after: i32,
    lines: &(impl TerminatedLines + ?Sized),
    range: core::ops::Range<usize>,
) -> Option<usize> {
    if !is_large_file(buf) {
        return None;
    }
    if after > lines_mut(buf).count() {
        return Some(0);
    }
    if lowest() != 0 && lowest() > after {
        set_lowest(after + 1);
    }
    ml_flush_live(buf, false);
    Some(append_large_file_lines(buf, after, lines, range) as usize)
}

fn ml_append_flush_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    if n > lines_mut(buf).count() {
        return 0;
    }
    if lines_mut(buf).number != 0 {
        ml_flush_live(buf, false);
    }
    ml_append_live(buf, n, text, flags)
}

/// Puts `text` behind line `n` of a buffer that has lines; false when there is no such line.
pub(crate) fn append_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &CStr) -> bool {
    lines_mut(buf).file.is_some() && ml_append_flush_live(buf, n, text.to_bytes_with_nul(), 0) != 0
}

/// # Safety
/// Current-buffer globals remain live through open/flush callbacks; input survives those callbacks.
pub unsafe extern "C-unwind" fn reovim_ml_append_current(
    n: i32,
    text: *mut u8,
    mut len: usize,
    flags: i32,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    let (mut buf, slice) = unsafe {
        let Some(mut buf) = current_live_mut() else {
            return 0;
        };
        if lines_mut(&mut buf).file.is_none() && reovim_upcall_l2_ml_open_buffer() == 0 {
            return 0;
        }
        if len == 0 {
            len = string_len(text) + 1;
        }
        (buf, core::slice::from_raw_parts(text, len))
    };
    ml_append_flush_live(&mut buf, n, slice, flags)
}
/// Adds `text`, which holds no NUL, as a line below line `n` of the current buffer. False when
/// that is not possible.
pub fn append_current_line(n: i32, text: &[u8]) -> bool {
    let mut line = Vec::with_capacity(text.len() + 1);
    line.extend_from_slice(text);
    line.push(0);
    append_current_terminated(n, &line)
}
/// Like [`append_current_line`] for a `line` that already ends with its NUL: no copy is made.
pub fn append_current_terminated(n: i32, line: &[u8]) -> bool {
    assert_eq!(line.last(), Some(&0), "a line ends with its NUL");
    let Some(mut buf) = current_live_mut() else {
        return false;
    };
    ensure_open(&mut buf) && ml_append_flush_live(&mut buf, n, line, 0) != 0
}
/// # Safety
/// Buffer and text obey the append controller's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_append_buffer(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: usize,
    newfile: bool,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    let (mut buf, slice) = unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if lines_mut(&mut buf).file.is_none() {
            return 0;
        }
        if len == 0 {
            len = string_len(text) + 1;
        }
        (buf, core::slice::from_raw_parts(text, len))
    };
    ml_append_flush_live(&mut buf, n, slice, i32::from(newfile))
}
/// Deletes line `n` of the current buffer; 0 when there is no such line.
pub extern "C-unwind" fn reovim_ml_delete_current(n: i32, flags: i32) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_flush_live(&mut buf, false);
    if n < 1 || n > lines_mut(&mut buf).count() {
        return 0;
    }
    ml_delete_live(&mut buf, n, flags)
}
/// # Safety
/// Buffer and flags obey Native delete ownership; flush may update buffer cache fields.
pub unsafe extern "C-unwind" fn reovim_ml_delete_buffer(
    b: *mut c_void,
    n: i32,
    message: bool,
) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    ml_flush_live(&mut buf, false);
    ml_delete_live(&mut buf, n, i32::from(message))
}
/// Moves `pos` to the next character: 1 when it went to the next line, 2 when it reached the
/// end of its line, -1 at the end of the buffer, else 0.
pub extern "C-unwind" fn reovim_ml_increment(pos: &mut Position) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return -1;
    };
    if pos.col != i32::MAX && pos.col >= 0 {
        let col = pos.col as usize;
        let line = ml_get_line_with_nul(&mut buf, pos.line);
        if let Some(rest) = line.get(col..).filter(|rest| rest.len() > 1) {
            // SAFETY: `rest` ends with the line's NUL, so it is a C string.
            let len = unsafe { reovim_upcall_l3_utfc_ptr2len(rest.as_ptr()) };
            pos.col += len;
            return if len as usize >= rest.len() - 1 { 2 } else { 0 };
        }
    }
    if pos.line != lines_mut(&mut buf).count() {
        pos.col = 0;
        pos.line += 1;
        pos.extra = 0;
        1
    } else {
        -1
    }
}
/// [`reovim_ml_increment`] that does not stop at the end of a line.
pub extern "C-unwind" fn reovim_ml_increment_skip(pos: &mut Position) -> i32 {
    let r = reovim_ml_increment(pos);
    if r >= 1 && pos.col != 0 {
        reovim_ml_increment(pos)
    } else {
        r
    }
}
/// Moves `pos` to the previous character: 1 when it went to the previous line, -1 at the start
/// of the buffer, else 0.
pub extern "C-unwind" fn reovim_ml_decrement(pos: &mut Position) -> i32 {
    pos.extra = 0;
    let result = if pos.col == i32::MAX {
        0
    } else if pos.col > 0 {
        pos.col -= 1;
        0
    } else if pos.line > 1 {
        pos.line -= 1;
        1
    } else {
        return -1;
    };
    let Some(mut buf) = current_live_mut() else {
        return -1;
    };
    if pos.col == i32::MAX || result == 1 {
        pos.col = ml_get_length_live(&mut buf, pos.line);
    }
    let line = ml_get_line_with_nul(&mut buf, pos.line);
    if let Some(rest) = line.get(pos.col as usize..).filter(|rest| !rest.is_empty()) {
        pos.col -= head_offset(line, line.len() - rest.len());
    }
    result
}
/// [`reovim_ml_decrement`] that does not stop at the end of a line.
pub extern "C-unwind" fn reovim_ml_decrement_skip(pos: &mut Position) -> i32 {
    let r = reovim_ml_decrement(pos);
    if r == 1 && pos.col != 0 {
        reovim_ml_decrement(pos)
    } else {
        r
    }
}

/// Bulk-appends `\n`-terminated lines from `body` into a freshly opened empty
/// current buffer (`from == 0`, `newfile == true`, no lines).
///
/// Packs lines directly into the locked `DataBlock` for the common case (~98.5%
/// of lines) and delegates block-boundary and multi-page lines to
/// `ml_append_live`, preserving all `PointerBlock`, `ml_stack`, `chunks`,
/// and `B_PREV_LINE_COUNT` invariants.
///
/// Returns `Some((lines_appended, consumed_bytes))` on success, or `None` if
/// preconditions do not hold (caller falls back to the streaming reader).
///
pub fn ml_append_bulk_current(
    body: &[u8],
    is_dos: bool,
    mut hash: Option<&mut reovim_base::sha256::Context>,
) -> Option<(i32, usize)> {
    let mut buf = current_live_mut()?;
    {
        let l = lines_mut(&mut buf);
        if l.file.is_none() || l.count() != 1 || !l.has_no_lines() || l.chunk_count == -1 {
            return None;
        }
    }
    bump_edit_generation();
    let Some(first_nl_pos) = body.iter().position(|&byte| byte == b'\n') else {
        return Some((0, 0));
    };
    let first_len = if is_dos && first_nl_pos > 0 && body[first_nl_pos - 1] == b'\r' {
        first_nl_pos - 1
    } else {
        first_nl_pos
    };
    let mut handle = ml_find_live(&mut buf, 1, 0x13)?;
    {
        let mut db = lines_mut(&mut buf).data_block(handle)?;
        let initial_free = db.end().wrapping_sub(DATA_HEADER_BYTES as u32);
        if (first_len as u64).saturating_add(5) > u64::from(initial_free) {
            return None;
        }
        db.set_start(db.end());
        db.set_free(initial_free);
        db.set_count(0);
    }
    if lowest() != 0 && lowest() > 0 {
        set_lowest(1);
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, 1);
    }
    let (mut l_high, mut l_added) = {
        let l = lines_mut(&mut buf);
        l.set_cache(CacheFlags::BLOCK_DIRTY);
        l.filled(0);
        l.high = l.low - 1;
        l.added = -1;
        l.chunk_count = 0;
        l.chunks = Some(Box::new(ChunkIndex::new(Extent::default())));
        (l.high, l.added)
    };
    let mut l_count = 0i32;
    let mut pos = 0usize;
    let mut stack_buf = [0u8; 4096];

    loop {
        let overflow: Option<(usize, usize)> = {
            let mut db = lines_mut(&mut buf).data_block(handle)?;
            let mut d_start = db.start();
            let mut d_free = db.free();
            let mut d_count = db.count();
            let mut added = Extent::default();
            let mut pending_overflow = None;
            while pos < body.len() {
                let Some(rel_nl) = body[pos..].iter().position(|&byte| byte == b'\n') else {
                    break;
                };
                let nl_pos = pos + rel_nl;
                let line_end = if is_dos && nl_pos > pos && body[nl_pos - 1] == b'\r' {
                    nl_pos - 1
                } else {
                    nl_pos
                };
                let line_len = line_end - pos;
                let len = line_len + 1;
                let needed = len + 4;
                if (needed as u64) <= u64::from(d_free) {
                    d_start -= len as u32;
                    d_free -= needed as u32;
                    db.set_index(d_count, d_start);
                    let rel = d_start as usize - DATA_HEADER_BYTES;
                    db.body[rel..rel + line_len].copy_from_slice(&body[pos..line_end]);
                    db.body[rel + line_len] = 0;
                    if let Some(h) = hash.as_deref_mut() {
                        sha256_update(h, &db.body[rel..rel + len]);
                    }
                    d_count += 1;
                    l_count += 1;
                    l_high += 1;
                    l_added += 1;
                    added += Extent::new(1, len as i64);
                    pos = nl_pos + 1;
                } else {
                    pending_overflow = Some((nl_pos, line_end));
                    break;
                }
            }
            db.set_start(d_start);
            db.set_free(d_free);
            db.set_count(d_count as i64);
            if let Some(chunks) = &mut lines_mut(&mut buf).chunks {
                chunks.append(added);
            }
            pending_overflow
        };

        let Some((nl_pos, line_end)) = overflow else {
            break;
        };
        let line_len = line_end - pos;
        let len = line_len + 1;
        {
            let l = lines_mut(&mut buf);
            l.filled(l_count);
            l.high = l_high;
            l.added = l_added;
            l.set_cache(CacheFlags::BLOCK_DIRTY);
        }

        let mut heap_buf = Vec::new();
        let line_slice: &[u8] = if len <= stack_buf.len() {
            stack_buf[..line_len].copy_from_slice(&body[pos..line_end]);
            stack_buf[line_len] = 0;
            &stack_buf[..len]
        } else {
            heap_buf.reserve_exact(len);
            heap_buf.extend_from_slice(&body[pos..line_end]);
            heap_buf.push(0);
            &heap_buf
        };
        if ml_append_live(&mut buf, l_count, line_slice, 1) == 0 {
            return None;
        }
        if let Some(h) = hash.as_deref_mut() {
            sha256_update(h, line_slice);
        }
        l_count += 1;
        handle = ml_find_live(&mut buf, l_count, 0x13)?;
        l_high = lines_mut(&mut buf).high;
        l_added = lines_mut(&mut buf).added;
        pos = nl_pos + 1;
    }

    {
        let l = lines_mut(&mut buf);
        l.filled(l_count);
        l.high = l_high;
        l.added = l_added;
        l.set_cache(CacheFlags::BLOCK_DIRTY);
    }

    if ml_append_live(&mut buf, l_count, b"\0", 1) == 0 {
        return None;
    }
    Some((l_count, pos))
}

/// Attaches a streaming-indexed `LargeFileStore` to the current empty buffer (`WS-S1`).
///
/// Matches `ml_append_bulk_current`'s post-condition: `line_count + 1` lines (including the
/// trailing empty placeholder line removed by `readfile` after handling any `tail`).
///
pub fn ml_attach_large_file_current(idx: crate::large_file::IndexedFile) -> Option<i32> {
    let mut buf = current_live_mut()?;
    {
        let l = lines_mut(&mut buf);
        if l.file.is_none() || l.count() != 1 || !l.has_no_lines() {
            return None;
        }
    }
    bump_edit_generation();
    // Unlocks the data block.
    ml_find_live(&mut buf, 0, 2);
    if let Some(file) = &mut lines_mut(&mut buf).file {
        file.free_text_blocks();
    }
    let line_count = crate::large_file::attach(buf.as_ref(), idx);
    let l = lines_mut(&mut buf);
    l.filled(line_count + 1);
    l.set_cache(CacheFlags::BLOCK_DIRTY);
    l.number = 0;
    l.drop_chunks();
    Some(line_count)
}

#[cfg(test)]
mod tests {
    use super::{
        DATA, DATA_HEADER_BYTES, DataBlock, DataHeader, ENTRY_BYTES, Entry, LineBuffer,
        LockedDataBlock, LockedPointerBlock, NewDataSize, POINTER, POINTER_HEADER_BYTES,
        PointerBlock, PointerHeader, new_data_block, new_pointer_block,
    };
    use crate::memfile::{MemFile, OpenMode};
    use core::mem::offset_of;

    fn memory_file() -> MemFile {
        MemFile::open(None, OpenMode::Create).unwrap()
    }

    #[test]
    fn a_line_buffer_ends_every_text_with_a_nul() {
        let mut buffer = LineBuffer::new();
        for length in [0, 5, 127, 128, 300, 3, 0] {
            let mut line = vec![b'x'; length];
            assert_eq!(buffer.terminate(&line).split_last(), Some((&0, &line[..])));
            line.push(0);
            assert_eq!(buffer.terminate(&line[..length]), line);
        }
    }

    #[test]
    fn headers_and_entries_have_the_layout_of_the_c_structs() {
        assert_eq!(
            (DATA_HEADER_BYTES, POINTER_HEADER_BYTES, ENTRY_BYTES),
            (24, 8, 24)
        );
        let data = DataHeader {
            id: DATA,
            free: 0x0102_0304,
            start: 0x0506_0708,
            end: 0x090a_0b0c,
            count: -2,
        };
        let mut bytes = [0xee; DATA_HEADER_BYTES];
        data.write(&mut bytes);
        assert_eq!(DataHeader::read(&bytes), Some(data));
        let mut expected = [0xee; DATA_HEADER_BYTES];
        expected[offset_of!(DataBlock, id)..][..2].copy_from_slice(&DATA.to_ne_bytes());
        expected[offset_of!(DataBlock, free)..][..4].copy_from_slice(&data.free.to_ne_bytes());
        expected[offset_of!(DataBlock, start)..][..4].copy_from_slice(&data.start.to_ne_bytes());
        expected[offset_of!(DataBlock, end)..][..4].copy_from_slice(&data.end.to_ne_bytes());
        expected[offset_of!(DataBlock, count)..][..8].copy_from_slice(&data.count.to_ne_bytes());
        // The two bytes behind `id` are padding and stay.
        assert_eq!(bytes, expected);
        assert_eq!(bytes[2..4], [0xee; 2]);

        let pointer = PointerHeader {
            id: POINTER,
            count: 3,
            maximum: 170,
        };
        let mut bytes = [0xee; POINTER_HEADER_BYTES];
        pointer.write(&mut bytes);
        assert_eq!(PointerHeader::read(&bytes), Some(pointer));
        assert_eq!(
            bytes[offset_of!(PointerBlock, count)..][..2],
            3u16.to_ne_bytes()
        );
        assert_eq!(
            bytes[offset_of!(PointerBlock, maximum)..][..2],
            170u16.to_ne_bytes()
        );
        assert_eq!(bytes[6..], [0xee; 2]);

        let mut bytes = [0xee; ENTRY_BYTES];
        Entry {
            number: -7,
            count: 11,
            old_line: 12,
            pages: 13,
        }
        .write(&mut bytes);
        assert_eq!(
            bytes[offset_of!(Entry, number)..][..8],
            (-7i64).to_ne_bytes()
        );
        assert_eq!(bytes[offset_of!(Entry, count)..][..4], 11i32.to_ne_bytes());
        assert_eq!(
            bytes[offset_of!(Entry, old_line)..][..4],
            12i32.to_ne_bytes()
        );
        assert_eq!(bytes[offset_of!(Entry, pages)..][..4], 13i32.to_ne_bytes());
        assert_eq!(bytes[20..], [0xee; 4]);
        let entry = Entry::read(&bytes);
        assert_eq!(
            (entry.number, entry.count, entry.old_line, entry.pages),
            (-7, 11, 12, 13)
        );
    }

    #[test]
    fn new_blocks_hold_lines_and_entries() {
        let mut file = memory_file();
        let id = new_data_block(&mut file, true, NewDataSize::MinBytes(5000));
        let block = file.block_mut(id);
        assert_eq!((block.number().0, block.pages()), (-1, 2));
        let mut data = LockedDataBlock::new(block).unwrap();
        assert_eq!((data.start(), data.end(), data.free()), (8192, 8192, 8168));
        data.insert_line_at(0, -1, b"two\0", false);
        data.insert_line_at(1, -1, b"one\0", true);
        assert_eq!((data.count(), data.free()), (2, 8168 - 16));
        assert_eq!(
            (data.line_bytes(0), data.line_bytes(1)),
            (&b"one\0"[..], &b"two\0"[..])
        );
        assert!(data.is_marked(0) && !data.is_marked(1));
        assert_eq!(
            data.replace_in_place(2, 0, b"longer", true),
            Some((8185, 3))
        );
        assert_eq!(
            (data.line_bytes(0), data.line_bytes(1)),
            (&b"longer\0"[..], &b"two\0"[..])
        );
        data.delete_range_at(2, 0, 1, 7);
        assert_eq!((data.count(), data.line_bytes(0)), (1, &b"two\0"[..]));

        let id = new_pointer_block(&mut file);
        let mut pointer = LockedPointerBlock::new(file.block_mut(id)).unwrap();
        assert_eq!((pointer.count, pointer.entries.len()), (0, 170));
        pointer.set_count(1);
        pointer.update_active(0, |entry| entry.count = 9);
        let header = PointerHeader::read(file.block(id).data()).unwrap();
        assert_eq!((header.id, header.count, header.maximum), (POINTER, 1, 170));
        let pointer = LockedPointerBlock::new(file.block_mut(id)).unwrap();
        assert_eq!(
            super::find_pointer_entry(pointer.active(), 1, 9),
            Some((0, 1, 9))
        );
        assert_eq!(super::find_pointer_entry(pointer.active(), 1, 10), None);
    }

    #[test]
    fn corrupt_blocks_are_refused() {
        let mut file = memory_file();
        let id = new_data_block(&mut file, false, NewDataSize::Pages(1));
        let good = DataHeader::read(file.block(id).data()).unwrap();
        let mut accepts = |header: DataHeader| {
            header.write(file.block_mut(id).data_mut());
            LockedDataBlock::new(file.block_mut(id)).is_some()
        };
        assert!(accepts(good));
        assert!(!accepts(DataHeader {
            id: POINTER,
            ..good
        }));
        assert!(!accepts(DataHeader { id: 0, ..good }));
        assert!(!accepts(DataHeader { end: 4097, ..good }));
        assert!(!accepts(DataHeader { end: 23, ..good }));

        let id = new_pointer_block(&mut file);
        let good = PointerHeader::read(file.block(id).data()).unwrap();
        let mut accepts = |header: PointerHeader| {
            header.write(file.block_mut(id).data_mut());
            LockedPointerBlock::new(file.block_mut(id)).is_some()
        };
        assert!(accepts(good));
        assert!(!accepts(PointerHeader { id: DATA, ..good }));
        assert!(!accepts(PointerHeader {
            maximum: 171,
            ..good
        }));
        assert!(!accepts(PointerHeader { count: 171, ..good }));

        assert_eq!(DataHeader::read(&[0; DATA_HEADER_BYTES - 1]), None);
        assert_eq!(PointerHeader::read(&[0; POINTER_HEADER_BYTES - 1]), None);
    }

    fn cached_lines(count: i32, number: i32, open: bool) -> super::Lines {
        super::Lines::cached(count, number, open.then(|| Box::new(memory_file())))
    }

    #[test]
    fn zero_block_keeps_its_place_in_block_0() {
        use super::{ZERO_BLOCK_BYTES, ZeroBlock};
        assert_eq!(ZERO_BLOCK_BYTES, 1024);
        let mut raw = [0xEE_u8; ZERO_BLOCK_BYTES + 8];
        raw[..2].copy_from_slice(b"b0");
        raw[2..12].copy_from_slice(b"VIM 9.0\0\0\0");
        raw[24..28].copy_from_slice(&4242_u32.to_le_bytes());
        raw[68..73].copy_from_slice(b"host\0");
        raw[108..116].copy_from_slice(b"/tmp/ab\0");
        raw[1006] = 6;
        raw[1008..1016].copy_from_slice(&0x3031_3233_i64.to_ne_bytes());
        raw[1016..1020].copy_from_slice(&0x2021_2223_i32.to_ne_bytes());
        raw[1020..1022].copy_from_slice(&0x1213_i16.to_ne_bytes());
        raw[1022] = 0x55;

        let zero = ZeroBlock::read(&raw).unwrap();
        assert_eq!(zero.id, *b"b0");
        assert_eq!(u32::from_le_bytes(zero.pid), 4242);
        assert_eq!(&zero.hostname[..5], b"host\0");
        assert_eq!(&zero.filename[..8], b"/tmp/ab\0");
        assert_eq!(zero.filename[898], 6);
        assert_eq!(super::zero_block_magic_wrong(&zero), 0);

        // The writer puts every field back and touches neither the padding nor the rest.
        let mut written = [0xEE_u8; ZERO_BLOCK_BYTES + 8];
        zero.write(&mut written);
        assert_eq!(written, raw);
        assert!(ZeroBlock::read(&raw[..ZERO_BLOCK_BYTES - 1]).is_none());
    }

    #[test]
    fn first_blocks_hold_one_empty_line() {
        let mut file = memory_file();
        file.new_block(false, 1);
        assert_eq!(super::add_first_blocks(&mut file), Ok(()));
        let pointer = file.find(super::BlockNr(1)).unwrap();
        let entries: Vec<_> = super::LockedPointerBlock::new(file.block_mut(pointer))
            .unwrap()
            .active_entries()
            .map(|e| (e.number, e.count, e.old_line, e.pages))
            .collect();
        assert_eq!(entries, [(2, 1, 1, 1)]);
        let data = file.find(super::BlockNr(2)).unwrap();
        let end = file.page_size();
        let block = super::LockedDataBlock::new(file.block_mut(data)).unwrap();
        assert_eq!((block.count(), block.start()), (1, end - 1));
        assert_eq!(block.free(), end - 5 - super::DATA_HEADER_BYTES as u32);
        assert_eq!(block.line_bytes(0), b"\0");

        // Without block 0 the numbers are wrong.
        assert_eq!(
            super::add_first_blocks(&mut memory_file()),
            Err(super::FirstBlock::Pointer)
        );
    }

    /// A buffer of 20 data blocks with 5 lines each, below a root and two pointer blocks. The data
    /// blocks are named by the negative numbers of a file that was just read.
    fn tree_of_100_lines() -> super::Lines {
        let mut file = MemFile::open(None, OpenMode::Create).expect("a file in memory");
        super::new_data_block(&mut file, false, NewDataSize::Pages(1));
        let root = super::new_pointer_block(&mut file);
        for half in 0..2 {
            let node = super::new_pointer_block(&mut file);
            for index in 0..10 {
                let block = super::new_data_block(&mut file, true, NewDataSize::Pages(1));
                let child = super::Child {
                    number: file.block(block).number().0,
                    lines: 5,
                    pages: 1,
                };
                let mut node = LockedPointerBlock::new(file.block_mut(node)).unwrap();
                node.set_count(index + 1);
                node.point_to(index, child, 0);
            }
            let child = super::Child {
                number: file.block(node).number().0,
                lines: 50,
                pages: 1,
            };
            let mut root = LockedPointerBlock::new(file.block_mut(root)).unwrap();
            root.set_count(half + 1);
            root.point_to(half, child, 0);
        }
        let mut lines = cached_lines(1, 0, false);
        lines.filled(100);
        lines.file = Some(Box::new(file));
        lines
    }

    fn counts_above(lines: &mut super::Lines) -> Vec<i32> {
        let file = lines.file.as_deref_mut().unwrap();
        let mut counts = Vec::new();
        for number in 1..=3 {
            let id = file.find(super::BlockNr(number)).unwrap();
            let node = LockedPointerBlock::new(file.block_mut(id)).unwrap();
            counts.extend(node.active_entries().map(|entry| entry.count));
        }
        counts
    }

    #[test]
    fn every_line_is_found_from_the_root_and_from_the_last_way() {
        let mut lines = tree_of_100_lines();
        for n in (1..=100).chain((1..=100).rev()).chain([3, 99, 50, 51, 1]) {
            assert!(lines.lock_block_of(n, 0).is_ok());
            assert_eq!(
                (lines.low, lines.high),
                ((n - 1) / 5 * 5 + 1, (n - 1) / 5 * 5 + 5)
            );
            assert_eq!(lines.top, 2);
            assert_eq!(lines.locked_block_of(n, 0), lines.locked);
        }
        let past_the_end = lines.lock_block_of(101, 0);
        assert!(matches!(
            past_the_end,
            Err(super::Lost::Broken {
                message: 3,
                value: 1
            })
        ));
        assert_eq!(core::mem::offset_of!(super::Lines, stack), 16);
    }

    #[test]
    fn a_new_line_is_counted_in_every_entry_above_it() {
        let mut lines = tree_of_100_lines();
        let before = counts_above(&mut lines);
        assert!(lines.lock_block_of(72, 1).is_ok());
        assert_eq!((lines.low, lines.high), (71, 76));
        let mut after = before.clone();
        after[1] += 1;
        after[2 + 14] += 1;
        assert_eq!(counts_above(&mut lines), after);
        assert!(lines.count_on_stack(-1).is_ok());
        assert_eq!(counts_above(&mut lines), before);
    }

    #[test]
    fn groups_of_entries_are_passed_like_single_ones() {
        let counts: Vec<i32> = (0..30).map(|i| i % 4).collect();
        let entries: Vec<_> = counts
            .iter()
            .map(|&count| {
                let mut bytes = [0; super::ENTRY_BYTES];
                super::Entry {
                    number: 0,
                    count,
                    old_line: 0,
                    pages: 1,
                }
                .write(&mut bytes);
                bytes
            })
            .collect();
        for line in 1..=counts.iter().sum::<i32>() + 2 {
            let mut low = 1;
            let expected = counts.iter().position(|count| {
                low += count;
                low > line
            });
            let expected = expected.map(|index| (index, low - counts[index], low - 1));
            assert_eq!(super::find_pointer_entry(&entries, 1, line), expected);
        }
    }

    #[test]
    fn the_places_of_the_fields_stay() {
        assert_eq!(core::mem::offset_of!(super::Lines, top), 24);
        assert_eq!(core::mem::offset_of!(super::Lines, locked), 72);
    }

    #[test]
    fn read_cache_hit_matches_ml_get_fast_path_conditions() {
        // Hit: file open, line in range, cached line is the requested one.
        assert!(super::read_cache_hit(&cached_lines(10, 5, true), 5));
        assert!(super::read_cache_hit(&cached_lines(10, 10, true), 10));
        // Line 0 is looked up as line 1.
        assert!(super::read_cache_hit(&cached_lines(10, 1, true), 0));
        // Misses: no memfile, past the last line, a different cached line.
        assert!(!super::read_cache_hit(&cached_lines(10, 5, false), 5,));
        assert!(!super::read_cache_hit(&cached_lines(10, 11, true), 11));
        assert!(!super::read_cache_hit(&cached_lines(10, 4, true), 5));
        assert!(!super::read_cache_hit(&cached_lines(10, 0, true), 0));
    }

    #[test]
    fn cached_line_always_ends_with_its_nul() {
        let mut lines = cached_lines(1, 1, false);
        assert_eq!(
            (lines.cached_line(), lines.cached_text()),
            (&b"\0"[..], &b""[..])
        );
        for text in [&b"\0"[..], b"a\0", b"\xec\x95\x88\0"] {
            let mut owned = text.to_vec();
            lines.text = owned.as_mut_ptr();
            lines.text_length = text.len() as i32;
            assert_eq!(lines.cached_line(), text);
            assert_eq!(lines.cached_text(), &text[..text.len() - 1]);
        }
    }

    #[test]
    fn a_line_is_edited_like_a_vec() {
        let mut line = vec![0];
        let mut want: Vec<u8> = Vec::new();
        let edits: [(usize, usize, &[u8]); 12] = [
            (0, 0, b"hello"),
            (5, 5, b" world"),
            (0, 0, "\u{ac00}".as_bytes()),
            (3, 4, b"J"),
            (4, 9, b""),
            (2, 2, &[b'x'; 300]),
            (10, 290, b"\t"),
            (0, 1, b""),
            (3, usize::MAX, b"tail"),
            (usize::MAX, usize::MAX, b"!"),
            (0, usize::MAX, b""),
            (0, 0, b"again"),
        ];
        for (start, end, with) in edits {
            let len = want.len();
            let range = super::range_in(len, start..end);
            assert!(range.start <= range.end && range.end <= len);
            want.splice(range.clone(), with.iter().copied());
            line.resize(len.max(want.len()) + 1, b'?');
            super::splice_in_place(&mut line, len, range, with);
            line.truncate(want.len() + 1);
            assert_eq!(line.split_last(), Some((&0, &want[..])));
        }
    }

    #[test]
    fn an_edit_of_a_line_moves_nothing_else() {
        let mut line = b"abcdef\0--".to_vec();
        super::splice_in_place(&mut line, 6, 4..4, b"XY");
        assert_eq!(line, b"abcdXYef\0");
        super::splice_in_place(&mut line, 8, 4..6, b"");
        assert_eq!(&line[..7], b"abcdef\0");
        super::splice_in_place(&mut line, 6, 1..2, b"Q");
        assert_eq!(line, b"aQcdef\0f\0");
    }

    #[test]
    fn zero_block_and_codec_helpers() {
        let bytes = super::long_to_le4(0x1234_5678);
        assert_eq!(bytes, [0x78, 0x56, 0x34, 0x12]);
        assert_eq!(super::le4_to_long(bytes), 0x1234_5678);
        assert_eq!(super::bounded_cstr_len(b"abc\0def"), 3);
        assert_eq!(super::bounded_cstr_len(b"abcdef"), 6);

        let z = super::ZeroBlock {
            id: *b"b0",
            version: [0; 10],
            page_size: [0; 4],
            mtime: [0; 4],
            inode: [0; 4],
            pid: [0; 4],
            user: [0; 40],
            hostname: [0; 40],
            filename: [0; 900],
            magic_long: 0x30313233,
            magic_int: 0x20212223,
            magic_short: 0x1213,
            magic_char: 0x55,
        };
        assert!(super::zero_block_has_valid_id(&z));
        assert!(super::zero_block_has_valid_strings(&z));
        assert_eq!(super::zero_block_magic_wrong(&z), 0);
    }

    #[test]
    fn datablock_and_pointer_helpers() {
        // Block end=100, 3 lines: [90..100) (len 10), [75..90) (len 15), [70..75) (len 5)
        let mut idx = [90u32, 75 | super::MARK, 70 | super::MARK];
        assert_eq!(super::datablock_line_span(&idx, 100, 0), (90, 10));
        assert_eq!(super::datablock_line_span(&idx, 100, 1), (75, 15));
        assert_eq!(super::datablock_range_bytes(&idx, 100, 0, 2), 30);
        assert_eq!(super::datablock_pop_first_marked(&mut idx, 0), Some(1));
        assert_eq!(idx[1] & super::MARK, 0);
        assert!(super::datablock_clear_marked(&mut idx, 0));
        assert!(!super::datablock_clear_marked(&mut idx, 0));

        let entries = [
            super::Entry {
                number: 1,
                count: 10,
                old_line: 0,
                pages: 1,
            },
            super::Entry {
                number: 2,
                count: 15,
                old_line: 0,
                pages: 1,
            },
        ]
        .map(|entry| {
            let mut bytes = [0; super::ENTRY_BYTES];
            entry.write(&mut bytes);
            bytes
        });
        assert_eq!(super::find_pointer_entry(&entries, 1, 10), Some((0, 1, 10)));
        assert_eq!(
            super::find_pointer_entry(&entries, 1, 11),
            Some((1, 11, 25))
        );
        assert_eq!(super::find_pointer_entry(&entries, 1, 26), None);

        let stack = [
            super::Stack {
                number: 1,
                low: 1,
                high: 100,
                index: 0,
            },
            super::Stack {
                number: 2,
                low: 1,
                high: 20,
                index: 1,
            },
        ];
        assert_eq!(super::find_stack_level(&stack, 15), Some(1));
        assert_eq!(super::find_stack_level(&stack, 50), Some(0));
        assert_eq!(super::find_stack_level(&stack, 101), None);
    }
}
