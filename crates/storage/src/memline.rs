//! Cached lines and block-tree traversal compose the Rust memfile controller directly.
use crate::chunk_index::{CHUNK_HALF, CHUNK_MAX, ChunkIndex, Extent, Located};
use crate::large_file::{self, Replacements, StoreKey};
use crate::memfile::{Block, BlockId, BlockNr, Dirty, MemFile, Page, SwapError, TextTree};
use crate::upcalls::{reovim_upcall_l2_ml_error, reovim_upcall_l2_ml_open_buffer};
use reovim_base::{
    Position,
    allocation::int_length,
    deleted_text::{DeletedBytes, DeletedCounts, DeletedText},
    mbyte::{cluster_len, head_off},
    sha256::reovim_sha256_update,
    text::{FileFormat, has_dropped_tail, stored_text},
    text_unicode::utflen_slice,
    typed_refs::{LiveBuffer, LiveBufferMut, buf, buffer_file_format},
};

use crate::undo::lines::SavedLines;
use core::{
    cell::Cell,
    ffi::CStr,
    mem,
    ops::{Deref, Range},
    ptr,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
pub use reovim_base::line_cache::{CacheFlags, LineText, Lines};
use reovim_base::line_cache::{EditedLine, Stack, Texts, new_line};
pub(crate) mod text_blocks;

static LOWEST_MARKED: AtomicI32 = AtomicI32::new(0);
static RECURSIVE: AtomicI32 = AtomicI32::new(0);
static FLUSHING: AtomicBool = AtomicBool::new(false);
const MARK: u32 = 1 << 31;
pub const MASK: u32 = !MARK;
pub const DATA: u16 = 0x6461;
pub const POINTER: u16 = 0x7074;
// `buf_T` field offsets (buffer_defs.h).
pub const B_FLUSH_COUNT: usize = 12744;

pub const B_P_FIXEOL: usize = 10384;
pub const B_P_BIN: usize = 10136;
pub const B_P_EOL: usize = 10380;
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
/// `offsetof(buf_T, b_prev_line_count)`.
pub const PREVIOUS_LINES: usize = 12648;

/// Returns a borrowed live mutable view of the current buffer when non-null.
#[inline]
pub(crate) fn current_live_mut<'a>() -> Option<LiveBufferMut<'a>> {
    reovim_base::live_state::current_buffer_mut()
}

/// Sets or clears `ML_EMPTY` on `buf`, returning whether it was set before.
#[inline]
pub fn set_has_no_lines(buf: &mut LiveBufferMut<'_>, empty: bool) -> bool {
    lines(buf).set_no_lines(empty)
}

#[inline]
fn is_large_file(buf: &LiveBufferMut<'_>) -> bool {
    crate::large_file::is_active(buf.as_ref())
}

#[inline]
fn ml_error(kind: i32, buf: &LiveBufferMut<'_>, arg: i64) {
    reovim_upcall_l2_ml_error(kind, buf.as_ref(), arg);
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
pub struct LockedDataBlock<H, B> {
    header: H,
    body: B,
}

/// A data block that is only read: the readers of its lines can hold its page meanwhile.
pub type DataBlockRef<'a> = LockedDataBlock<&'a [u8; DATA_HEADER_BYTES], &'a [u8]>;
/// A data block that is changed.
pub type DataBlockMut<'a> = LockedDataBlock<&'a mut [u8; DATA_HEADER_BYTES], &'a mut [u8]>;

impl<'a> DataBlockRef<'a> {
    /// `None` if the block is not a data block or does not hold what its header says.
    #[inline]
    pub fn new(data: &'a [u8]) -> Option<Self> {
        let header = DataHeader::read(data)?;
        if header.id != DATA {
            return None;
        }
        let (header, body) = data.get(..header.end as usize)?.split_first_chunk()?;
        Some(Self { header, body })
    }

    /// [`LockedDataBlock::line_span`], or `None` when the block does not have line `i` or puts its end in
    /// front of its start.
    #[inline]
    fn checked_line_span(&self, i: usize) -> Option<(usize, usize)> {
        self.body.get(i * 4..i * 4 + 4)?;
        let start = (self.index(i) & MASK) as usize;
        Some((start, self.line_end(i).checked_sub(start)?))
    }
}

impl<'a> DataBlockMut<'a> {
    /// `None` if the block is not a data block or does not hold what its header says.
    #[inline]
    pub fn new(data: &'a mut [u8]) -> Option<Self> {
        let header = DataHeader::read(data)?;
        if header.id != DATA {
            return None;
        }
        let (header, body) = data
            .get_mut(..header.end as usize)?
            .split_first_chunk_mut()?;
        Some(Self { header, body })
    }
}

impl<H: Deref<Target = [u8; DATA_HEADER_BYTES]>, B: Deref<Target = [u8]>> LockedDataBlock<H, B> {
    #[inline]
    fn end(&self) -> u32 {
        (DATA_HEADER_BYTES + self.body.len()) as u32
    }

    #[inline]
    fn free(&self) -> u32 {
        u32::from_ne_bytes(field(&*self.header, mem::offset_of!(DataBlock, free)))
    }

    #[inline]
    fn start(&self) -> u32 {
        u32::from_ne_bytes(field(&*self.header, mem::offset_of!(DataBlock, start)))
    }

    #[inline]
    fn stored_count(&self) -> i64 {
        i64::from_ne_bytes(field(&*self.header, mem::offset_of!(DataBlock, count)))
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

    /// The text of line `i`, up to its first NUL.
    #[inline]
    pub fn text(&self, i: usize) -> &[u8] {
        line_text(self.stored_line(i))
    }

    /// All bytes that are stored for line `i`, with the NUL at the end: a dropped tail is behind another
    /// one. Only storage sees them.
    #[inline]
    fn stored_line(&self, i: usize) -> &[u8] {
        let (start, len) = self.line_span(i);
        let rel = start - DATA_HEADER_BYTES;
        &self.body[rel..rel + len]
    }

    #[inline]
    fn range_bytes(&self, start_index: usize, end_index: usize) -> i32 {
        self.line_end(start_index) as i32 - (self.index(end_index) & MASK) as i32
    }

    #[inline]
    fn is_marked(&self, i: usize) -> bool {
        self.index(i) & MARK != 0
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
}

impl DataBlockMut<'_> {
    #[inline]
    fn set_free(&mut self, free: u32) {
        self.header[mem::offset_of!(DataBlock, free)..][..4].copy_from_slice(&free.to_ne_bytes());
    }

    #[inline]
    fn set_start(&mut self, start: u32) {
        self.header[mem::offset_of!(DataBlock, start)..][..4].copy_from_slice(&start.to_ne_bytes());
    }

    #[inline]
    fn set_count(&mut self, count: i64) {
        self.header[mem::offset_of!(DataBlock, count)..][..8].copy_from_slice(&count.to_ne_bytes());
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

/// The entries in use of a pointer block that is only read. `None` if it is not one or does not hold
/// what its header says.
#[inline]
pub(crate) fn pointer_entries(data: &[u8]) -> Option<&[[u8; ENTRY_BYTES]]> {
    let PointerHeader { id, count, maximum } = PointerHeader::read(data)?;
    if id != POINTER || count > maximum {
        return None;
    }
    let entries = data.get(POINTER_HEADER_BYTES..)?.as_chunks().0;
    entries
        .get(..usize::from(maximum))?
        .get(..usize::from(count))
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

/// The lines of `buf`.
#[inline(always)]
pub fn lines<'a>(buf: &LiveBufferMut<'a>) -> &'a Lines {
    lines_of(buf.raw().as_live())
}

/// [`lines`] of a buffer that is only read.
#[inline(always)]
pub fn lines_of<'a>(buf: LiveBuffer<'a>) -> &'a Lines {
    buf.cell(buf::MEMLINE)
}

/// Lends the memfile of a loaded buffer to `f`, which must not reach the editor.
#[inline]
pub fn with_buffer_file<R>(buf: LiveBuffer<'_>, f: impl FnOnce(&mut MemFile) -> R) -> Option<R> {
    lines_of(buf).with_file(f)
}

/// Lends data block `id`, which must be locked, to `f`, which only reads it.
#[inline]
pub fn with_data_block<R>(
    lines: &Lines,
    id: BlockId,
    f: impl FnOnce(DataBlockRef<'_>) -> R,
) -> Option<R> {
    lines.with_text_tree(|tree| DataBlockRef::new(tree.block(id).data()).map(f))?
}

/// The page of data block `id`, which must be locked, for a [`DataBlockRef`] that is looked at while the
/// editor is asked for more.
pub fn data_page(lines: &Lines, id: BlockId) -> Option<Page> {
    lines.with_text_tree(|tree| Page::clone(tree.block(id).page()))
}

/// Lends data block `id`, which must be locked, to `f`, which changes it.
#[inline]
fn change_data_block<R>(
    lines: &Lines,
    id: BlockId,
    texts: Texts,
    f: impl FnOnce(DataBlockMut<'_>) -> R,
) -> Option<R> {
    lines.change_block(id, texts, |block| {
        DataBlockMut::new(block.data_mut()).map(f)
    })?
}

/// Lends pointer block `id`, which must be locked, to `f`.
#[inline]
fn with_pointer_block<R>(
    lines: &Lines,
    id: BlockId,
    f: impl FnOnce(LockedPointerBlock<'_>) -> R,
) -> Option<R> {
    lines.with_text_tree(|tree| LockedPointerBlock::new(tree.block_mut(id)).map(f))?
}

/// Lends two pointer blocks, which must be locked, to `f`.
fn change_pointer_blocks<R>(
    lines: &Lines,
    ids: [BlockId; 2],
    f: impl FnOnce([LockedPointerBlock<'_>; 2]) -> R,
) -> Option<R> {
    lines.with_text_tree(|tree| {
        let [left, right] = tree.blocks_mut(ids);
        Some(f([
            LockedPointerBlock::new(left)?,
            LockedPointerBlock::new(right)?,
        ]))
    })?
}

/// Line `n` is `text` from now on, and the cache is the only place that has it.
///
/// A window has its cursor in line 0 until it is first used, and `nvim_put()` can edit there. nvim keeps
/// that text as line 0, which is what an empty cache has, and so forgets it.
fn own_line(buf: &mut LiveBufferMut<'_>, n: i32, text: Page) {
    let lines = lines(buf);
    if n < 1 {
        ml_flush_live(buf, false);
        lines.holds_line();
        return;
    }
    if lines.is_edited() && lines.number() != n {
        ml_flush_live(buf, false);
    }
    lines.own(n, text);
}

/// Puts `with` in place of the bytes `range`, cut to the line, of line `n`. False, and nothing happens,
/// when that is not the edited line.
///
/// Bound: `with` and the text behind `range` are copied, and the whole line only when it outgrows its
/// `Vec` capacity.
fn splice_edited(lines: &Lines, n: i32, range: Range<usize>, with: &[u8]) -> bool {
    lines
        .change_edited(n, |text| {
            // Bytes changed in place left the line its dropped tail; a replacement ends it.
            let stored = &text[..text.len() - 1];
            let len = stored_text(stored).len();
            if len < stored.len() && range.end > len {
                *text = splice_behind_text(stored, range, with);
                text.push(0);
                return;
            }
            let range = range_in(len, range);
            let new_len = len - range.len() + with.len();
            if new_len + 1 > text.len() {
                text.resize(new_len + 1, 0);
            }
            splice_in_place(text, len, range, with);
            text.truncate(new_len + 1);
        })
        .is_some()
}

/// The new line when `range` takes the NUL behind the text of `stored`, or bytes after it: what follows the
/// range is text then, and the line ends at the first NUL that is left, as for `ml_replace()`. Without a NUL.
fn splice_behind_text(stored: &[u8], range: Range<usize>, with: &[u8]) -> Vec<u8> {
    let range = range_in(stored.len(), range);
    let mut line = [&stored[..range.start], with, &stored[range.end..]].concat();
    line.truncate(line_text(&line).len());
    line
}

/// [`splice_edited`] for line `n`, which is `old` and still in its block, or for a line that does not exist
/// (`???`). It is copied once, up to a NUL ([`line_text`]), and the cache has the only copy afterwards.
fn splice_unedited(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    old: LineText,
    range: Range<usize>,
    with: &[u8],
) {
    let text = line_text(&old);
    let line = if text.len() < old.len() && range.end > text.len() {
        new_line(&[&splice_behind_text(&old, range, with)])
    } else {
        let range = range_in(text.len(), range);
        new_line(&[&text[..range.start], with, &text[range.end..]])
    };
    drop(old);
    own_line(buf, n, line);
}

/// The locked block if line `n` is in it; the block then gets `added` lines more.
#[inline]
fn locked_block_of(lines: &Lines, n: i32, added: i32) -> Option<BlockId> {
    let id = lines.locked.get()?;
    if n < lines.low.get() || n > lines.high.get() {
        return None;
    }
    add(&lines.added, added);
    add(&lines.high, added);
    Some(id)
}

#[inline]
fn add(cell: &Cell<i32>, more: i32) {
    cell.set(cell.get() + more);
}

/// Goes down the tree to the data block of line `n` and locks it. The way starts at the lowest
/// block of the last way that has the line, or at the root. `added` lines more are counted in
/// every entry on the way, which then starts at the root.
///
/// Each pointer block on the way costs one look at the block table, one check of its header and
/// one pass over its entries. When this fails, `top` tells how many entries were changed.
fn lock_block_of(lines: &Lines, n: i32, added: i32) -> Result<BlockId, Lost> {
    lines
        .with_tree(|file, stack| lock_in_tree(lines, file, stack, n, added))
        .unwrap_or(Err(Lost::NoBlock))
}

/// The data block of line `n`, which is locked in place of the one that was. `None`, for the
/// caller to do it step by step, when lines are to be counted above the locked block or something is
/// wrong, which is then found and reported again.
#[inline(always)]
fn block_with_line(lines: &Lines, file: &mut TextTree<'_>, n: i32) -> Option<BlockId> {
    match locked_block_of(lines, n, 0) {
        Some(id) => Some(id),
        None => other_block_with_line(lines, file, n),
    }
}

#[inline(never)]
fn other_block_with_line(lines: &Lines, file: &mut TextTree<'_>, n: i32) -> Option<BlockId> {
    if let Some(id) = lines.locked.get() {
        if lines.added.get() != 0 {
            return None;
        }
        file.put(
            id,
            lines.cache_is(CacheFlags::BLOCK_DIRTY),
            lines.cache_is(CacheFlags::BLOCK_POSITIVE),
        )
        .ok()?;
        lines.locked.set(None);
    }
    lines
        .with_stack(|stack| lock_in_tree(lines, file, stack, n, 0))
        .ok()
}

#[inline]
fn lock_in_tree(
    lines: &Lines,
    file: &mut TextTree<'_>,
    stack: &mut Vec<Stack>,
    n: i32,
    added: i32,
) -> Result<BlockId, Lost> {
    let count = lines.count();
    let mut step = Stack {
        number: 1,
        low: 1,
        high: count,
        index: 0,
    };
    let mut top = lines.top.get() as usize;
    let level = (added == 0).then(|| find_stack_level(&stack[..top], n));
    top = 0;
    if let Some(level) = level.flatten() {
        step = stack[level];
        top = level;
    }
    lines.top.set(top as u32);
    let mut pages = 1;
    loop {
        let (id, block) = file
            .fetch(BlockNr(step.number), pages)
            .map_err(Lost::Unreadable)?
            .ok_or(Lost::NoBlock)?;
        step.high += added;
        if DataBlockRef::new(block.data()).is_some() {
            block.lock();
            lines.locked.set(Some(id));
            lines.low.set(step.low);
            lines.high.set(step.high);
            lines.added.set(0);
            lines.clear_cache(CacheFlags::BLOCK_CHANGED);
            return Ok(id);
        }
        let entries = pointer_entries(block.data()).ok_or(Lost::Broken {
            message: 2,
            value: 0,
        })?;
        let Some((index, low, high)) = find_pointer_entry(entries, step.low, n) else {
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
        let entry = Entry::read(&entries[index]);
        if added != 0 {
            if let Some(mut node) = LockedPointerBlock::new(block) {
                node.update(index, |entry| entry.count += added);
            }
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
        match stack.get_mut(top) {
            Some(place) => *place = step,
            None => stack.push(step),
        }
        top += 1;
        lines.top.set(top as u32);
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
fn count_on_stack(lines: &Lines, added: i32) -> Result<(), Lost> {
    let top = lines.top.get() as usize;
    let count = |file: &mut TextTree<'_>, stack: &mut Vec<Stack>| {
        for step in stack[..top].iter_mut().rev() {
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
    };
    lines.with_tree(count).unwrap_or(Err(Lost::NoBlock))
}

/// Writes the edited line over its line in the locked block `id`. Returns how many bytes longer it is
/// than the old one, or `None` if the block has no room for that.
fn store_edited_line(lines: &Lines, id: BlockId, line: &EditedLine) -> Option<i32> {
    let (low, high) = (lines.low.get(), lines.high.get());
    let (count, index) = ((high - low + 1) as usize, (line.number - low) as usize);
    let (_, extra) = change_data_block(lines, id, Texts::Move, |mut block| {
        block.replace_in_place(count, index, line.stored(), false)
    })??;
    lines.set_cache(CacheFlags::BLOCK_CHANGED);
    Some(extra)
}

/// The step `level` of the way down the tree.
fn step(lines: &Lines, level: usize) -> Stack {
    lines.with_stack(|stack| stack[level])
}

fn change_step(lines: &Lines, level: usize, change: impl FnOnce(&mut Stack)) {
    lines.with_stack(|stack| change(&mut stack[level]));
}

/// Locks block `number` of the memfile. A swap file that cannot be read is reported.
#[inline]
pub fn get_block(buf: &mut LiveBufferMut<'_>, number: i64, pages: u32) -> Option<BlockId> {
    let result = if number == 0 {
        lines(buf).with_file(|file| file.get(BlockNr(0), pages))
    } else {
        lines(buf).with_text_tree(|tree| tree.get(BlockNr(number), pages))
    }?;
    result.unwrap_or_else(|error| {
        error.report();
        None
    })
}

/// Unlocks block `id`, or reports that it was not locked.
#[inline]
pub fn put_block(buf: &mut LiveBufferMut<'_>, id: BlockId, dirty: bool, infile: bool) {
    if let Some(Err(error)) = lines(buf).with_file(|file| file.put(id, dirty, infile)) {
        error.report();
    }
}

#[inline]
fn free_block(buf: &mut LiveBufferMut<'_>, id: BlockId) {
    lines(buf).with_text_tree(|tree| tree.free(id));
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
    file.block_mut(id).mark_pointer();
    id
}

/// Makes every pointer block name its blocks by the pages that they have. A block of the original file
/// has a negative number until it is changed. The way down the tree to it takes the page over, but no
/// one may have gone there since.
///
/// Nothing is looked at when there is no such number, and no block of text otherwise.
pub(crate) fn name_pages(tree: &mut TextTree<'_>) {
    if !tree.has_translations() {
        return;
    }
    let pointers: Vec<BlockId> = tree.pointer_blocks().collect();
    let mut old = Vec::new();
    for id in pointers {
        let entries = pointer_entries(tree.block(id).data()).unwrap_or_default();
        old.clear();
        old.extend(
            entries
                .iter()
                .map(|entry| Entry::read(entry).number)
                .enumerate()
                .filter(|&(_, number)| number < 0),
        );
        for &(index, number) in &old {
            let page = tree.translate_delete(BlockNr(number)).0;
            if page == number {
                continue;
            }
            let block = tree.block_mut(id);
            if let Some(mut node) = LockedPointerBlock::new(block) {
                node.update(index, |entry| entry.number = page);
            }
            block.mark_dirty();
            tree.note_change();
        }
        if !tree.has_translations() {
            return;
        }
    }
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
    let mut block = DataBlockMut::new(file.block_mut(data).data_mut()).ok_or(FirstBlock::Data)?;
    block.append_raw_line(0, b"\0", false);
    block.set_count(1);
    Ok(())
}

/// Ends the time in which the changes of `buf` are not written to its swap file.
pub fn allow_sync(buf: &mut LiveBufferMut<'_>) {
    lines(buf).with_file(|file| {
        if file.dirty() == Dirty::NoSync {
            file.set_dirty(Dirty::Yes);
        }
    });
}

/// Takes the memfile out of `buf` and frees what else its memline holds, an edited line too: the buffer
/// is closed.
pub fn take_memfile(buf: &mut LiveBufferMut<'_>) -> Option<Box<MemFile>> {
    let lines = lines(buf);
    let file = lines.replace_file(None)?;
    lines.drop_indexes();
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

/// Line `n`, which stays what it is as long as it is held. Let go of it before the line is changed.
pub fn ml_get_line_bytes(buf: &mut LiveBufferMut<'_>, n: i32) -> LineText {
    read_line(buf.as_ref(), n)
}

/// Lends line `n` with the NUL that ends it to `change`, which keeps its length and must not reach the
/// editor. `None` when there is no such line.
pub fn change_line_bytes<R>(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    change: impl FnOnce(&mut [u8]) -> R,
) -> Option<R> {
    let n = n.max(1);
    let line = read_line(buf.as_ref(), n);
    let lines = lines(buf);
    lines.cached_len(n)?;
    ml_deleted_len_live(buf, &line);
    if is_large_file(buf) && !lines.is_edited() {
        own_line(buf, n, new_line(&[&line]));
        lines.set_cache(CacheFlags::BLOCK_CHANGED);
    }
    drop(line);
    if lines.is_edited() {
        return lines.change_edited(n, |text| change(text));
    }
    // The line is in the cache, but a lookup since it was read can have locked another block.
    let handle = find_in_tree(buf, n, 0x13)?;
    lines.set_cache(CacheFlags::BLOCK_CHANGED);
    let index = (n - lines.low.get()) as usize;
    let changed = change_data_block(lines, handle, Texts::Stay, |block| {
        let (start, len) = block.line_span(index);
        let rel = start - DATA_HEADER_BYTES;
        block.body.get_mut(rel..rel + len).map(change)
    });
    changed?
}

/// The byte offset of the start of line `n`, as the splices of the line give it: 0 when the buffer
/// has no text to count.
pub fn ml_line_start(buf: &mut LiveBufferMut<'_>, n: i32) -> i32 {
    let offset = ml_find_offset_live(buf, n, None, true, 0);
    if offset < 0 && !lines(buf).has_chunks() {
        0
    } else {
        offset
    }
}

/// Computes `operators::get_region_bytecount(start_lnum, end_lnum, 0, end_col)` from cumulative
/// stored-byte offsets (`before_start` = bytes before `start_lnum`, `before_end_inclusive` = bytes
/// through `end_lnum` including its trailing NUL).
#[inline]
pub(crate) fn region_bytes_from_offsets(
    before_start: i64,
    before_end_inclusive: i64,
    end_line_len: i32,
    end_col: i32,
) -> i64 {
    before_end_inclusive - before_start - 1 - i64::from(end_line_len) + i64::from(end_col)
}

/// Byte count of `(start_lnum, 0)..(end_lnum, end_col)` matching `operators::get_region_bytecount`,
/// computed via [`ChunkIndex`] in O(log chunks) instead of walking every line.
/// Returns `None` when the buffer has no active chunk index or has a `++bad=drop` tail so callers
/// can fall back to the line-by-line walk.
pub fn region_line_bytes(
    buf: LiveBuffer<'_>,
    start_lnum: i32,
    end_lnum: i32,
    end_col: i32,
) -> Option<i64> {
    let max_lnum = lines_of(buf).count();
    if start_lnum > max_lnum {
        return Some(0);
    }
    if start_lnum == end_lnum {
        return Some(i64::from(end_col));
    }
    if start_lnum < 1 || end_lnum < start_lnum || end_lnum > max_lnum {
        return None;
    }
    if has_dropped_tail() || crate::large_file::is_active(buf) {
        return None;
    }
    let mut buf_mut = cache_of(buf);
    if lines(&buf_mut).is_edited() {
        ml_flush_live(&mut buf_mut, false);
    }
    let count = lines(&buf_mut).count();
    let total = lines(&buf_mut).with_chunks(|chunks| chunks.total())?;
    if total.lines != count || end_lnum > count {
        return None;
    }
    let before_start = if start_lnum == 1 {
        0
    } else {
        bytes_before_line(&mut buf_mut, start_lnum)?
    };
    let before_end_inclusive = if end_lnum == count {
        total.bytes
    } else {
        bytes_before_line(&mut buf_mut, end_lnum + 1)?
    };
    let end_line_len = buf_line_len(buf, end_lnum);
    Some(region_bytes_from_offsets(
        before_start,
        before_end_inclusive,
        end_line_len,
        end_col,
    ))
}

/// [`ml_get_line_bytes`] for a line that was just read: when there is no such line, the error is not
/// given a second time.
pub(crate) fn ml_line_again(buf: &mut LiveBufferMut<'_>, n: i32) -> LineText {
    let lines = lines(buf);
    if lines.is_open() && n > lines.count() && lines.number() == n {
        return LineText::missing();
    }
    read_line(buf.as_ref(), n)
}

/// Adds line `n`, the first of `coming` ones, to `saved`.
pub(crate) fn save_line(buf: &mut LiveBufferMut<'_>, n: i32, coming: i32, saved: &mut SavedLines) {
    with_buf_line(buf.as_ref(), n, |line| {
        saved.push(line, coming.max(1) as usize);
    });
}

/// Write access to the line cache in `buf`. Every reader of a line needs it, because a line that is
/// not cached replaces the one that is.
#[inline(always)]
fn cache_of(buf: LiveBuffer<'_>) -> LiveBufferMut<'_> {
    buf.to_mut()
}

/// Line `n`, counted: for whoever keeps it while the buffer may change.
#[inline(never)]
pub fn read_line(buf: LiveBuffer<'_>, n: i32) -> LineText {
    let lines = lines_of(buf);
    if let Some(line) = lines.cached(n) {
        return line;
    }
    let line = lend_uncached(buf, n);
    lines.give_back(n, line.clone());
    line
}

/// Line `n`, which is not in the cache or lent already. It is in the cache afterwards and lent to the
/// caller; `???` for a line that does not exist and the empty line of a closed buffer are not.
#[inline(never)]
fn lend_uncached(buf: LiveBuffer<'_>, n: i32) -> LineText {
    let lines = lines_of(buf);
    if !lines.is_open() {
        return LineText::empty();
    }
    if n < 1 {
        // Line 1, but it does not come back under its own number, so it is not lent.
        return read_line(buf, 1);
    }
    if n <= lines.count() && !lines.is_edited() {
        let next_start = next_start(lines, n);
        let line = lines.with_text_tree(|file| {
            let id = block_with_line(lines, file, n)?;
            show_line_of(lines, file, id, n)
        });
        if let Some(line) = line.flatten() {
            remember_next_start(lines, n, next_start);
            return line;
        }
    }
    lend_step_by_step(buf, n)
}

/// Where line `n` starts, if the cache is at the line in front of it and that is known of it. A line whose
/// block was changed since is in the cache without its text; what is known about its place stays.
#[inline]
fn next_start(lines: &Lines, n: i32) -> Option<i32> {
    let start = lines.start_of(n - 1)?;
    (lines.stored_len() > 0 && lines.has_chunks() && !flushing())
        .then(|| start.checked_add(lines.stored_len()))
        .flatten()
}

/// [`lend_uncached`] for all that is not usual: an edited line is flushed, the store of a large file is
/// asked, and what is wrong is reported.
#[inline(never)]
fn lend_step_by_step(buf: LiveBuffer<'_>, n: i32) -> LineText {
    let lines = lines_of(buf);
    let buf = &mut buf.to_mut();
    if n > lines.count() {
        if recursive() == 0 {
            add_recursive(1);
            ml_error(0, buf, i64::from(n));
            add_recursive(-1);
        }
        ml_flush_live(buf, false);
        lines.asked_for_missing(n);
        return LineText::missing();
    }
    let next_start = next_start(lines, n);
    if lines.number() != n {
        ml_flush_live(buf, false);
    } else if lines.is_edited() {
        // Somebody has it now, or its text was hidden.
        lines.show_edited();
        if let Some(line) = lines.lend(n) {
            return line;
        }
    }
    if is_large_file(buf) {
        // The store reuses its pages: no reader but the caller has one.
        return match large_file::get_line(buf.as_ref(), n) {
            Some((page, stored)) => lines
                .show(n, &page, stored)
                .unwrap_or_else(|| lines.show_missing(n)),
            None => lines.show_missing(n),
        };
    }
    let Some(handle) = find_in_tree(buf, n, 0x13) else {
        if recursive() == 0 {
            add_recursive(1);
            ml_error(1, buf, i64::from(n));
            add_recursive(-1);
        }
        return lines.show_missing(n);
    };
    let found = lines.with_text_tree(|file| show_line_of(lines, file, handle, n));
    let Some(line) = found.flatten() else {
        return lines.show_missing(n);
    };
    remember_next_start(lines, n, next_start);
    line
}

/// Line `n` of the locked block `id`, which the cache is at now, and which is lent to the caller.
#[inline(always)]
fn show_line_of(lines: &Lines, file: &TextTree<'_>, id: BlockId, n: i32) -> Option<LineText> {
    let index = (n - lines.low.get()) as usize;
    let block = file.block(id);
    let (start, len) = DataBlockRef::new(block.data())?.checked_line_span(index)?;
    lines.show(n, block.page(), start..start + len)
}

/// The line behind the one that was cached starts where that one ended.
#[inline]
fn remember_next_start(lines: &Lines, n: i32, start: Option<i32>) {
    if let Some(start) = start
        && !flushing()
        && lines.has_chunks()
    {
        lines.remember_start(n, start);
    }
}

/// Lends the text of line `n` of `buf` to `f`, without the NUL that ends it: what `++bad=drop` left
/// behind that NUL is not in it. The line stays what it is while `f` runs, whatever `f` does to the
/// buffer.
#[inline]
pub fn with_buf_line<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    lend_line(buf, n, |line| f(stored_text(line)))
}

/// Lends line `n` to `f`. The line is taken out of the cache for that time, which saves the count of its
/// page; whatever `f` does to the buffer, it goes back only when it still is the line.
#[inline(always)]
fn lend_line<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&LineText) -> R) -> R {
    let lines = lines_of(buf);
    let line = match lines.lend(n) {
        Some(line) => line,
        None => lend_uncached(buf, n),
    };
    let result = f(&line);
    lines.give_back(n, line);
    result
}

/// [`with_buf_line`] with the NUL that ends the line.
#[inline]
pub fn with_buf_line_cstr<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    lend_line(buf, n, |line| {
        f(&line.with_nul()[..=stored_text(line).len()])
    })
}

/// [`with_stored_line`] with the NUL that ends the line.
#[inline]
pub fn with_stored_line_cstr<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    lend_line(buf, n, |line| f(line.with_nul()))
}

/// [`with_buf_line`] with all the bytes of the line, also those behind the NUL that ends its text.
/// For the few that count or give out what is stored, as nvim does with `ml_get_len()`.
#[inline]
pub fn with_stored_line<R>(buf: LiveBuffer<'_>, n: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    lend_line(buf, n, |line| f(line))
}

/// The number of bytes of line `n` that are stored, without its NUL (`ml_get_buf_len()`).
#[inline]
pub fn buf_line_len(buf: LiveBuffer<'_>, n: i32) -> i32 {
    match lines_of(buf).cached_len(n) {
        Some(len) => len,
        None => lend_line(buf, n, |line| line.len() as i32),
    }
}

/// The address of line `n`, for the callers that keep a position in the line over calls which can
/// read the buffer. It is valid until the next line is read, because the cache holds its page; reading
/// through it is unsafe. It is not inlined: the drawing loops that call it once per line would keep
/// their locals farther away.
#[inline(never)]
pub fn buf_line_ptr(buf: LiveBuffer<'_>, n: i32) -> *mut u8 {
    match lines_of(buf).cached_address(n) {
        Some(address) => address,
        None => lend_line(buf, n, LineText::as_c_text),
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

/// Counts a line that goes away as deleted: its text, not what `++bad=drop` left behind it.
fn ml_deleted_len_live(buf: &mut LiveBufferMut<'_>, line: &[u8]) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    let text = stored_text(line);
    let utf_sizes = buf
        .read(buf::DELETED)
        .utf_sizes_wanted()
        .then(|| utflen_slice(text));
    ml_add_deleted(buf, text.len(), utf_sizes);
}

/// Adds one deleted line of `len` bytes, and its (codepoints, UTF-16 units) if they are counted.
fn ml_add_deleted(buf: &mut LiveBufferMut<'_>, len: usize, utf_sizes: Option<(usize, usize)>) {
    let utf_sizes = utf_sizes.map(|(points, units)| (points + 1, units + 1));
    buf.update(buf::DELETED, |deleted| deleted.add(len + 1, utf_sizes));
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
        && let Some(id) = locked_block_of(lines(buf), n, added)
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
    if action & 0x10 != 0
        && added == 0
        && let Some(id) = lines(buf)
            .with_text_tree(|file| block_with_line(lines(buf), file, n))
            .flatten()
    {
        return Some(id);
    }
    if let Some(id) = lines(buf).locked.take() {
        unlock_block(buf, id);
    }
    if action == 2 {
        return None;
    }
    match lock_block_of(lines(buf), n, added) {
        Ok(id) => Some(id),
        Err(lost) => {
            lost.report(buf);
            if added != 0 {
                ml_lineadd_live(buf, -added);
            }
            lines(buf).top.set(0);
            None
        }
    }
}

/// The page of the data block of line `n`, which is locked as by [`ml_find_live`], but nothing is said when
/// it cannot be read or the tree is wrong.
fn find_page_quietly(buf: &mut LiveBufferMut<'_>, n: i32) -> Option<Page> {
    let l = lines(buf);
    if l.added.get() != 0
        && let Some(id) = l.locked.take()
    {
        unlock_block(buf, id);
    }
    let page = l.with_text_tree(|file| {
        let id = block_with_line(l, file, n)?;
        Some(Page::clone(file.block(id).page()))
    });
    let page = page.flatten();
    if page.is_none() {
        l.top.set(0);
    }
    page
}

/// Unlocks the data block `id`, and counts the lines that it got while it was locked above it.
fn unlock_block(buf: &mut LiveBufferMut<'_>, id: BlockId) {
    let l = lines(buf);
    let dirty = l.cache_is(CacheFlags::BLOCK_DIRTY);
    let positive = l.cache_is(CacheFlags::BLOCK_POSITIVE);
    let added = l.added.get();
    put_block(buf, id, dirty, positive);
    if added != 0 {
        ml_lineadd_live(buf, added);
    }
}

fn ml_lineadd_live(buf: &mut LiveBufferMut<'_>, count: i32) {
    if let Err(lost) = count_on_stack(lines(buf), count) {
        lost.report(buf);
    }
}

/// Puts an edited line into the store of its large file.
fn store_large_file_line(buf: &mut LiveBufferMut<'_>, line: &EditedLine) {
    let watched = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
    let counted = (!watched && reovim_base::editor_globals::inhibit_delete_count() == 0)
        .then(|| buf.update(buf::DELETED, DeletedCounts::leave_open));
    let store = StoreKey::of(buf.as_ref());
    let old = large_file::replace_line(store, line.number, line.stored(), watched, counted);
    if let Some(old) = old {
        ml_deleted_len_live(buf, &old);
    }
    let lines = lines(buf);
    lines.set_cache(CacheFlags::BLOCK_CHANGED);
    lines.drop_chunks();
}

/// Flushes an edited line into `LargeFileStore`, so that `large_file::stream_write_fd` observes the
/// latest edit.
pub fn sync_dirty_large_file_line(buf: &mut LiveBufferMut<'_>) {
    if is_large_file(buf) && lines(buf).is_edited() {
        ml_flush_live(buf, false);
    }
}

/// Puts an edited line into its block. This is the only place where the text of the user leaves the
/// cache. When the tree has no line of that number any more, or no block can be read, nvim gives the
/// text up after its message (E320), and so does this.
fn store_edited(buf: &mut LiveBufferMut<'_>, line: &EditedLine) {
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    if is_large_file(buf) {
        store_large_file_line(buf, line);
        return;
    }
    let n = line.number;
    let Some(handle) = find_in_tree(buf, n, 0x13) else {
        ml_error(6, buf, i64::from(n));
        return;
    };
    let lines = lines(buf);
    if let Some(extra) = store_edited_line(lines, handle, line) {
        if extra != 0 {
            update_chunk(buf, n, extra, 3);
        }
        return;
    }
    let index = (n - lines.low.get()) as usize;
    let marked = with_data_block(lines, handle, |db| db.is_marked(index)).unwrap_or(false);
    // The old text goes only when the new one is there; nvim loses both when no block can be made.
    if ml_append_live(buf, n, line.stored(), if marked { 2 } else { 0 }) != 0 {
        ml_delete_live(buf, n, 0);
    }
}

/// Stores the edited line, if there is one, and empties the cache. An error on the way can run code of
/// the user that reads this line, which is still shown, or edits another one, which is stored next:
/// nvim would lose that one. `_noalloc` is C's: nothing here needs the allocator of the editor.
pub fn ml_flush_live(buf: &mut LiveBufferMut<'_>, _noalloc: bool) {
    let lines = lines(buf);
    if !lines.is_edited() {
        lines.forget_line();
        return;
    }
    while let Some(line) = lines.begin_flush() {
        let outer = flushing();
        set_flushing(true);
        store_edited(buf, &line);
        set_flushing(outer);
        if !lines.is_edited() {
            lines.forget_line();
            line.done();
        }
    }
}

/// Starts the replacement of line `n`: another edited line leaves the cache, and the text line `n`
/// has now is counted as deleted. An edited line has it in the cache, its block still holds the
/// text from before the edit, so this must come before the cached text is dropped.
fn ml_begin_replace(buf: &mut LiveBufferMut<'_>, n: i32) {
    if lines(buf).number() != n {
        ml_flush_live(buf, false);
    }
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0 {
        let line = read_line(buf.as_ref(), n);
        ml_deleted_len_live(buf, &line);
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
    let Some(range) = open_for(buf, range) else {
        return false;
    };
    let lines = lines(buf);
    if !(n <= lines.count() && splice_edited(lines, n, range.clone(), with)) {
        // Another edited line leaves the cache here.
        let old = ml_line_again(buf, n);
        splice_unedited(buf, n, old, range, with);
    }
    true
}

/// [`replace_in_line`] that counts the old text of the line as deleted, as `ml_replace()` does, when
/// somebody listens to the buffer; the count reads the whole line only if it needs codepoints.
pub fn splice_line(buf: &mut LiveBufferMut<'_>, n: i32, range: Range<usize>, with: &[u8]) -> bool {
    let Some(range) = open_for(buf, range) else {
        return false;
    };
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
    let edited = lines(buf).is_edited();
    if edited && let Some(line) = lines(buf).edited_line() {
        ml_deleted_len_live(buf, &line);
    }
    edited
}

/// Writes `text` over line `n` in its block. False when the block has no room for it, or when somebody
/// still reads this block: `text` can be a line of it, and the block would have to be copied. The
/// line is then edited in the cache. `ml_begin_replace` ran.
fn ml_replace_in_block(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8]) -> bool {
    let lines = lines(buf);
    // No block holds a line that does not exist: Native only caches the text, and reports it when it
    // flushes.
    if n < 1 || n > lines.count() || is_large_file(buf) {
        return false;
    }
    let Some(handle) = find_in_tree(buf, n, 0x13) else {
        return false;
    };
    let (low, high) = (lines.low.get(), lines.high.get());
    let (count, index) = ((high - low + 1) as usize, (n - low) as usize);
    // The byte offsets start with the first change of the text size that leaves the cache: an edit
    // undone before that leaves none, which line2byte() shows.
    let any_size = lines.has_chunks() || lines.chunks_disabled();
    let stored = lines.rewrite_line(handle, n, |block| {
        let mut block = DataBlockMut::new(block.data_mut())?;
        if !any_size && block.line_span(index).1 != text.len() + 1 {
            return None;
        }
        let (start, extra) = block.replace_in_place(count, index, text, true)?;
        Some((start..start + text.len() + 1, extra))
    });
    let Some(extra) = stored else {
        return false;
    };
    lines.set_cache(CacheFlags::BLOCK_CHANGED);
    lines.holds_line();
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    if extra != 0 {
        update_chunk(buf, n, extra, 3);
    }
    true
}
/// [`replace_line`] for many lines in a row: the text goes to its block at once.
pub fn store_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8]) -> bool {
    let replaced = ml_replace_bytes_live(buf, n, text) != 0;
    if replaced {
        ml_flush_live(buf, false);
    }
    replaced
}

fn ml_mark_live(buf: &mut LiveBufferMut<'_>, n: i32) {
    {
        let l = lines(buf);
        if n < 1 || n > l.count() || !l.is_open() {
            return;
        }
    }
    if lowest() == 0 || lowest() > n {
        set_lowest(n);
    }
    if crate::large_file::set_marked(buf.as_ref(), n, true) {
        lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        return;
    }
    let Some(handle) = ml_find_live(buf, n, 0x13) else {
        return;
    };
    let index = (n - lines(buf).low.get()) as usize;
    change_data_block(lines(buf), handle, Texts::Stay, |mut db| db.set_mark(index));
    lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
}

/// Marks line `n` of the current buffer for `:global`.
pub fn reovim_ml_mark(n: i32) {
    let Some(mut buf) = current_live_mut() else {
        return;
    };
    ml_mark_live(&mut buf, n);
}

fn ml_first_marked_live(buf: &mut LiveBufferMut<'_>) -> i32 {
    if !lines(buf).is_open() {
        return 0;
    }
    let mut n = lowest();
    if n <= 0 {
        return 0;
    }
    if let Some(found) = crate::large_file::pop_first_marked(buf.as_ref(), n.max(1)) {
        if found > 0 {
            lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
            set_lowest(found + 1);
        }
        return found;
    }
    while n <= lines(buf).count() {
        let Some(handle) = ml_find_live(buf, n, 0x13) else {
            return 0;
        };
        let (low, high) = {
            let l = lines(buf);
            (l.low.get(), l.high.get())
        };
        let count = (high - low + 1) as usize;
        let found_idx = change_data_block(lines(buf), handle, Texts::Stay, |mut db| {
            db.pop_first_marked(count, (n - low).max(0) as usize)
        })
        .flatten();
        if let Some(found_idx) = found_idx {
            let found_line = low + found_idx as i32;
            lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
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
    if !lines(buf).is_open() {
        return;
    }
    let mut n = lowest();
    if n <= 0 {
        return;
    }
    if crate::large_file::clear_marked(buf.as_ref()) {
        lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        set_lowest(0);
        return;
    }
    while n <= lines(buf).count() {
        let Some(handle) = ml_find_live(buf, n, 0x13) else {
            return;
        };
        let (low, high) = {
            let l = lines(buf);
            (l.low.get(), l.high.get())
        };
        let count = (high - low + 1) as usize;
        let cleared = change_data_block(lines(buf), handle, Texts::Stay, |mut db| {
            db.clear_marked(count, (n - low).max(0) as usize)
        });
        if cleared == Some(true) {
            lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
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
    reovim_base::live_state::current_buffer().map_or(ptr::null_mut(), |buf| buf_line_ptr(buf, n))
}
pub extern "C-unwind" fn reovim_ml_length(n: i32) -> i32 {
    reovim_base::live_state::current_buffer().map_or(0, |buf| buf_line_len(buf, n))
}
pub extern "C" fn reovim_ml_allocated() -> i32 {
    reovim_base::live_state::current_buffer().map_or(0, |buf| i32::from(buf.cached_line_changed()))
}
/// The text of a stored line, which ends at the first NUL. The last line of a file read with
/// `++bad=drop` can have more bytes: those that were dropped are behind a NUL and count in the
/// length of the line (line2byte()) until something replaces it.
pub fn line_text(line: &[u8]) -> &[u8] {
    &line[..memchr::memchr(0, line).unwrap_or(line.len())]
}

/// Replaces line `n` of the current buffer by `text`, which holds no NUL (`line_text`). False when
/// there is no such line.
#[inline]
pub fn replace_current_line(n: i32, text: &[u8]) -> bool {
    replace_same_len_in_place(n, text)
        || current_live_mut().is_some_and(|mut buf| ml_replace_bytes_live(&mut buf, n, text) != 0)
}

/// Whether `buf` has lines to replace. A buffer without them, at startup or after it was unloaded, is
/// opened when it is the current one; the line cache and block stack of a closed one are freed memory.
fn ensure_open(buf: &mut LiveBufferMut<'_>) -> bool {
    lines(buf).is_open() || (reovim_upcall_l2_ml_open_buffer() != 0 && lines(buf).is_open())
}

/// [`ensure_open`] for a change of the bytes `range` of a line, and the bytes to change then. The caller
/// took its range from the empty line that a buffer without lines shows. When the buffer reads its file
/// now, the change replaces the whole line that it finds there, as `ml_replace()` does.
fn open_for(buf: &mut LiveBufferMut<'_>, range: Range<usize>) -> Option<Range<usize>> {
    if lines(buf).is_open() {
        return Some(range);
    }
    ensure_open(buf).then_some(0..usize::MAX)
}

/// Makes `text` line `n` of a buffer that mirrors something else (a terminal screen). A line that
/// has this text already is not written again, but it is a line of the buffer from now on.
pub fn ml_mirror_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8]) {
    // Replacement counts the old bytes and Unicode lengths for attached listeners.
    let counted = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
    if !counted && with_buf_line(buf.as_ref(), n, |line| line == text) {
        lines(buf).holds_line();
    } else {
        ml_replace_bytes_live(buf, n, text);
    }
}

/// An undo went back to the state in which the buffer had no lines, unless something else left a
/// line with text.
pub fn ml_undone_to_no_lines(buf: &mut LiveBufferMut<'_>) {
    if lines(buf).count() == 1 && with_buf_line(buf.as_ref(), 1, <[u8]>::is_empty) {
        lines(buf).lost_last_line();
    }
}

/// The buffer forgets its lines and its memfile, which another buffer owns now.
pub fn ml_forget_lines(buf: &mut LiveBufferMut<'_>) {
    let lines = lines(buf);
    lines.replace_file(None);
    lines.open_without_lines();
}

/// The memline of the buffer was closed: it is not loaded and holds no line at all.
pub fn ml_unloaded(buf: &mut LiveBufferMut<'_>) {
    lines(buf).unload();
}

/// The buffer that was closed gets lines again soon: until then user code finds one empty line.
pub fn ml_loads_again(buf: &mut LiveBufferMut<'_>) {
    lines(buf).load_again();
}

fn ml_replace_bytes_live(buf: &mut LiveBufferMut<'_>, n: i32, bytes: &[u8]) -> i32 {
    if !ensure_open(buf) {
        return 0;
    }
    ml_begin_replace(buf, n);
    if !ml_replace_in_block(buf, n, bytes) {
        own_line(buf, n, new_line(&[bytes]));
    }
    1
}

/// Overwrites line `n` in place inside its memline data block when its byte length is unchanged, it is
/// not edited, nobody else reads the block and no `on_bytes` update callbacks are active.
/// Returns `true` if replaced in place, `false` if the caller should fall back to `ml_replace`.
fn replace_same_len_in_place(n: i32, new_bytes: &[u8]) -> bool {
    let Some(mut buf) = current_live_mut() else {
        return false;
    };
    let lines = lines(&buf);
    if lines.number() != n
        || lines.is_edited()
        || !lines.is_open()
        || lines.stored_len() != int_length(new_bytes.len() + 1)
        || buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0
    {
        return false;
    }
    let Some(handle) = ml_find_live(&mut buf, n, 0x13) else {
        return false;
    };
    let index = (n - lines.low.get()) as usize;
    let stored = lines.rewrite_line(handle, n, |block| {
        let block = DataBlockMut::new(block.data_mut())?;
        let (start, len) = block.line_span(index);
        let rel = start - DATA_HEADER_BYTES;
        let old = block.body.get_mut(rel..rel + len)?;
        let (_, text) = old
            .split_last_mut()
            .filter(|(_, text)| text.len() == new_bytes.len())?;
        text.copy_from_slice(new_bytes);
        Some((start..start + len, ()))
    });
    if stored.is_none() {
        return false;
    }
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    lines.holds_line();
    lines.set_cache(CacheFlags::BLOCK_CHANGED);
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
        let count = lines_of(buf.as_ref()).count();
        buf.write(buf::PREV_LINE_COUNT, count);
    }
    let l = lines_of(buf.as_ref());
    l.set_cache(CacheFlags::BLOCK_CHANGED);
    l.lines_added(added);
    l.forget_line();
    l.drop_chunks();
    added
}

fn ml_append_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    let len = int_length(text.len());
    {
        let l = lines(buf);
        if n > l.count() || !l.is_open() {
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
    let mut index = if n == 0 { -1 } else { n - lines(buf).low.get() };
    let mut count = {
        let l = lines(buf);
        l.high.get() - l.low.get()
    };
    let marked = flags & 2 != 0;
    let l = lines(buf);
    let total = l.count();
    // Whether the line went into the block `id`, which has `count` lines.
    let insert = |id, count, index| {
        change_data_block(l, id, Texts::Move, |mut db| {
            let fits = i64::from(db.free()) >= needed;
            if fits {
                db.insert_line_at(count, index, text, marked);
            }
            fits
        })
    };
    let Some(mut fits_in_block) = insert(handle, count, index) else {
        return 0;
    };
    if !fits_in_block && index == count - 1 && n < total {
        // The block is full and the line comes last in it: it can also be the first of the next.
        l.added.set(l.added.get() - 1);
        l.high.set(l.high.get() - 1);
        handle = match find_in_tree(buf, n + 1, 0x12) {
            Some(h) => h,
            None => return 0,
        };
        index = -1;
        let l = lines(buf);
        count = l.high.get() - l.low.get();
        fits_in_block = insert(handle, count, index).unwrap_or(false);
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, total);
    }
    lines(buf).lines_added(1);
    if fits_in_block {
        let l = lines(buf);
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
                let Some((moved_to, free)) = with_data_block(lines(buf), handle, |db| {
                    ((db.index(index as usize) & MASK) - db.start(), db.free())
                }) else {
                    return 0;
                };
                data_moved = moved_to as i32;
                total_moved = data_moved + moved * 4;
                if i64::from(free) + i64::from(total_moved) >= needed {
                    in_left = true;
                    needed = i64::from(total_moved);
                } else {
                    in_left = false;
                    needed += i64::from(total_moved);
                }
            }
        }
        let Some(new_handle) = lines(buf).with_text_tree(|tree| {
            new_data_block(tree, flags & 1 != 0, NewDataSize::MinBytes(needed))
        }) else {
            return 0;
        };
        let (left_h, right_h, mut left_count, mut right_count) = if index < 0 {
            (new_handle, handle, 0, count)
        } else {
            (handle, new_handle, count, 0)
        };
        let split = lines(buf).change_blocks([left_h, right_h], |[left, right]| {
            let [left_at, right_at] =
                [&*left, &*right].map(|block| (block.number().0, block.pages() as i32));
            let mut dl = DataBlockMut::new(left.data_mut())?;
            let mut dr = DataBlockMut::new(right.data_mut())?;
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
            let left = Child {
                number: left_at.0,
                lines: left_count,
                pages: left_at.1,
            };
            let right = Child {
                number: right_at.0,
                lines: right_count,
                pages: right_at.1,
            };
            Some((left, right))
        });
        let Some((mut left, mut right)) = split.flatten() else {
            return 0;
        };
        let (mut old_left, mut old_right) = if index < 0 {
            (n + 1, 0)
        } else {
            (0, if in_left { n + 2 } else { n + 1 })
        };
        if moved != 0 || in_left {
            lines(buf).set_cache(CacheFlags::BLOCK_DIRTY);
        }
        if flags & 1 == 0 && index >= 0 && in_left {
            lines(buf).set_cache(CacheFlags::BLOCK_POSITIVE);
        }
        let new_put = if index < 0 { left_h } else { right_h };
        put_block(buf, new_put, true, false);
        let lineadd = {
            let l = lines(buf);
            let a = l.added.get();
            l.added.set(0);
            a
        };
        ml_find_live(buf, 0, 2);
        let mut depth = lines(buf).top.get() as usize;
        while depth > 0 {
            let (frame_nr, branch) = {
                let frame = step(lines(buf), depth - 1);
                (frame.number, frame.index)
            };
            let Some(mut ptr_h) = get_block(buf, frame_nr, 1) else {
                return 0;
            };
            let room_in_parent = match with_pointer_block(lines(buf), ptr_h, |pb| pb.has_room()) {
                Some(has_room) => has_room,
                None => {
                    ml_error(7, buf, 0);
                    put_block(buf, ptr_h, false, false);
                    return 0;
                }
            };
            if room_in_parent {
                let added = with_pointer_block(lines(buf), ptr_h, |mut pb| {
                    let p_count = pb.count;
                    let branch_u = branch as usize;
                    if branch_u + 1 < p_count {
                        pb.entries.copy_within(branch_u + 1..p_count, branch_u + 2);
                    }
                    pb.set_count(p_count + 1);
                    pb.point_to(branch_u, left, old_left);
                    pb.point_to(branch_u + 1, right, old_right);
                });
                if added.is_none() {
                    return 0;
                }
                put_block(buf, ptr_h, true, false);
                lines(buf).top.set(depth as u32);
                if lineadd != 0 {
                    lines(buf).top.set(depth as u32 - 1);
                    ml_lineadd_live(buf, lineadd);
                    lines(buf).top.set(depth as u32);
                    change_step(lines(buf), depth - 1, |step| step.high += lineadd);
                }
                break;
            }
            let np_h = loop {
                let Some((new_pointer_h, is_root)) = lines(buf).with_text_tree(|file| {
                    let id = new_pointer_block(file);
                    (id, file.block(ptr_h).number() == BlockNr(1))
                }) else {
                    return 0;
                };
                if !is_root {
                    break new_pointer_h;
                }
                let buf_total = lines(buf).count();
                let moved =
                    change_pointer_blocks(lines(buf), [ptr_h, new_pointer_h], |[mut p, mut np]| {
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
                    });
                if moved.is_none() {
                    return 0;
                }
                put_block(buf, ptr_h, true, false);
                ptr_h = new_pointer_h;
                change_step(lines(buf), depth - 1, |step| step.index = 0);
                depth += 1;
            };
            let split = change_pointer_blocks(lines(buf), [ptr_h, np_h], |[mut p, mut np]| {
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
                let child = |block: &LockedPointerBlock<'_>| Child {
                    number: block.number,
                    lines: block.active_entries().map(|entry| entry.count).sum(),
                    pages: 1,
                };
                (child(&p), child(&np))
            });
            let Some(children) = split else {
                return 0;
            };
            (left, right) = children;
            (old_left, old_right) = (0, 0);
            put_block(buf, ptr_h, true, false);
            put_block(buf, np_h, true, false);
            depth -= 1;
        }
        if depth == 0 {
            ml_error(8, buf, 0);
            lines(buf).top.set(0);
        }
    }
    update_chunk(buf, n + 1, len, 1);
    1
}

/// Counts `count` lines from `first` on as deleted, which are in the store of a large file. The store
/// gives them in one go: they do not come into the line cache, which is empty.
fn count_deleted_large_file_lines(buf: &mut LiveBufferMut<'_>, first: i32, count: i32) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 || first < 1 {
        return;
    }
    let count = count.min(lines(buf).count() - first + 1).max(0);
    let utf_sizes_wanted = buf.read(buf::DELETED).utf_sizes_wanted();
    let (mut bytes, mut utf_sizes) = (0, (0, 0));
    large_file::for_each_line_range(buf.as_ref(), first, count as usize, |_, line| {
        let line = stored_text(line);
        bytes += line.len() + 1;
        if utf_sizes_wanted {
            let (points, units) = utflen_slice(line);
            utf_sizes.0 += points + 1;
            utf_sizes.1 += units + 1;
        }
    });
    if count > 0 {
        let utf_sizes = utf_sizes_wanted.then_some(utf_sizes);
        buf.update(buf::DELETED, |deleted| deleted.add(bytes, utf_sizes));
    }
}

/// Counts `line`, which is deleted, for those who hear of the edit.
fn count_deleted_line(buf: &mut LiveBufferMut<'_>, line: &[u8]) {
    if reovim_base::editor_globals::inhibit_delete_count() == 0 {
        let text = stored_text(line);
        let wanted = buf.read(buf::DELETED).utf_sizes_wanted();
        ml_add_deleted(buf, text.len(), wanted.then(|| utflen_slice(text)));
    }
}

fn ml_delete_live(buf: &mut LiveBufferMut<'_>, n: i32, flags: i32) -> i32 {
    if lowest() != 0 && lowest() > n {
        set_lowest(lowest() - 1);
    }
    if lines(buf).count() == 1 {
        if flags & 1 != 0 {
            ml_error(9, buf, 0);
        }
        let ret = ml_replace_bytes_live(buf, 1, b"");
        lines(buf).lost_last_line();
        return ret;
    }
    if !lines(buf).is_open() {
        return 0;
    }
    if is_large_file(buf) {
        ml_flush_live(buf, false);
        count_deleted_large_file_lines(buf, n, 1);
        if !crate::large_file::delete_range(buf.as_ref(), n, n) {
            return 0;
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let count = lines(buf).count();
            buf.write(buf::PREV_LINE_COUNT, count);
        }
        let l = lines(buf);
        l.lines_deleted(1);
        l.set_cache(CacheFlags::BLOCK_CHANGED);
        l.drop_chunks();
        return 1;
    }
    let Some(handle) = find_in_tree(buf, n, 0x11) else {
        return 0;
    };
    let (count, index) = {
        let l = lines(buf);
        (l.high.get() - l.low.get() + 2, (n - l.low.get()) as usize)
    };
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        let cur_count = lines(buf).count();
        buf.write(buf::PREV_LINE_COUNT, cur_count);
    }
    lines(buf).lines_deleted(1);
    let need_utf_sizes = buf.read(buf::DELETED).utf_sizes_wanted();
    let deleted = change_data_block(lines(buf), handle, Texts::Move, |mut db| {
        let line = db.stored_line(index);
        let (_, text) = line.split_last().expect("a line ends in a NUL");
        let size = line.len() as i32;
        let text = stored_text(text);
        let text_len = text.len();
        let utf_sizes = need_utf_sizes.then(|| utflen_slice(text));
        if count != 1 {
            db.delete_range_at(count as usize, index, 1, size as u32);
        }
        (size, text_len, utf_sizes)
    });
    let Some((size, text_len, utf_sizes)) = deleted else {
        return 0;
    };
    if reovim_base::editor_globals::inhibit_delete_count() == 0 {
        ml_add_deleted(buf, text_len, utf_sizes);
    }
    if count == 1 {
        lines(buf).locked.set(None);
        free_block(buf, handle);
        if !collapse_empty_block_ancestors(buf) {
            return 0;
        }
    } else {
        lines(buf).set_cache(CacheFlags::BLOCK_CHANGED);
    }
    update_chunk(buf, n, size, 2);
    1
}

fn collapse_empty_block_ancestors(buf: &mut LiveBufferMut<'_>) -> bool {
    for index in (0..lines(buf).top.get()).rev() {
        let Stack {
            number: frame_nr,
            index: p_idx,
            ..
        } = step(lines(buf), index as usize);
        lines(buf).top.set(index);
        let Some(p_handle) = get_block(buf, frame_nr, 1) else {
            lines(buf).top.set(0);
            return false;
        };
        let left = with_pointer_block(lines(buf), p_handle, |mut pb| {
            let p_count = pb.count - 1;
            pb.set_count(p_count);
            if p_count != 0 && p_count != p_idx as usize {
                pb.entries
                    .copy_within(p_idx as usize + 1..p_count + 1, p_idx as usize);
            }
            p_count
        });
        let Some(p_count) = left else {
            put_block(buf, p_handle, false, false);
            ml_error(10, buf, 0);
            lines(buf).top.set(0);
            return false;
        };
        if p_count == 0 {
            free_block(buf, p_handle);
        } else {
            put_block(buf, p_handle, true, false);
            let added = lines(buf).added.get();
            if added != 0 {
                ml_lineadd_live(buf, added);
                lines(buf).top.set(index + 1);
                change_step(lines(buf), index as usize, |step| step.high += added);
            } else {
                lines(buf).top.set(index + 1);
            }
            return true;
        }
    }
    lines(buf).top.set(0);
    true
}

/// Keeps the byte offsets of the lines up to date: line `line` was added (`kind` 1), is taken out
/// (2), both with `len` bytes, or got `len` more bytes (3).
fn update_chunk(buf: &mut LiveBufferMut<'_>, line: i32, len: i32, kind: i32) {
    let l = lines(buf);
    if l.chunks_disabled() || len == 0 {
        return;
    }
    if kind == 3 && l.count() == 1 {
        // The text of an empty buffer is set.
        let text = Extent::new(1, i64::from(l.stored_len()));
        l.set_chunks(ChunkIndex::new(text));
        return;
    }
    let count = l.count();
    if !l.has_chunks() {
        l.set_chunks(ChunkIndex::new(Extent::new(1, 1)));
    }
    enum Split {
        Chunk(Located),
        LastLine(Located),
    }
    let split = l.with_chunks(|chunks| {
        match kind {
            1 => {
                let at = chunks.add_line(line, len);
                if at.chunk.lines >= CHUNK_MAX {
                    return Some(Split::Chunk(at));
                }
                if at.chunk.lines >= CHUNK_HALF && chunks.is_last(at.index) && count - line <= 1 {
                    return Some(Split::LastLine(at));
                }
            }
            2 => chunks.remove(line, Extent::new(1, i64::from(len))),
            _ => chunks.resize_line(line, len),
        }
        None
    });
    match split.flatten() {
        Some(Split::Chunk(at)) => split_chunk(buf, at),
        Some(Split::LastLine(at)) => split_last_line(buf, at, line),
        None => {}
    }
}

/// Splits the full chunk `at` behind its first `CHUNK_HALF` lines.
fn split_chunk(buf: &mut LiveBufferMut<'_>, at: Located) {
    let mut line = at.before.lines + 1;
    let mut first = Extent::default();
    while line < lines(buf).count() && first.lines < CHUNK_HALF {
        let Some(handle) = ml_find_live(buf, line, 0x13) else {
            lines(buf).drop_chunks();
            return;
        };
        let (low, high) = {
            let l = lines(buf);
            (l.low.get(), l.high.get())
        };
        let taken = (high - line + 1).min(CHUNK_HALF - first.lines);
        let index = (line - low) as usize;
        let bytes = with_data_block(lines(buf), handle, |db| {
            i64::from(db.range_bytes(index, index + taken as usize - 1))
        })
        .unwrap_or(0);
        first += Extent::new(taken, bytes);
        line = high + 1;
    }
    lines(buf).with_chunks(|chunks| chunks.split(at.index, first));
}

/// Starts a new last chunk after line `line` was added at the end of the text, or in front of
/// its last line. A line that is still behind it goes to the new chunk.
fn split_last_line(buf: &mut LiveBufferMut<'_>, at: Located, line: i32) {
    let count = lines(buf).count();
    let mut first = at.chunk;
    if line != count {
        let Some(handle) = ml_find_live(buf, count, 0x13) else {
            lines(buf).drop_chunks();
            return;
        };
        let bytes =
            with_data_block(lines(buf), handle, |db| db.line_span(db.count() - 1).1).unwrap_or(0);
        first -= Extent::new(1, bytes as i64);
    }
    lines(buf).with_chunks(|chunks| chunks.split(at.index, first));
}

fn ml_find_offset_live(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    mut off: Option<&mut i32>,
    no_ff: bool,
    dos: i32,
) -> i32 {
    if n == 0 || lines(buf).number() < n || !no_ff {
        let is_cur = current_live_mut().is_none_or(|cur| cur.as_ptr() == buf.as_ptr());
        if is_cur {
            ml_flush_live(buf, false);
        } else if let Some(mut cur) = current_live_mut() {
            ml_flush_live(&mut cur, false);
        }
    } else if let Some(start) = lines(buf).start_of(n).filter(|_| dos == 0) {
        return start;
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
        let l = lines(buf);
        if !l.has_chunks() || n < 0 {
            if no_ff && l.is_open() && matches!(n, 1 | 2) {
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
    let count = lines(buf).count();
    if (buf.read(buf::FIXEOL) == 0 || buf.read(buf::BINARY) != 0)
        && buf.read(buf::EOL) == 0
        && n > count
    {
        size -= i64::from(dos + 1);
    }
    let size = size as i32;
    // Not for the line that was in the cache when this began and left it above. nvim remembers the start
    // of that one too, takes it for the next line that is read, and tells listeners a wrong byte (#769).
    if dos == 0 {
        lines(buf).remember_start(n, size);
    }
    size
}

/// The number of bytes in front of line `n`, counting one for each line break. `None` for a line
/// that is not there; the one behind the last line is.
fn bytes_before_line(buf: &mut LiveBufferMut<'_>, n: i32) -> Option<i64> {
    let l = lines(buf);
    let mut text = l.with_chunks(|chunks| chunks.text_before_line(n))?;
    let mut mark = None;
    // From block to block in one lending of the file. What it cannot do is done below, step by step.
    l.with_text_tree(|file| {
        while text.lines + 1 < n && text.lines < l.count() {
            if block_with_line(l, file, text.lines + 1).is_none() {
                break;
            }
            let Some(more) = bytes_in_block(l, file, text.lines + 1, n) else {
                break;
            };
            mark = Some(text);
            text += more;
        }
    });
    while text.lines + 1 < n {
        let line = text.lines + 1;
        if line > l.count() {
            return None;
        }
        ml_find_live(buf, line, 0x13)?;
        let more = l.with_text_tree(|file| bytes_in_block(l, file, line, n))??;
        mark = Some(text);
        text += more;
    }
    if let Some(mark) = mark {
        l.with_chunks(|chunks| chunks.set_mark(mark));
    }
    Some(text.bytes)
}

/// The text of the locked block from `line` on, which it has, up to line `end`.
#[inline]
fn bytes_in_block(lines: &Lines, file: &TextTree<'_>, line: i32, end: i32) -> Option<Extent> {
    let block = DataBlockRef::new(file.block(lines.locked.get()?).data())?;
    let (low, last) = (lines.low.get(), lines.high.get().min(end - 1));
    let bytes = block.range_bytes((line - low) as usize, (last - low) as usize);
    Some(Extent::new(last - line + 1, i64::from(bytes)))
}

/// The line that has byte `offset` (counted from 1), and the column of that byte in it. A line
/// break counts for `dos` more bytes than the one it always has.
fn find_line_at_byte(buf: &mut LiveBufferMut<'_>, offset: i64, dos: i64) -> Option<(i32, i32)> {
    let text = lines(buf).with_chunks(|chunks| chunks.text_before_byte(offset, dos))?;
    let mut line = text.lines + 1;
    let mut size = text.bytes + i64::from(text.lines) * dos;
    loop {
        if line > lines(buf).count() {
            return None;
        }
        let handle = ml_find_live(buf, line, 0x13)?;
        let l = lines(buf);
        let start = (line - l.low.get()) as usize;
        let count = (l.high.get() - l.low.get() + 1) as usize;
        let (index, passed_breaks, behind, bytes, before_last) =
            with_data_block(l, handle, |block| {
                let (index, passed_breaks, behind) =
                    block.find_offset_in_block(count, start, offset - size, dos);
                let bytes = i64::from(block.range_bytes(start, index));
                let before_last = if index == start {
                    0
                } else {
                    i64::from(block.range_bytes(start, index - 1))
                };
                (index, passed_breaks, behind, bytes, before_last)
            })?;
        size += passed_breaks + bytes;
        if size >= offset {
            let column = if size + dos == offset {
                0
            } else {
                offset - size + bytes - before_last
            };
            let line = line + (index - start) as i32 + i32::from(behind);
            return (line <= l.count()).then_some((line, column as i32));
        }
        line = l.high.get() + 1;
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
    reovim_base::live_state::current_buffer().map_or(ptr::null_mut(), |buf| {
        buf_line_ptr(buf, pos.line).wrapping_add(pos.col as usize)
    })
}
/// The number of bytes from `pos` to the end of its line.
pub extern "C-unwind" fn reovim_ml_position_length(pos: &Position) -> i32 {
    reovim_base::live_state::current_buffer().map_or(0, |buf| buf_line_len(buf, pos.line) - pos.col)
}
/// The character at `pos`, 0 at the end of the line and for `MAXCOL`.
pub extern "C-unwind" fn reovim_ml_position_char(pos: &Position) -> i32 {
    let Some(buf) = reovim_base::live_state::current_buffer() else {
        return 0;
    };
    with_stored_line(buf, pos.line, |line| {
        if pos.col == i32::MAX || pos.col < 0 {
            return 0;
        }
        let rest = line.get(pos.col as usize..).filter(|rest| !rest.is_empty());
        rest.map_or(0, |rest| {
            reovim_base::utf8::decode_with_length_slice(rest).1
        })
    })
}
/// Per-line chunk update for `k` deleted lines, as `ml_delete_live` does.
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
    let l = lines(buf);
    if l.chunks_disabled() || total_bytes == 0 {
        return;
    }
    let removed = l.with_chunks(|chunks| {
        // Fast path: all `k` deleted lines lie within one chunk.
        let in_one_chunk = first + k <= chunks.locate(first).next_line();
        if in_one_chunk {
            chunks.remove(first, Extent::new(k, i64::from(total_bytes)));
        }
        in_one_chunk
    });
    if removed != Some(true) {
        // Each line across the chunk boundary, or `update_chunk` makes the chunks on first use.
        delete_block_lines_one_by_one(buf, first, sizes);
    }
}

pub fn ml_delete_range_live(
    buf: &mut LiveBufferMut<'_>,
    first: i32,
    count: i32,
    flags: i32,
) -> i32 {
    if count <= 0 || first < 1 {
        return 0;
    }
    ml_flush_live(buf, false);
    if is_large_file(buf) {
        let cur_count = lines(buf).count();
        if lines(buf).has_no_lines() || first > cur_count {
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
            count_deleted_large_file_lines(buf, first, k);
            if crate::large_file::delete_range(buf.as_ref(), first, end) {
                large_file_lines_deleted(buf, first, k);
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
            let l = lines(buf);
            (l.has_no_lines(), l.count(), l.is_open())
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
            let l = lines(buf);
            (l.low.get(), l.high.get())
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
            let l = lines(buf);
            !l.chunks_disabled()
                && l.with_chunks(|chunks| first + k > chunks.locate(first).next_line())
                    .unwrap_or(true)
        };
        let counted = with_data_block(lines(buf), handle, |db| {
            let total_bytes = db.range_bytes(index as usize, (index + k - 1) as usize) as u32;
            let text_of = |slot: i32| {
                let (_, size) = db.line_span(slot as usize);
                stored_text(&db.stored_line(slot as usize)[..size - 1])
            };
            let text_bytes = if has_dropped_tail() {
                (index..index + k).map(|slot| text_of(slot).len() + 1).sum()
            } else {
                total_bytes as usize
            };
            let utf_sizes = (!inhibit && need_codepoints).then(|| {
                (index..index + k).fold((0, 0), |(points, units), slot| {
                    let of_line = utflen_slice(text_of(slot));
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
            (total_bytes, text_bytes, utf_sizes, sizes)
        });
        let Some((total_bytes, text_bytes, utf_sizes, straddle_sizes)) = counted else {
            break;
        };
        if !inhibit {
            buf.update(buf::DELETED, |deleted| deleted.add(text_bytes, utf_sizes));
        }
        // Update chunks BEFORE mutating `DataBlock` indices (needed if straddling a chunk).
        update_chunk_delete_block(buf, first, k, total_bytes as i32, &straddle_sizes);
        if lowest() != 0 && lowest() > first {
            set_lowest((lowest() - k).max(first));
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let cur = lines(buf).count();
            buf.write(buf::PREV_LINE_COUNT, cur);
        }
        {
            let l = lines(buf);
            l.lines_deleted(k);
            l.added.set(l.added.get() - k);
            l.high.set(l.high.get() - k);
        }
        if k == blk_count {
            lines(buf).locked.set(None);
            free_block(buf, handle);
            if !collapse_empty_block_ancestors(buf) {
                return deleted;
            }
        } else {
            change_data_block(lines(buf), handle, Texts::Move, |mut db| {
                db.delete_range_at(blk_count as usize, index as usize, k as usize, total_bytes);
            });
            lines(buf).set_cache(CacheFlags::BLOCK_CHANGED);
        }
        deleted += k;
    }
    deleted
}

/// What follows when `count` lines from `first` on went out of the large-file store.
fn large_file_lines_deleted(buf: &mut LiveBufferMut<'_>, first: i32, count: i32) {
    if lowest() != 0 && lowest() > first {
        set_lowest((lowest() - count).max(first));
    }
    let old_count = lines(buf).count();
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, old_count);
    }
    let l = lines(buf);
    l.lines_deleted(count);
    l.forget_line();
    l.set_cache(CacheFlags::BLOCK_CHANGED);
    l.drop_chunks();
}

/// Moves `count` lines from `first` on out of the text to the end of `taken`, as undo does.
pub fn take_lines(buf: &mut LiveBufferMut<'_>, first: i32, count: i32, taken: &mut SavedLines) {
    // The usual line of a long list of edits: it is looked up once for its text, size and end.
    if count == 1 && is_large_file(buf) && lines(buf).count() > 1 {
        ml_flush_live(buf, false);
        let mut built = LineBuffer::new();
        if let Some(line) = crate::large_file::take_line(buf.as_ref(), first, &mut built) {
            let text = &line[..line.len() - 1];
            count_deleted_line(buf, text);
            large_file_lines_deleted(buf, first, 1);
            taken.push(text, 1);
            return;
        }
    }
    for coming in (1..=count).rev() {
        save_line(buf, first + count - coming, coming, taken);
    }
    taken.finish();
    delete_lines_backwards(buf, first, count);
}

/// Deletes `count` lines from `first` on as undo does, the last one first. It matters when that empties
/// the buffer: line 1 is then the one that is not deleted but replaced by an empty line.
fn delete_lines_backwards(buf: &mut LiveBufferMut<'_>, first: i32, count: i32) {
    if count >= lines(buf).count() {
        ml_delete_range_live(buf, 2, count - 1, 0);
        ml_flush_live(buf, false);
        ml_delete_live(buf, 1, 0);
    } else {
        ml_delete_range_live(buf, first, count, 0);
    }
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
    if !ensure_open(&mut buf) || after > lines_of(buf.as_ref()).count() {
        return 0;
    }
    if lines_of(buf.as_ref()).number() != 0 {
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
    if after > lines_of(buf.as_ref()).count() {
        return Some(0);
    }
    if lowest() != 0 && lowest() > after {
        set_lowest(after + 1);
    }
    ml_flush_live(buf, false);
    Some(append_large_file_lines(buf, after, lines, range) as usize)
}

fn ml_append_flush_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    if n > lines(buf).count() {
        return 0;
    }
    if lines(buf).number() != 0 {
        ml_flush_live(buf, false);
    }
    ml_append_live(buf, n, text, flags)
}

/// Puts `text` behind line `n` of a buffer that has lines; false when there is no such line.
pub fn append_line(buf: &mut LiveBufferMut<'_>, n: i32, text: &CStr) -> bool {
    append_terminated(buf, n, text.to_bytes_with_nul(), false)
}

/// [`append_line`] for a `line` that can have NULs in front of the one that ends it. `new_file` is set
/// while the buffer is filled for the first time.
pub fn append_terminated(buf: &mut LiveBufferMut<'_>, n: i32, line: &[u8], new_file: bool) -> bool {
    assert_eq!(line.last(), Some(&0), "a line ends with its NUL");
    lines(buf).is_open() && ml_append_flush_live(buf, n, line, i32::from(new_file)) != 0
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
    append_read_line(n, line, false)
}
/// Adds `line`, which ends with its NUL, below line `n` of the current buffer, while a file is read
/// into it when `new_file` is set.
pub fn append_read_line(n: i32, line: &[u8], new_file: bool) -> bool {
    assert_eq!(line.last(), Some(&0), "a line ends with its NUL");
    current_live_mut().is_some_and(|mut buf| {
        ensure_open(&mut buf) && ml_append_flush_live(&mut buf, n, line, i32::from(new_file)) != 0
    })
}
/// Deletes line `n` of the current buffer; 0 when there is no such line.
pub extern "C-unwind" fn reovim_ml_delete_current(n: i32, flags: i32) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_flush_live(&mut buf, false);
    if n < 1 || n > lines(&buf).count() {
        return 0;
    }
    ml_delete_live(&mut buf, n, flags)
}
/// Deletes line `n` of `buf`; false when there is no such line.
pub fn delete_line(buf: &mut LiveBufferMut<'_>, n: i32) -> bool {
    ml_flush_live(buf, false);
    ml_delete_live(buf, n, 0) != 0
}
/// Moves `pos` to the next character: 1 when it went to the next line, 2 when it reached the
/// end of its line, -1 at the end of the buffer, else 0.
pub extern "C-unwind" fn reovim_ml_increment(pos: &mut Position) -> i32 {
    let Some(buf) = current_live_mut() else {
        return -1;
    };
    if pos.col != i32::MAX && pos.col >= 0 {
        let col = pos.col as usize;
        // `pos` can be behind the text of the line, in the bytes that are stored after its NUL.
        let moved = with_stored_line(buf.as_ref(), pos.line, |line| {
            let rest = line
                .get(col..)
                .filter(|rest| rest.first().is_some_and(|&b| b != 0))?;
            let len = cluster_len(rest);
            let at_end = rest.get(len).is_none_or(|&b| b == 0);
            Some((len as i32, if at_end { 2 } else { 0 }))
        });
        if let Some((len, result)) = moved {
            pos.col += len;
            return result;
        }
    }
    if pos.line != lines(&buf).count() {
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
    let Some(buf) = current_live_mut() else {
        return -1;
    };
    if pos.col == i32::MAX || result == 1 {
        pos.col = buf_line_len(buf.as_ref(), pos.line);
    }
    pos.col -= with_stored_line(buf.as_ref(), pos.line, |line| {
        let at = pos.col as usize;
        if at < line.len() {
            head_off(line, at) as i32
        } else {
            0
        }
    });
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

/// Adds the lines of `body` from byte `pos` on, whose ends `newlines` gives, to `db`, as many as there is
/// room for. Returns what was added, and the newline and the end of the text of the first line without
/// room.
fn fill_block(
    db: &mut DataBlockMut<'_>,
    body: &[u8],
    is_dos: bool,
    pos: &mut usize,
    newlines: &mut memchr::Memchr<'_>,
    mut hash: Option<&mut reovim_base::sha256::Context>,
) -> (Extent, Option<(usize, usize)>) {
    let (mut start, mut free, mut count) = (db.start(), db.free(), db.count());
    let first = (count, start);
    let mut at = *pos;
    let mut overflow = None;
    for newline in newlines {
        let end = if is_dos && newline > at && body[newline - 1] == b'\r' {
            newline - 1
        } else {
            newline
        };
        let text = &body[at..end];
        let len = text.len() + 1;
        let needed = len + 4;
        if needed as u64 > u64::from(free) {
            overflow = Some((newline, end));
            break;
        }
        start -= len as u32;
        free -= needed as u32;
        db.set_index(count, start);
        let line = &mut db.body[start as usize - DATA_HEADER_BYTES..][..len];
        line[..text.len()].copy_from_slice(text);
        line[text.len()] = 0;
        if let Some(hash) = hash.as_deref_mut() {
            reovim_sha256_update(hash, line);
        }
        count += 1;
        at = newline + 1;
    }
    *pos = at;
    db.set_start(start);
    db.set_free(free);
    db.set_count(count as i64);
    let added = Extent::new((count - first.0) as i32, i64::from(first.1 - start));
    (added, overflow)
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
        let l = lines(&buf);
        if !l.is_open() || l.count() != 1 || !l.has_no_lines() || l.chunks_disabled() {
            return None;
        }
    }
    // The empty line that stands in for no lines can still be an edited one.
    ml_flush_live(&mut buf, false);
    let Some(first_nl_pos) = memchr::memchr(b'\n', body) else {
        return Some((0, 0));
    };
    let first_len = if is_dos && first_nl_pos > 0 && body[first_nl_pos - 1] == b'\r' {
        first_nl_pos - 1
    } else {
        first_nl_pos
    };
    let mut handle = ml_find_live(&mut buf, 1, 0x13)?;
    change_data_block(lines(&buf), handle, Texts::Move, |mut db| {
        let initial_free = db.end().wrapping_sub(DATA_HEADER_BYTES as u32);
        if (first_len as u64).saturating_add(5) > u64::from(initial_free) {
            return None;
        }
        db.set_start(db.end());
        db.set_free(initial_free);
        db.set_count(0);
        Some(())
    })??;
    if lowest() != 0 && lowest() > 0 {
        set_lowest(1);
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, 1);
    }
    let (mut l_high, mut l_added) = {
        let l = lines(&buf);
        l.set_cache(CacheFlags::BLOCK_DIRTY);
        l.filled(0);
        l.high.set(l.low.get() - 1);
        l.added.set(-1);
        l.enable_chunks();
        l.set_chunks(ChunkIndex::new(Extent::default()));
        (l.high.get(), l.added.get())
    };
    let mut l_count = 0i32;
    let mut pos = 0usize;
    let mut stack_buf = [0u8; 4096];
    let mut newlines = memchr::memchr_iter(b'\n', body);

    loop {
        let hash_of_block = hash.as_deref_mut();
        let (added, overflow) = change_data_block(lines(&buf), handle, Texts::Move, |mut db| {
            fill_block(
                &mut db,
                body,
                is_dos,
                &mut pos,
                &mut newlines,
                hash_of_block,
            )
        })?;
        l_count += added.lines;
        l_high += added.lines;
        l_added += added.lines;
        lines(&buf).with_chunks(|chunks| chunks.append(added));

        let Some((nl_pos, line_end)) = overflow else {
            break;
        };
        let line_len = line_end - pos;
        let len = line_len + 1;
        {
            let l = lines(&buf);
            l.filled(l_count);
            l.high.set(l_high);
            l.added.set(l_added);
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
            reovim_sha256_update(h, line_slice);
        }
        l_count += 1;
        handle = ml_find_live(&mut buf, l_count, 0x13)?;
        l_high = lines(&buf).high.get();
        l_added = lines(&buf).added.get();
        pos = nl_pos + 1;
    }

    {
        let l = lines(&buf);
        l.filled(l_count);
        l.high.set(l_high);
        l.added.set(l_added);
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
        let l = lines(&buf);
        if !l.is_open() || l.count() != 1 || !l.has_no_lines() {
            return None;
        }
    }
    ml_flush_live(&mut buf, false);
    // Unlocks the data block.
    ml_find_live(&mut buf, 0, 2);
    lines(&buf).with_file(MemFile::free_text_blocks);
    let line_count = crate::large_file::attach(buf.as_ref(), idx);
    let l = lines(&buf);
    l.top.set(0);
    l.filled(line_count + 1);
    l.set_cache(CacheFlags::BLOCK_DIRTY);
    l.drop_chunks();
    Some(line_count)
}

#[cfg(test)]
mod tests {
    use super::{
        DATA, DATA_HEADER_BYTES, DataBlock, DataBlockMut, DataHeader, ENTRY_BYTES, Entry,
        LineBuffer, LockedPointerBlock, NewDataSize, POINTER, POINTER_HEADER_BYTES, PointerBlock,
        PointerHeader, new_data_block, new_pointer_block,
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
        let mut data = DataBlockMut::new(block.data_mut()).unwrap();
        assert_eq!((data.start(), data.end(), data.free()), (8192, 8192, 8168));
        data.insert_line_at(0, -1, b"two\0", false);
        data.insert_line_at(1, -1, b"one\0", true);
        assert_eq!((data.count(), data.free()), (2, 8168 - 16));
        assert_eq!(
            (data.stored_line(0), data.stored_line(1)),
            (&b"one\0"[..], &b"two\0"[..])
        );
        assert!(data.is_marked(0) && !data.is_marked(1));
        assert_eq!(
            data.replace_in_place(2, 0, b"longer", true),
            Some((8185, 3))
        );
        assert_eq!(
            (data.stored_line(0), data.stored_line(1)),
            (&b"longer\0"[..], &b"two\0"[..])
        );
        data.delete_range_at(2, 0, 1, 7);
        assert_eq!((data.count(), data.stored_line(0)), (1, &b"two\0"[..]));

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
            DataBlockMut::new(file.block_mut(id).data_mut()).is_some()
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
        let block = super::DataBlockMut::new(file.block_mut(data).data_mut()).unwrap();
        assert_eq!((block.count(), block.start()), (1, end - 1));
        assert_eq!(block.free(), end - 5 - super::DATA_HEADER_BYTES as u32);
        assert_eq!(block.stored_line(0), b"\0");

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
        let lines = super::Lines::default();
        lines.replace_file(Some(Box::new(file)));
        lines.filled(100);
        lines
    }

    fn counts_above(lines: &super::Lines) -> Vec<i32> {
        let counts = lines.with_file(|file| {
            let mut counts = Vec::new();
            for number in 1..=3 {
                let id = file.find(super::BlockNr(number)).unwrap();
                let node = LockedPointerBlock::new(file.block_mut(id)).unwrap();
                counts.extend(node.active_entries().map(|entry| entry.count));
            }
            counts
        });
        counts.unwrap()
    }

    #[test]
    fn every_line_is_found_from_the_root_and_from_the_last_way() {
        let lines = tree_of_100_lines();
        for n in (1..=100).chain((1..=100).rev()).chain([3, 99, 50, 51, 1]) {
            assert!(super::lock_block_of(&lines, n, 0).is_ok());
            assert_eq!(
                (lines.low.get(), lines.high.get()),
                ((n - 1) / 5 * 5 + 1, (n - 1) / 5 * 5 + 5)
            );
            assert_eq!(lines.top.get(), 2);
            assert_eq!(super::locked_block_of(&lines, n, 0), lines.locked.get());
        }
        let past_the_end = super::lock_block_of(&lines, 101, 0);
        assert!(matches!(
            past_the_end,
            Err(super::Lost::Broken {
                message: 3,
                value: 1
            })
        ));
    }

    #[test]
    fn blocks_of_a_file_whose_text_is_elsewhere_are_no_tree() {
        let lines = two_lines().0;
        assert!(lines.with_text_tree(|_| ()).is_some());
        // The store of a large file writes blocks that look like the tree to the swap file.
        let id = lines.with_file(|file| {
            file.free_text_blocks();
            assert_eq!(super::add_first_blocks(file), Ok(()));
            file.find(super::BlockNr(2)).unwrap()
        });
        let id = id.unwrap();
        lines.locked.set(None);
        lines.top.set(0);
        assert!(super::lock_block_of(&lines, 1, 0).is_err());
        assert!(super::count_on_stack(&lines, 1).is_err());
        assert!(super::data_page(&lines, id).is_none());
        assert!(super::with_data_block(&lines, id, |_| ()).is_none());
        assert!(super::change_data_block(&lines, id, super::Texts::Move, |_| ()).is_none());
        assert!(lines.rewrite_line(id, 1, |_| Some((0..1, ()))).is_none());
        assert_eq!(lines.locked.get(), None);
    }

    #[test]
    fn a_new_line_is_counted_in_every_entry_above_it() {
        let lines = tree_of_100_lines();
        let before = counts_above(&lines);
        assert!(super::lock_block_of(&lines, 72, 1).is_ok());
        assert_eq!((lines.low.get(), lines.high.get()), (71, 76));
        let mut after = before.clone();
        after[1] += 1;
        after[2 + 14] += 1;
        assert_eq!(counts_above(&lines), after);
        assert!(super::count_on_stack(&lines, -1).is_ok());
        assert_eq!(counts_above(&lines), before);
    }

    #[test]
    fn a_snapshot_counts_what_the_tree_does_not_count_yet() {
        use crate::text_view::last_lines;
        let lines = tree_of_100_lines();
        let fives: Vec<i32> = (1..=20).map(|block| block * 5).collect();
        assert_eq!(last_lines(&lines).as_ref(), Some(&fives));
        // One line more in the locked block 71..=75, which the entries above it learn when it is unlocked.
        let id = super::lock_block_of(&lines, 72, 0).ok().unwrap();
        assert_eq!(super::locked_block_of(&lines, 72, 1), Some(id));
        lines.lines_added(1);
        let more = |last: &i32| last + i32::from(*last >= 75);
        let sixes: Vec<i32> = fives.iter().map(more).collect();
        assert_eq!(last_lines(&lines).as_ref(), Some(&sixes));
        // A block that got its page in the swap file, while its entry still has the negative number.
        let entry = super::BlockNr(-20);
        let old = lines.with_file(|file| {
            let id = file.get(entry, 1).unwrap().unwrap();
            file.put(id, true, true).unwrap();
            (file.find(entry), file.translated(entry))
        });
        let (found, page) = old.unwrap();
        assert!(found.is_none() && page.0 > 0);
        assert_eq!(last_lines(&lines), Some(sixes));
        // A tree with another number of lines than the buffer has no snapshot.
        lines.filled(100);
        assert_eq!(last_lines(&lines), None);
    }

    /// The numbers of the data blocks in the two lower pointer blocks.
    fn data_numbers(file: &mut MemFile) -> Vec<i64> {
        let mut numbers = Vec::new();
        for number in 2..=3 {
            let (_, block) = file.fetch(super::BlockNr(number), 1).unwrap().unwrap();
            let node = LockedPointerBlock::new(block).expect("a pointer block");
            numbers.extend(node.active_entries().map(|entry| entry.number));
        }
        numbers
    }

    #[test]
    fn pointer_blocks_in_the_swap_file_name_the_pages_of_changed_blocks() {
        use crate::memfile::{SwapNames, write_pointers};
        let path = std::env::temp_dir().join(format!("rvim-pointers-{}", std::process::id()));
        let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let names = || SwapNames::new(name.clone(), name.clone());
        let lines = tree_of_100_lines();
        let old: Vec<i64> = (1..=20).map(|number| -number).collect();
        let pages = lines
            .with_text_tree(|tree| {
                tree.open_file(names()).unwrap();
                for number in 0..=3 {
                    let id = tree.find(super::BlockNr(number)).unwrap();
                    let _ = tree.put(id, true, false);
                    tree.write(id).unwrap();
                }
                // Blocks are changed, and nobody goes down the tree to them again.
                let changed = [-3, -4, -20].map(|number| {
                    let id = tree.find(super::BlockNr(number)).unwrap();
                    tree.put(id, true, true).unwrap();
                    tree.write(id).unwrap();
                    tree.block(id).number().0
                });
                assert_eq!(data_numbers(tree), old);
                write_pointers(tree, Vec::new()).unwrap();
                assert!(!tree.has_translations());
                changed
            })
            .unwrap();
        assert!(pages.iter().all(|&page| page > 3));
        let mut want = old;
        [want[2], want[3], want[19]] = pages;
        let mut swap = MemFile::open(Some(names()), OpenMode::Recover).unwrap();
        let found = data_numbers(&mut swap);
        // The blocks that hold numbers stay in memory: a number can be given up later.
        let kept = lines.with_file(|file| {
            let mut place = 0;
            while let Some(gone) = file.release(place) {
                place += usize::from(!gone.unwrap());
            }
            file.pointer_blocks().count()
        });
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found, want);
        assert_eq!(kept, Some(3));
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
    fn an_edited_line_is_spliced_in_the_cache() {
        let lines = super::Lines::default();
        lines.filled(1);
        let mut want: Vec<u8> = b"hello".to_vec();
        lines.own(1, reovim_base::line_cache::new_line(&[&want]));
        for (start, end, with) in [
            (5, 5, b" world".as_slice()),
            (0, 5, b"hi"),
            (2, 2, &[b'a'; 128]),
            (10, 120, b""),
            (0, usize::MAX, b""),
            (0, 0, b"end"),
        ] {
            want.splice(
                super::range_in(want.len(), start..end),
                with.iter().copied(),
            );
            assert!(super::splice_edited(&lines, 1, start..end, with));
            let line = lines.cached(1).unwrap();
            assert_eq!(*line, *want);
            assert_eq!(line.with_nul().split_last(), Some((&0, &want[..])));
            assert_eq!(lines.stored_len() as usize, want.len() + 1);
            assert!(lines.is_edited());
        }
    }

    /// Lines 1 and 2 of a buffer with one data block, which is locked.
    fn two_lines() -> (super::Lines, super::BlockId) {
        let mut file = memory_file();
        let id = new_data_block(&mut file, false, NewDataSize::Pages(1));
        let mut data = DataBlockMut::new(file.block_mut(id).data_mut()).unwrap();
        data.insert_line_at(0, -1, b"one\0", false);
        data.insert_line_at(1, 0, b"two\0", false);
        let lines = super::Lines::default();
        lines.replace_file(Some(Box::new(file)));
        lines.filled(2);
        (lines, id)
    }

    #[test]
    fn a_block_is_changed_in_place_and_a_held_line_stays_what_it_was() {
        let (lines, id) = two_lines();
        let page_of = || super::data_page(&lines, id).unwrap().as_ptr();
        let before = page_of();
        super::change_data_block(&lines, id, super::Texts::Move, |mut data| {
            data.replace_in_place(2, 0, b"uno", true)
        });
        assert_eq!(page_of(), before, "nobody held the page");

        let held = super::data_page(&lines, id).unwrap();
        super::change_data_block(&lines, id, super::Texts::Move, |mut data| {
            data.replace_in_place(2, 0, b"eins", true)
        });
        assert_ne!(page_of(), before);
        let old = super::DataBlockRef::new(&held).unwrap();
        assert_eq!(old.stored_line(0), b"uno\0");
        let now = super::data_page(&lines, id).unwrap();
        let now = super::DataBlockRef::new(&now).unwrap();
        assert_eq!(
            (now.stored_line(0), now.stored_line(1)),
            (&b"eins\0"[..], &b"two\0"[..])
        );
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

        // Lines: "ab" (len 2, stored 3), "한글" (len 6, stored 7), "" (len 0, stored 1)
        // Full 1..=3 ending at col 0: (2+1) + (6+1) + 0 = 10
        assert_eq!(super::region_bytes_from_offsets(0, 11, 0, 0), 10);
        // Tail 2..=3 ending at col 0: (6+1) + 0 = 7
        assert_eq!(super::region_bytes_from_offsets(3, 11, 0, 0), 7);
        // Partial end_col on line 2 (1..=2 ending at col 3 of 6): (2+1) + 3 = 6
        assert_eq!(super::region_bytes_from_offsets(0, 10, 6, 3), 6);
    }
}
