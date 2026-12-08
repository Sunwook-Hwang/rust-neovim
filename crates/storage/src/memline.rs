//! Cached lines and block-tree traversal compose the Rust memfile controller directly.
use crate::memfile::{self, Block, MemFile};
use crate::upcalls::{
    reovim_upcall_l2_ml_error, reovim_upcall_l2_ml_open_buffer, reovim_upcall_l2_undo_global_ptr,
    reovim_upcall_l3_utf_head_off, reovim_upcall_l3_utfc_ptr2len,
    reovim_upcall_opt_reovim_get_fileformat,
};
use reovim_base::{
    Position,
    allocation::{reovim_xfree, reovim_xmemdup, reovim_xmemdupz, reovim_xrealloc},
    garray::string_len,
    text_unicode::reovim_text_utflen,
    typed_refs::{
        BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveMemfileMut, MemfileTag,
        buf,
    },
};

use core::{
    ffi::{CStr, c_void},
    mem,
    ptr::{self, NonNull},
    sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, Ordering},
};
static LOWEST_MARKED: AtomicI32 = AtomicI32::new(0);
static RECURSIVE: AtomicI32 = AtomicI32::new(0);
static QUESTIONS: [u8; 4] = *b"???\0";
static FLUSHING: AtomicBool = AtomicBool::new(false);
static LAST_BUFFER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LAST_LINE: AtomicI32 = AtomicI32::new(0);
static LAST_CHUNK_LINE: AtomicI32 = AtomicI32::new(0);
static LAST_CHUNK: AtomicI32 = AtomicI32::new(0);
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
pub struct Stack {
    pub number: i64,
    pub low: i32,
    pub high: i32,
    pub index: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub lines: i32,
    pub bytes: i32,
}
#[repr(C)]
pub struct Lines {
    pub count: i32,
    pub file: *mut MemFile,
    pub stack: *mut Stack,
    pub top: i32,
    pub capacity: i32,
    pub flags: i32,
    pub text_length: i32,
    pub number: i32,
    pub text: *mut u8,
    pub byte_offset: usize,
    pub fileformat: i32,
    pub locked: *mut Block,
    pub low: i32,
    pub high: i32,
    pub added: i32,
    pub chunks: *mut Chunk,
    pub chunk_capacity: i32,
    pub chunk_count: i32,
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
const DATA_HEADER_BYTES: usize = mem::offset_of!(DataBlock, indices);
const POINTER_HEADER_BYTES: usize = mem::offset_of!(PointerBlock, entries);
/// `offsetof(buf_T, b_ml)`.
pub const LINES_OFFSET: usize = 8;
const BUF_LINES_STRUCT: FieldOffset<BufferTag, Lines> = FieldOffset::new(LINES_OFFSET);
const BUF_MEMFILE: FieldOffset<BufferTag, *mut c_void> = FieldOffset::new(memfile::BUFFER_MEMFILE);
/// `offsetof(buf_T, b_prev_line_count)`.
pub const PREVIOUS_LINES: usize = 12648;
/// `offsetof(buf_T, deleted_bytes)`.
pub const DELETED_BYTES: usize = 12712;
const BUF_DELETED_BYTES: FieldOffset<BufferTag, usize> = FieldOffset::new(DELETED_BYTES);
/// `offsetof(buf_T, deleted_bytes2)`.
pub const DELETED_BYTES2: usize = 12720;

#[inline(always)]
pub fn current() -> *mut *mut c_void {
    // SAFETY: Delegates to `reovim_upcall_l3_curbuf_ptr`.
    unsafe { reovim_upcall_l2_undo_global_ptr(21).cast() }
}

/// Returns a borrowed live mutable view of the current buffer when non-null.
#[inline]
pub(crate) fn current_live_mut<'a>() -> Option<LiveBufferMut<'a>> {
    // SAFETY: Runs on the main editor thread where `curbuf` is null or a live `buf_T*`.
    unsafe { LiveBufferMut::from_raw(*current()) }
}

/// Borrows the embedded [`Lines`] controller inside a live mutable buffer.
#[inline]
fn lines_mut<'a>(buf: &'a mut LiveBufferMut<'_>) -> &'a mut Lines {
    // SAFETY: `LiveBufferMut` guarantees `buf` is live for `'a` and `LINES_OFFSET` matches `buf_T.b_ml`.
    unsafe { &mut *buf.field_ptr(BUF_LINES_STRUCT) }
}

#[inline]
fn is_large_file(buf: &LiveBufferMut<'_>) -> bool {
    // SAFETY: `LiveBufferMut` guarantees `buf.as_ptr()` is a live `buf_T*`.
    unsafe { crate::large_file::is_active(buf.as_ptr()) }
}

#[inline]
fn ml_error(kind: i32, buf: &LiveBufferMut<'_>, arg: i64) {
    // SAFETY: `LiveBufferMut` guarantees `buf.as_ptr()` is a live `buf_T*` for error reporting.
    unsafe { reovim_upcall_l2_ml_error(kind, buf.as_ptr(), arg) }
}

#[inline]
fn text_utflen(bytes: &[u8]) -> (usize, usize) {
    let mut points = 0usize;
    let mut units = 0usize;
    // SAFETY: `bytes` is readable for `bytes.len()` bytes and output pointers are valid local refs.
    unsafe { reovim_text_utflen(bytes.as_ptr(), bytes.len(), &raw mut points, &raw mut units) };
    (points, units)
}

#[inline]
fn sha256_update(ctx: &mut reovim_base::sha256::Context, bytes: &[u8]) {
    // SAFETY: `ctx` is uniquely borrowed and `bytes` is readable for `bytes.len()` bytes.
    unsafe { reovim_base::sha256::reovim_sha256_update(ctx, bytes.as_ptr(), bytes.len()) }
}

#[inline]
fn dup_bytes(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `bytes` is readable for `bytes.len()` bytes and `reovim_xmemdup` allocates an owned copy.
    unsafe { reovim_xmemdup(bytes.as_ptr().cast(), bytes.len()).cast() }
}

#[inline]
fn free_raw_bytes(ptr: *mut u8) {
    if !ptr.is_null() {
        // SAFETY: Caller transfers ownership of a heap-allocated `xmalloc`/`xmemdup` line buffer.
        unsafe { reovim_xfree(ptr.cast()) };
    }
}

/// Non-`Copy` handle to a memfile `Block` currently locked in memory.
struct BlockHandle {
    ptr: NonNull<Block>,
}

impl BlockHandle {
    #[inline]
    fn as_ptr(&self) -> *mut Block {
        self.ptr.as_ptr()
    }

    /// Locks and borrows the underlying `DataBlock` or `PointerBlock` header and body disjointly.
    fn lock(&mut self) -> Option<LockedBlock<'_>> {
        // SAFETY: `BlockHandle` guarantees `self.ptr` points to a live locked `memfile::Block`
        // with an initialized `DataBlock` or `PointerBlock` payload whose bounds fit `block.data`.
        unsafe {
            let block = &mut *self.ptr.as_ptr();
            let raw_data = block.data.cast::<u8>();
            if raw_data.is_null() {
                return None;
            }
            let block_number = block.number;
            let block_pages = block.pages as i32;
            let id = ptr::read(raw_data.cast::<u16>());
            if id == DATA {
                let end = ptr::read(raw_data.cast::<DataBlock>()).end as usize;
                assert!(end >= DATA_HEADER_BYTES);
                let raw = core::slice::from_raw_parts_mut(raw_data, end);
                let (hdr_bytes, body) = raw.split_at_mut(DATA_HEADER_BYTES);
                let header = &mut *hdr_bytes.as_mut_ptr().cast::<DataBlock>();
                Some(LockedBlock::Data(LockedDataBlock {
                    number: block_number,
                    pages: block_pages,
                    header,
                    body,
                }))
            } else if id == POINTER {
                let maximum = usize::from(ptr::read(raw_data.cast::<PointerBlock>()).maximum);
                let total = POINTER_HEADER_BYTES + maximum * mem::size_of::<Entry>();
                let raw = core::slice::from_raw_parts_mut(raw_data, total);
                let (hdr_bytes, ent_bytes) = raw.split_at_mut(POINTER_HEADER_BYTES);
                let header = &mut *hdr_bytes.as_mut_ptr().cast::<PointerBlock>();
                let entries = core::slice::from_raw_parts_mut(
                    ent_bytes.as_mut_ptr().cast::<Entry>(),
                    maximum,
                );
                Some(LockedBlock::Pointer(LockedPointerBlock {
                    number: block_number,
                    header,
                    entries,
                }))
            } else {
                None
            }
        }
    }

    fn lock_data(&mut self) -> Option<LockedDataBlock<'_>> {
        match self.lock()? {
            LockedBlock::Data(db) => Some(db),
            LockedBlock::Pointer(_) => None,
        }
    }

    fn lock_pointer(&mut self) -> Option<LockedPointerBlock<'_>> {
        match self.lock()? {
            LockedBlock::Pointer(pb) => Some(pb),
            LockedBlock::Data(_) => None,
        }
    }
}

struct LockedDataBlock<'a> {
    number: i64,
    pages: i32,
    header: &'a mut DataBlock,
    body: &'a mut [u8],
}

impl<'a> LockedDataBlock<'a> {
    #[inline]
    fn addr_range(&self) -> (usize, usize) {
        let start = (&raw const *self.header) as usize;
        (start, start + self.header.end as usize)
    }

    #[inline]
    fn end(&self) -> u32 {
        self.header.end
    }

    #[inline]
    fn free(&self) -> u32 {
        self.header.free
    }

    #[inline]
    fn start(&self) -> u32 {
        self.header.start
    }

    #[inline]
    fn count(&self) -> usize {
        self.header.count.max(0) as usize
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
            self.header.end as usize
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

    #[inline]
    fn line_bytes(&self, i: usize) -> &[u8] {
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
        target_offset: i32,
        mut size: i32,
        dos: i32,
    ) -> (usize, i32, i32) {
        let text_end = self.line_end(start_index) as i32;
        let mut i = start_index;
        let mut extra = 0;
        loop {
            if target_offset < size + text_end - (self.index(i) & MASK) as i32 + dos {
                break;
            }
            if dos != 0 {
                size += 1;
            }
            if i == count - 1 {
                extra = 1;
                break;
            }
            i += 1;
        }
        (i, size, extra)
    }

    /// Replaces line `index` in place if `self.header.free >= extra`.
    fn replace_in_place(
        &mut self,
        count: usize,
        index: usize,
        new_bytes: &[u8],
        write_nul_byte: bool,
    ) -> Option<(usize, i32)> {
        let len_with_nul = new_bytes.len() as i32 + i32::from(write_nul_byte);
        let (start, old_len) = self.line_span(index);
        let extra = len_with_nul - old_len as i32;
        if (self.header.free as i32) < extra {
            return None;
        }
        if extra != 0 && index + 1 < count {
            let src_rel = self.header.start as usize - DATA_HEADER_BYTES;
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
        self.header.free = self.header.free.wrapping_sub(extra as u32);
        self.header.start = self.header.start.wrapping_sub(extra as u32);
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
        self.header.start = self.header.start.wrapping_sub(len_u32);
        self.header.free = self.header.free.wrapping_sub(needed);
        self.header.count += 1;
        let slot = (index + 1) as usize;
        let write_start = if count > index + 1 {
            let offset = if index < 0 {
                self.header.end as usize
            } else {
                (self.index(index as usize) & MASK) as usize
            };
            let old_start_rel = self.header.start as usize + len - DATA_HEADER_BYTES;
            let dst_rel = self.header.start as usize - DATA_HEADER_BYTES;
            let end_rel = offset - DATA_HEADER_BYTES;
            self.body.copy_within(old_start_rel..end_rel, dst_rel);
            let chunks = self.indices_chunks_mut(count as usize + 1);
            for i in (slot..count as usize).rev() {
                let shifted = u32::from_ne_bytes(chunks[i]).wrapping_sub(len_u32);
                chunks[i + 1] = shifted.to_ne_bytes();
            }
            (offset - len) as u32
        } else {
            self.header.start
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
        self.header.start = self.header.start.wrapping_sub(len);
        self.header.free = self.header.free.wrapping_sub(len + 4);
        let s = self.header.start;
        self.set_index(0, if mark { s | MARK } else { s });
        let rel = s as usize - DATA_HEADER_BYTES;
        self.body[rel..rel + text.len()].copy_from_slice(text);
    }

    fn append_raw_line(&mut self, slot: usize, text: &[u8], mark: bool) {
        let len = text.len() as u32;
        self.header.start = self.header.start.wrapping_sub(len);
        self.header.free = self.header.free.wrapping_sub(len + 4);
        let s = self.header.start;
        self.set_index(slot, if mark { s | MARK } else { s });
        let rel = s as usize - DATA_HEADER_BYTES;
        self.body[rel..rel + text.len()].copy_from_slice(text);
    }

    fn delete_range_at(&mut self, blk_count: usize, index: usize, k: usize, total_bytes: u32) {
        let text_start = self.header.start as usize;
        let lo_start = (self.index(index + k - 1) & MASK) as usize;
        let src_rel = text_start - DATA_HEADER_BYTES;
        let end_rel = lo_start - DATA_HEADER_BYTES;
        let dst_rel = text_start + total_bytes as usize - DATA_HEADER_BYTES;
        if end_rel > src_rel {
            self.body.copy_within(src_rel..end_rel, dst_rel);
        }
        let moved = blk_count - index - k;
        for j in 0..moved {
            let shifted = self.index(index + k + j).wrapping_add(total_bytes);
            self.set_index(index + j, shifted);
        }
        self.header.free = self.header.free.wrapping_add(total_bytes + 4 * k as u32);
        self.header.start = self.header.start.wrapping_add(total_bytes);
        self.header.count -= k as i64;
    }
}

struct LockedPointerBlock<'a> {
    number: i64,
    header: &'a mut PointerBlock,
    entries: &'a mut [Entry],
}

impl<'a> LockedPointerBlock<'a> {
    #[inline]
    fn active_entries(&self) -> &[Entry] {
        &self.entries[..usize::from(self.header.count)]
    }

    #[inline]
    fn active_entries_mut(&mut self) -> &mut [Entry] {
        let count = usize::from(self.header.count);
        &mut self.entries[..count]
    }
}

enum LockedBlock<'a> {
    Data(LockedDataBlock<'a>),
    Pointer(LockedPointerBlock<'a>),
}

enum NewDataSize {
    Pages(i64),
    MinBytes(i64),
}

impl Lines {
    #[inline]
    fn free_cached_text(&mut self) {
        free_raw_bytes(self.text);
        self.text = ptr::null_mut();
    }

    /// Borrows the valid cached bytes of `self.text`.
    fn cached_bytes(&self) -> &[u8] {
        if self.text.is_null() {
            return &[];
        }
        // SAFETY: When `self.text` is non-null inside an open `Lines` cache, it points to a
        // NUL-terminated line buffer of at least `self.text_length` bytes when `text_length > 0`.
        unsafe {
            let len = if self.text_length > 0 {
                self.text_length as usize
            } else {
                CStr::from_ptr(self.text.cast()).to_bytes_with_nul().len()
            };
            core::slice::from_raw_parts(self.text, len)
        }
    }

    fn stack_allocated_mut(&mut self) -> &mut [Stack] {
        let cap = self.capacity.max(0) as usize;
        if cap == 0 || self.stack.is_null() {
            &mut []
        } else {
            // SAFETY: `self.stack` is allocated for `self.capacity` zero-initialized `Stack` items.
            unsafe { core::slice::from_raw_parts_mut(self.stack, cap) }
        }
    }

    fn stack_slice_mut(&mut self) -> &mut [Stack] {
        let len = self.top.max(0) as usize;
        let allocated = self.stack_allocated_mut();
        let cap = allocated.len();
        &mut allocated[..len.min(cap)]
    }

    fn ensure_stack_slot(&mut self) -> usize {
        let top = self.top;
        if top == self.capacity {
            let old_cap = self.capacity.max(0) as usize;
            let new_cap = (self.capacity + 5).max(0) as usize;
            self.capacity += 5;
            // SAFETY: `self.stack` is null or `reovim_xrealloc`-managed; new slots are zero-initialized.
            unsafe {
                self.stack =
                    reovim_xrealloc(self.stack.cast(), mem::size_of::<Stack>() * new_cap).cast();
                for slot in old_cap..new_cap {
                    self.stack.add(slot).write(Stack {
                        number: 0,
                        low: 0,
                        high: 0,
                        index: 0,
                    });
                }
            }
        }
        self.top += 1;
        top as usize
    }

    fn chunks_cap_mut(&mut self) -> &mut [Chunk] {
        let cap = self.chunk_capacity.max(0) as usize;
        if cap == 0 || self.chunks.is_null() {
            &mut []
        } else {
            // SAFETY: `self.chunks` is allocated and initialized for `self.chunk_capacity` items.
            unsafe { core::slice::from_raw_parts_mut(self.chunks, cap) }
        }
    }

    fn ensure_chunks_cap(&mut self, min_free: i32) {
        let was_null = self.chunks.is_null();
        let (old_cap, new_cap) = if was_null {
            (0usize, 100usize)
        } else if self.chunk_count + min_free >= self.chunk_capacity {
            (
                self.chunk_capacity.max(0) as usize,
                (self.chunk_capacity * 3 / 2).max(self.chunk_count + min_free + 1) as usize,
            )
        } else {
            return;
        };
        self.chunk_capacity = new_cap as i32;
        // SAFETY: `self.chunks` is null or `reovim_xrealloc`-managed; new slots are zero-initialized.
        unsafe {
            self.chunks =
                reovim_xrealloc(self.chunks.cast(), mem::size_of::<Chunk>() * new_cap).cast();
            for slot in old_cap..new_cap {
                self.chunks.add(slot).write(Chunk { lines: 0, bytes: 0 });
            }
        }
        if was_null {
            self.chunk_count = 1;
            self.chunks_cap_mut()[0] = Chunk { lines: 1, bytes: 1 };
        }
    }
}

#[inline]
fn mf_get(mf: &LiveMemfileMut<'_>, number: i64, pages: u32) -> Option<BlockHandle> {
    // SAFETY: `mf.as_ptr()` is a live `MemFile` and returns null or a newly locked `Block`.
    let ptr = unsafe { memfile::reovim_mf_get(mf.as_ptr().cast(), number, pages) };
    NonNull::new(ptr).map(|ptr| BlockHandle { ptr })
}

#[inline]
fn mf_put(mf: &mut LiveMemfileMut<'_>, handle: BlockHandle, dirty: bool, infile: bool) {
    // SAFETY: `mf` is live and `handle` transfers back exclusive lock ownership of its `Block`.
    unsafe { memfile::reovim_mf_put(mf.as_ptr().cast(), handle.as_ptr(), dirty, infile) };
}

#[inline]
fn mf_free(mf: &mut LiveMemfileMut<'_>, handle: BlockHandle) {
    // SAFETY: `mf` is live and `handle` transfers exclusive lock ownership to be freed.
    unsafe { memfile::reovim_mf_free(mf.as_ptr().cast(), handle.as_ptr()) };
}

#[inline]
fn mf_new_data(
    mf: &mut LiveMemfileMut<'_>,
    negative: bool,
    size: NewDataSize,
) -> Option<BlockHandle> {
    // SAFETY: `mf` is live and `reovim_mf_new` returns a newly locked `DataBlock` allocation.
    unsafe {
        let m = &*mf.as_ptr().cast::<MemFile>();
        let page = i64::from(m.page_size);
        let pages = match size {
            NewDataSize::Pages(pages) => {
                assert!(pages >= 0);
                pages
            }
            NewDataSize::MinBytes(needed) => (needed + DATA_HEADER_BYTES as i64 + page - 1) / page,
        };
        let block = memfile::reovim_mf_new(mf.as_ptr().cast(), negative, pages as u32);
        let ptr = NonNull::new(block)?;
        let d = (*block).data.cast::<DataBlock>();
        let end = (pages as u32).wrapping_mul(m.page_size);
        (*d).id = DATA;
        (*d).start = end;
        (*d).end = end;
        (*d).free = datablock_initial_free(end);
        (*d).count = 0;
        Some(BlockHandle { ptr })
    }
}

#[inline]
fn mf_new_pointer(mf: &mut LiveMemfileMut<'_>) -> Option<BlockHandle> {
    // SAFETY: `mf` is live and `reovim_mf_new` returns a newly locked 1-page `PointerBlock`.
    unsafe {
        let block = memfile::reovim_mf_new(mf.as_ptr().cast(), false, 1);
        let ptr = NonNull::new(block)?;
        let m = &*mf.as_ptr().cast::<MemFile>();
        let p = (*block).data.cast::<PointerBlock>();
        (*p).id = POINTER;
        (*p).count = 0;
        (*p).maximum = pointer_block_max_entries(m.page_size);
        Some(BlockHandle { ptr })
    }
}

#[inline]
fn mf_translate_delete(mf: &mut LiveMemfileMut<'_>, number: i64) -> i64 {
    // SAFETY: `mf` is a live `MemFile` with a valid negative-number translation table.
    unsafe { memfile::reovim_mf_translate_delete(mf.as_ptr().cast(), number) }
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
pub fn last_buffer() -> *mut c_void {
    LAST_BUFFER.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_last_buffer(b: *mut c_void) {
    LAST_BUFFER.store(b, Ordering::Relaxed);
}
#[inline(always)]
pub fn clear_last_buffer() {
    LAST_BUFFER.store(ptr::null_mut(), Ordering::Relaxed);
}
#[inline(always)]
pub fn last_line() -> i32 {
    LAST_LINE.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_last_line(v: i32) {
    LAST_LINE.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub fn last_chunk_line() -> i32 {
    LAST_CHUNK_LINE.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_last_chunk_line(v: i32) {
    LAST_CHUNK_LINE.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub fn last_chunk() -> i32 {
    LAST_CHUNK.load(Ordering::Relaxed)
}
#[inline(always)]
pub fn set_last_chunk(v: i32) {
    LAST_CHUNK.store(v, Ordering::Relaxed);
}
#[inline(always)]
pub const fn allocate_lines() -> bool {
    false
}
/// Encodes the low 32 bits of `n` as little-endian bytes for swap headers.
#[inline]
pub(crate) fn long_to_le4(n: i64) -> [u8; 4] {
    (n as u32).to_le_bytes()
}

/// Decodes 4 little-endian bytes into an unsigned 32-bit value widened to `i64`.
#[inline]
pub(crate) fn le4_to_long(bytes: [u8; 4]) -> i64 {
    i64::from(u32::from_le_bytes(bytes))
}

/// Validates the swap header discriminator bytes (`"b0"`).
#[inline]
pub(crate) fn zero_block_has_valid_id(z: &ZeroBlock) -> bool {
    z.id == *b"b0"
}

/// Validates that all fixed-width C string fields in `ZeroBlock` are NUL-terminated.
#[inline]
pub(crate) fn zero_block_has_valid_strings(z: &ZeroBlock) -> bool {
    z.version.contains(&0)
        && z.user.contains(&0)
        && z.hostname.contains(&0)
        && z.filename[..890].contains(&0)
}

/// Returns `1` if any magic sentinel in `ZeroBlock` mismatches, `0` if all match.
#[inline]
pub(crate) fn zero_block_magic_wrong(z: &ZeroBlock) -> i32 {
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
    bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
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
/// Returns `Some((entry_index, child_low, child_high))`.
#[inline]
pub(crate) fn find_pointer_entry(
    entries: &[Entry],
    mut low: i32,
    line: i32,
) -> Option<(usize, i32, i32)> {
    for (index, entry) in entries.iter().enumerate() {
        let count = entry.count;
        low += count;
        if low > line {
            return Some((index, low - count, low - 1));
        }
    }
    None
}

/// Finds the chunk index and starting 1-based line number containing `line`.
#[inline]
pub(crate) fn find_chunk_for_line(chunks: &[Chunk], line: i32) -> (usize, i32) {
    let mut current_line = 1;
    let mut current_index = 0;
    while current_index + 1 < chunks.len() && line >= current_line + chunks[current_index].lines {
        current_line += chunks[current_index].lines;
        current_index += 1;
    }
    (current_index, current_line)
}

/// Advances through `chunks` for `reovim_ml_find_offset`, returning `(chunk_index, line, size)`.
#[inline]
pub(crate) fn find_chunk_for_offset(
    chunks: &[Chunk],
    n: i32,
    offset: i32,
    dos: i32,
) -> (usize, i32, i32) {
    let mut line = 1;
    let mut index = 0;
    let mut size = 0;
    while index + 1 < chunks.len() {
        let chunk = &chunks[index];
        if !((n != 0 && n >= line + chunk.lines)
            || (offset != 0 && offset > size + chunk.bytes + dos * chunk.lines))
        {
            break;
        }
        line += chunk.lines;
        size += chunk.bytes;
        if offset != 0 && dos != 0 {
            size += chunk.lines;
        }
        index += 1;
    }
    (index, line, size)
}

/// Coalesces or removes a chunk at `index` after a line deletion, returning the new `chunk_count`.
pub(crate) fn coalesce_chunk_after_delete(
    chunks: &mut [Chunk],
    mut count: usize,
    mut index: usize,
) -> usize {
    if index + 1 < count && chunks[index].lines + chunks[index + 1].lines <= 400 {
        index += 1;
    } else if index == 0 && chunks[index].lines <= 0 {
        count -= 1;
        chunks.copy_within(1..=count, 0);
        return count;
    } else if index == 0
        || (chunks[index].lines > 10 && chunks[index].lines + chunks[index - 1].lines > 400)
    {
        return count;
    }
    chunks[index - 1].lines += chunks[index].lines;
    chunks[index - 1].bytes += chunks[index].bytes;
    count -= 1;
    if index < count {
        chunks.copy_within(index + 1..=count, index);
    }
    count
}

pub unsafe fn lines(b: *mut c_void) -> *mut Lines {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { BufferRef::from_raw_unchecked(b).raw_field(LINES_OFFSET) }
}
pub unsafe fn indices(d: *mut DataBlock) -> *mut u32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { ptr::addr_of_mut!((*d).indices).cast() }
}
pub unsafe fn entries(p: *mut PointerBlock) -> *mut Entry {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { ptr::addr_of_mut!((*p).entries).cast() }
}
fn error_line(buf: &mut LiveBufferMut<'_>, n: i32) -> *mut u8 {
    let l = lines_mut(buf);
    l.text_length = 4;
    l.number = n;
    questions()
}

/// Returns the NUL-terminated line `n` as a borrowed byte slice (without trailing NUL) for internal callers.
pub(crate) fn ml_get_line_bytes<'a>(buf: &'a mut LiveBufferMut<'_>, n: i32) -> &'a [u8] {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_null() {
        return b"";
    }
    if n > l.count {
        return b"???";
    }
    let bytes = l.cached_bytes();
    &bytes[..bounded_cstr_len(bytes)]
}

/// Duplicates line `n` as a newly allocated NUL-terminated `xmemdup` C string.
pub(crate) fn ml_dup_line(buf: &mut LiveBufferMut<'_>, n: i32) -> *mut u8 {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_null() {
        return dup_bytes(b"\0");
    }
    if n > l.count {
        return dup_bytes(b"???\0");
    }
    let bytes = l.cached_bytes();
    let len = bounded_cstr_len(bytes);
    if len < bytes.len() {
        dup_bytes(&bytes[..=len])
    } else {
        let mut owned = Vec::with_capacity(len + 1);
        owned.extend_from_slice(&bytes[..len]);
        owned.push(0);
        dup_bytes(&owned)
    }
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

/// # Safety
/// Buffer and host fields are live; cached text may be invalidated by the original flush/read sequence.
pub unsafe extern "C-unwind" fn reovim_ml_get_impl(
    b: *mut c_void,
    n: i32,
    change: bool,
) -> *mut u8 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, n, change)
}

/// Whether `reovim_ml_get_impl(.., n, false, ..)` would return the cached line as is.
#[inline(always)]
fn read_cache_hit(l: &Lines, n: i32) -> bool {
    !l.file.is_null()
        && n <= l.count
        && l.number == n.max(1)
        && (!allocate_lines() || l.flags & (2 | 16) != 0)
}

fn ml_get_with_length_live(buf: &mut LiveBufferMut<'_>, n: i32) -> (*mut u8, i32) {
    let text = ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if !read_cache_hit(l, n) {
        return (text, ml_get_length_live(buf, n));
    }
    let len = if l.cached_bytes().first() == Some(&0) {
        0
    } else {
        assert!(l.text_length > 0);
        l.text_length - 1
    };
    (text, len)
}

/// `reovim_ml_get_impl(b, n, false)` followed by `reovim_ml_get_length(b, n)`.
/// When the second lookup would be a read-cache hit (the usual case) its result
/// is read from the cache directly instead of walking the lookup again; every
/// other case runs the original two calls, so results and side effects match.
///
/// # Safety
/// Same contract as `reovim_ml_get_impl` / `reovim_ml_get_length`.
#[inline]
pub unsafe fn ml_get_with_length(b: *mut c_void, n: i32) -> (*mut u8, i32) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return (ptr::null_mut(), 0);
    };
    ml_get_with_length_live(&mut buf, n)
}

#[inline(never)]
fn ml_get_impl_slow(buf: &mut LiveBufferMut<'_>, mut n: i32, change: bool) -> *mut u8 {
    {
        let l = lines_mut(buf);
        if l.file.is_null() {
            l.text_length = 1;
            return c"".as_ptr().cast_mut().cast();
        }
        if n > l.count {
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
            if lines_mut(buf).flags & (2 | 16) != 0 {
                ml_flush_live(buf, false);
            }
            let Some((ptr, len_with_nul)) = crate::large_file::get_line(buf.as_ref(), n) else {
                return error_line(buf, n);
            };
            let l = lines_mut(buf);
            l.text = ptr;
            l.text_length = len_with_nul as i32;
            l.number = n;
            l.byte_offset = 0;
            l.flags &= !(2 | 16);
        }
        if change {
            let need_dup = {
                let l = lines_mut(buf);
                l.flags & (2 | 16) == 0
            };
            if need_dup {
                let duped = dup_bytes(lines_mut(buf).cached_bytes());
                lines_mut(buf).text = duped;
            }
            let l = lines_mut(buf);
            l.flags |= 2 | 4 | 8 | 16;
            let len = l.cached_bytes().len();
            let deleted_end = len.saturating_sub(1);
            let snapshot = l.cached_bytes()[..deleted_end].to_vec();
            ml_deleted_len_live(buf, &snapshot);
        }
        return lines_mut(buf).text;
    }
    if lines_mut(buf).number != n {
        let next_byte_offset = {
            let l = lines_mut(buf);
            if !flushing()
                && l.number == n - 1
                && l.byte_offset > 0
                && !l.chunks.is_null()
                && l.chunk_count != -1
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
        let Some(mut handle) = ml_find_live(buf, n, 0x13) else {
            if recursive() == 0 {
                add_recursive(1);
                ml_error(1, buf, i64::from(n));
                add_recursive(-1);
            }
            return error_line(buf, n);
        };
        let index = (n - lines_mut(buf).low) as usize;
        let (start, end) = {
            let Some(db) = handle.lock_data() else {
                return error_line(buf, n);
            };
            let (start, len) = db.line_span(index);
            (start, start + len)
        };
        let text_ptr = handle
            .lock_data()
            .map_or(ptr::null_mut(), |mut db| db.line_mut_ptr(start));
        let l = lines_mut(buf);
        l.text = text_ptr;
        l.text_length = (end - start) as i32;
        l.number = n;
        l.byte_offset =
            if next_byte_offset > 0 && !flushing() && !l.chunks.is_null() && l.chunk_count != -1 {
                next_byte_offset
            } else {
                0
            };
        l.flags &= !(2 | 16);
    }
    if change {
        let l = lines_mut(buf);
        l.flags |= 4 | 8;
        if allocate_lines() && l.flags & 16 != 0 {
            l.flags |= 2;
        }
        let bytes = l.cached_bytes();
        let prefix = &bytes[..bounded_cstr_len(bytes)];
        let snapshot = prefix.to_vec();
        ml_deleted_len_live(buf, &snapshot);
    }
    if allocate_lines() && lines_mut(buf).flags & (2 | 16) == 0 {
        let duped = dup_bytes(lines_mut(buf).cached_bytes());
        let l = lines_mut(buf);
        l.text = duped;
        l.flags |= 16;
        if change {
            l.flags |= 2;
        }
    }
    lines_mut(buf).text
}

fn ml_get_length_live(buf: &mut LiveBufferMut<'_>, n: i32) -> i32 {
    ml_get_impl_live(buf, n, false);
    let l = lines_mut(buf);
    if l.file.is_null() {
        return 0;
    }
    if n > l.count {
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

/// # Safety
/// b is a live buffer; the returned cached line is checked before reading its length.
pub unsafe extern "C-unwind" fn reovim_ml_get_length(b: *mut c_void, n: i32) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    ml_get_length_live(&mut buf, n)
}

fn ml_deleted_len_live(buf: &mut LiveBufferMut<'_>, text: &[u8]) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    let bytes = text.len().wrapping_add(1);
    let d1 = buf.read(BUF_DELETED_BYTES).wrapping_add(bytes);
    buf.write(BUF_DELETED_BYTES, d1);
    let d2 = buf.read(buf::DELETED_BYTES2).wrapping_add(bytes);
    buf.write(buf::DELETED_BYTES2, d2);
    if buf.read(buf::UPDATE_NEED_CODEPOINTS) {
        let (points, units) = text_utflen(text);
        let cp = buf.read(buf::DELETED_CODEPOINTS) + points + 1;
        let cu = buf.read(buf::DELETED_CODEUNITS) + units + 1;
        buf.write(buf::DELETED_CODEPOINTS, cp);
        buf.write(buf::DELETED_CODEUNITS, cu);
    }
}

/// # Safety
/// b is live; input text is terminated and len follows Native's -1 or nonnegative prefix contract.
pub unsafe extern "C" fn reovim_ml_deleted_len(b: *mut c_void, text: *mut u8, mut len: isize) {
    if reovim_base::editor_globals::inhibit_delete_count() != 0 {
        return;
    }
    // SAFETY: Caller guarantees `b` is live and `text` obeys Native's `-1` or nonnegative length contract.
    let Some((mut buf, bytes)) = (unsafe {
        LiveBufferMut::from_raw(b).map(|buf| {
            if (0..=16).contains(&len) {
                let slice = core::slice::from_raw_parts(text, len as usize);
                len = bounded_cstr_len(slice) as isize;
            } else if len >= 0 {
                use reovim_base::libc_ext::strnlen;
                len = strnlen(text.cast(), len as usize) as isize;
            } else if len == -1 {
                len = string_len(text) as isize;
            }
            (buf, core::slice::from_raw_parts(text, len.max(0) as usize))
        })
    }) else {
        return;
    };
    ml_deleted_len_live(&mut buf, bytes);
}

fn ml_flush_deleted_live(buf: &mut LiveBufferMut<'_>) -> (usize, usize, usize) {
    let bytes = buf.read(BUF_DELETED_BYTES);
    let points = buf.read(buf::DELETED_CODEPOINTS);
    let units = buf.read(buf::DELETED_CODEUNITS);
    buf.write(BUF_DELETED_BYTES, 0);
    buf.write(buf::DELETED_CODEPOINTS, 0);
    buf.write(buf::DELETED_CODEUNITS, 0);
    (bytes, points, units)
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

fn ml_find_live(buf: &mut LiveBufferMut<'_>, n: i32, action: i32) -> Option<BlockHandle> {
    if is_large_file(buf) {
        return None;
    }
    {
        let l = lines_mut(buf);
        if !l.locked.is_null() {
            if action & 0x10 != 0 && l.low <= n && l.high >= n {
                if action == 0x12 {
                    l.added += 1;
                    l.high += 1;
                } else if action == 0x11 {
                    l.added -= 1;
                    l.high -= 1;
                }
                return NonNull::new(l.locked).map(|ptr| BlockHandle { ptr });
            }
            let locked = l.locked;
            let dirty = l.flags & 4 != 0;
            let dirty_mod = l.flags & 8 != 0;
            let added = l.added;
            l.locked = ptr::null_mut();
            if let (Some(mut mf), Some(ptr)) = (
                buf.linked_mut::<MemfileTag>(BUF_MEMFILE),
                NonNull::new(locked),
            ) {
                mf_put(&mut mf, BlockHandle { ptr }, dirty, dirty_mod);
            }
            if added != 0 {
                ml_lineadd_live(buf, added);
            }
        }
    }
    if action == 2 {
        return None;
    }
    let mut number = 1i64;
    let mut pages = 1;
    let mut low = 1;
    let mut high = lines_mut(buf).count;
    if action == 0x13 {
        let l = lines_mut(buf);
        let top_found = {
            let stack_slice = l.stack_slice_mut();
            find_stack_level(stack_slice, n).map(|top| {
                let frame = &stack_slice[top];
                (top, frame.number, frame.low, frame.high)
            })
        };
        if let Some((top, frame_nr, frame_low, frame_high)) = top_found {
            number = frame_nr;
            low = frame_low;
            high = frame_high;
            l.top = top as i32;
        } else {
            l.top = 0;
        }
    } else {
        lines_mut(buf).top = 0;
    }
    while let Some(mut handle) = buf
        .linked_mut::<MemfileTag>(BUF_MEMFILE)
        .and_then(|mf| mf_get(&mf, number, pages as u32))
    {
        if action == 0x12 {
            high += 1;
        } else if action == 0x11 {
            high -= 1;
        }
        match handle.lock() {
            Some(LockedBlock::Data(_)) => {
                let block_ptr = handle.as_ptr();
                let l = lines_mut(buf);
                l.locked = block_ptr;
                l.low = low;
                l.high = high;
                l.added = 0;
                l.flags &= !(4 | 8);
                return Some(handle);
            }
            Some(LockedBlock::Pointer(mut pb)) => {
                let found = find_pointer_entry(pb.active_entries(), low, n);
                let Some((index, child_low, child_high)) = found else {
                    let count = lines_mut(buf).count;
                    if n > count {
                        ml_error(3, buf, i64::from(n - count));
                    } else {
                        ml_error(4, buf, number);
                    }
                    if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                        mf_put(&mut mf, handle, false, false);
                    }
                    break;
                };
                let frame_nr = number;
                let frame_low = low;
                let frame_high = high;
                let mut dirty = false;
                let next_nr;
                {
                    let entry = &mut pb.active_entries_mut()[index];
                    number = entry.number;
                    pages = entry.pages;
                    low = child_low;
                    high = child_high;
                    next_nr = number;
                }
                if next_nr < 0
                    && let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE)
                {
                    let translated = mf_translate_delete(&mut mf, next_nr);
                    if next_nr != translated {
                        number = translated;
                        pb.active_entries_mut()[index].number = number;
                        dirty = true;
                    }
                }
                if action == 0x11 {
                    pb.active_entries_mut()[index].count -= 1;
                    dirty = true;
                } else if action == 0x12 {
                    pb.active_entries_mut()[index].count += 1;
                    dirty = true;
                }

                {
                    let l = lines_mut(buf);
                    let top = l.ensure_stack_slot();
                    l.stack_slice_mut()[top] = Stack {
                        number: frame_nr,
                        low: frame_low,
                        high: frame_high,
                        index: index as i32,
                    };
                }
                if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                    mf_put(&mut mf, handle, dirty, false);
                }
            }
            None => {
                ml_error(2, buf, 0);
                if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                    mf_put(&mut mf, handle, false, false);
                }
                break;
            }
        }
    }
    if action == 0x11 {
        ml_lineadd_live(buf, 1);
    } else if action == 0x12 {
        ml_lineadd_live(buf, -1);
    }
    lines_mut(buf).top = 0;
    None
}

/// # Safety
/// Tree stack and Native maps share live ownership; failed insertion/deletion restores original counts.
pub unsafe extern "C-unwind" fn reovim_ml_find(b: *mut c_void, n: i32, action: i32) -> *mut Block {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return ptr::null_mut();
    };
    ml_find_live(&mut buf, n, action).map_or(ptr::null_mut(), |h| h.as_ptr())
}

fn ml_add_stack_live(buf: &mut LiveBufferMut<'_>) -> i32 {
    lines_mut(buf).ensure_stack_slot() as i32
}

/// # Safety
/// The stack is owned by the buffer; reallocation preserves the Native growth increment.
pub unsafe extern "C" fn reovim_ml_add_stack(b: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return 0;
    };
    ml_add_stack_live(&mut buf)
}

fn ml_lineadd_live(buf: &mut LiveBufferMut<'_>, count: i32) {
    let mut index = lines_mut(buf).top - 1;
    while index >= 0 {
        let (frame_nr, branch_idx) = {
            let l = lines_mut(buf);
            let frame = &l.stack_slice_mut()[index as usize];
            (frame.number, frame.index)
        };
        let Some(mut handle) = buf
            .linked_mut::<MemfileTag>(BUF_MEMFILE)
            .and_then(|mf| mf_get(&mf, frame_nr, 1))
        else {
            break;
        };
        let Some(mut pb) = handle.lock_pointer() else {
            if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                mf_put(&mut mf, handle, false, false);
            }
            ml_error(5, buf, 0);
            break;
        };
        pb.active_entries_mut()[branch_idx as usize].count += count;

        lines_mut(buf).stack_slice_mut()[index as usize].high += count;
        if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
            mf_put(&mut mf, handle, true, false);
        }
        index -= 1;
    }
}

/// # Safety
/// Every active stack entry points to the Native pointer tree and its selected branch.
pub unsafe extern "C-unwind" fn reovim_ml_lineadd(b: *mut c_void, count: i32) {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    ml_lineadd_live(&mut buf, count);
}

fn flush_large_file_cached_bytes(buf: &mut LiveBufferMut<'_>) {
    let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
    buf.write(buf::FLUSH_COUNT, flush_count);
    bump_edit_generation();
    let (number, bytes) = {
        let l = lines_mut(buf);
        (l.number, l.cached_bytes().to_vec())
    };
    let _ = crate::large_file::replace_line(buf.as_ref(), number, &bytes);
    let l = lines_mut(buf);
    l.flags |= 4 | 8;
    l.chunk_count = -1;
}

/// Flushes a dirty cached current line (`ML_LINE_DIRTY`) into `LargeFileStore` and releases
/// the cached line buffer (matching `reovim_ml_flush` invariants) so `large_file::stream_write_fd`
/// observes the latest edit without leaking `(*l).text`.
///
/// # Safety
/// `b` must be a live main-thread `buf_T *`.
pub unsafe fn sync_dirty_large_file_line(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live main-thread `buf_T *`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
        return;
    };
    if !is_large_file(&buf) {
        return;
    }
    {
        let l = lines_mut(&mut buf);
        if l.number == 0 || l.file.is_null() || (l.flags & 2) == 0 || l.text.is_null() {
            return;
        }
    }
    flush_large_file_cached_bytes(&mut buf);
    let l = lines_mut(&mut buf);
    if l.flags & (2 | 16) != 0 {
        l.free_cached_text();
    }
    l.flags &= !(2 | 16);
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
    handle: &mut BlockHandle,
    n: i32,
    new_bytes: &[u8],
    write_nul_byte: bool,
    record_deleted_if_callbacks: bool,
) -> Option<(*mut u8, i32)> {
    let (low, high) = {
        let l = lines_mut(buf);
        (l.low, l.high)
    };
    let count = (high - low + 1) as usize;
    let index = (n - low) as usize;
    let deleted_copy = {
        let db = handle.lock_data()?;
        let (_, old_len) = db.line_span(index);
        let len_with_nul = new_bytes.len() as i32 + i32::from(write_nul_byte);
        let extra = len_with_nul - old_len as i32;
        if (db.free() as i32) < extra {
            return None;
        }
        if record_deleted_if_callbacks && buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0 {
            Some(db.line_bytes(index)[..old_len - 1].to_vec())
        } else {
            None
        }
    };
    if let Some(old_bytes) = deleted_copy {
        ml_deleted_len_live(buf, &old_bytes);
    }
    let (dst, extra) = {
        let mut db = handle.lock_data()?;
        let (new_start, extra) = db.replace_in_place(count, index, new_bytes, write_nul_byte)?;
        (db.line_mut_ptr(new_start), extra)
    };
    lines_mut(buf).flags |= 4 | 8;
    bump_edit_generation();
    Some((dst, extra))
}

fn ml_flush_live(buf: &mut LiveBufferMut<'_>, noalloc: bool) {
    {
        let l = lines_mut(buf);
        if l.number == 0 || l.file.is_null() {
            return;
        }
    }
    if is_large_file(buf) {
        if lines_mut(buf).flags & 2 != 0 {
            if flushing() {
                return;
            }
            set_flushing(true);
            flush_large_file_cached_bytes(buf);
            set_flushing(false);
        }
        let l = lines_mut(buf);
        if !noalloc && l.flags & (2 | 16) != 0 {
            l.free_cached_text();
        }
        l.flags &= !(2 | 16);
        l.byte_offset = 0;
        l.number = 0;
        return;
    }
    if lines_mut(buf).flags & 2 != 0 {
        if flushing() {
            return;
        }
        set_flushing(true);
        let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
        buf.write(buf::FLUSH_COUNT, flush_count);
        bump_edit_generation();
        let (n, text_ptr, cached_copy) = {
            let l = lines_mut(buf);
            (l.number, l.text, l.cached_bytes().to_vec())
        };
        if let Some(mut handle) = ml_find_live(buf, n, 0x13) {
            let replaced =
                datablock_replace_in_place(buf, &mut handle, n, &cached_copy, false, false);
            if let Some((_, extra)) = replaced {
                if extra != 0 {
                    ml_update_chunk_live(buf, n, extra, 3);
                }
            } else {
                let index = (n - lines_mut(buf).low) as usize;
                let marked = handle.lock_data().is_some_and(|db| db.is_marked(index));

                ml_append_live(buf, n, &cached_copy, if marked { 2 } else { 0 });
                ml_delete_live(buf, n, 0);
            }
        } else {
            ml_error(6, buf, i64::from(n));
        }
        if !noalloc {
            free_raw_bytes(text_ptr);
        }
        set_flushing(false);
    } else if lines_mut(buf).flags & 16 != 0 {
        assert!(!noalloc);
        lines_mut(buf).free_cached_text();
    }
    let l = lines_mut(buf);
    l.flags &= !(2 | 16);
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

/// # Safety
/// The page count fits the Native unsigned block size; the allocated block remains locked.
pub unsafe extern "C" fn reovim_ml_new_data(
    m: *mut MemFile,
    negative: bool,
    pages: i64,
) -> *mut Block {
    // SAFETY: Caller guarantees `m` is a live `MemFile*`.
    let Some(mut mf) = (unsafe { LiveMemfileMut::from_raw(m.cast()) }) else {
        return ptr::null_mut();
    };
    mf_new_data(&mut mf, negative, NewDataSize::Pages(pages))
        .map_or(ptr::null_mut(), |h| h.as_ptr())
}

/// # Safety
/// Native page size can hold the pointer header; the new block remains locked.
pub unsafe extern "C" fn reovim_ml_new_pointer(m: *mut MemFile) -> *mut Block {
    // SAFETY: Caller guarantees `m` is a live `MemFile*`.
    let Some(mut mf) = (unsafe { LiveMemfileMut::from_raw(m.cast()) }) else {
        return ptr::null_mut();
    };
    mf_new_pointer(&mut mf).map_or(ptr::null_mut(), |h| h.as_ptr())
}

fn ml_replace_finish_owned(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    text: *mut u8,
    len_with_nul: i32,
    noalloc: bool,
) -> i32 {
    if lines_mut(buf).number != n {
        ml_flush_live(buf, false);
    }
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0 {
        let old = ml_get_line_bytes(buf, n).to_vec();
        ml_deleted_len_live(buf, &old);
    }
    let l = lines_mut(buf);
    if l.flags & (2 | 16) != 0 {
        l.free_cached_text();
    }
    l.text = text;
    l.text_length = len_with_nul;
    l.number = n;
    l.flags = (l.flags | 2) & !1;
    bump_edit_generation();
    if noalloc {
        ml_flush_live(buf, true);
    }
    1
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
        if lines_mut(&mut buf).file.is_null() && reovim_upcall_l2_ml_open_buffer() == 0 {
            return 0;
        }
        if copy && !noalloc && !is_large_file(&buf) {
            let cache_num = lines_mut(&mut buf).number;
            if cache_num != n {
                ml_flush_live(&mut buf, false);
            } else if lines_mut(&mut buf).flags & (2 | 16) != 0 {
                let l = lines_mut(&mut buf);
                let prev = l.text;
                let aliases_prev = (text as usize) >= (prev as usize)
                    && (text as usize) < (prev as usize) + l.text_length.max(0) as usize;
                if !aliases_prev {
                    l.free_cached_text();
                    l.flags &= !(2 | 16);
                }
            }
            if lines_mut(&mut buf).flags & (2 | 16) == 0
                && let Some(mut handle) = ml_find_live(&mut buf, n, 0x13)
            {
                let aliases_block = handle.lock_data().is_none_or(|db| {
                    let (blk_start, blk_end) = db.addr_range();
                    let text_addr = text as usize;
                    text_addr >= blk_start && text_addr < blk_end
                });
                if !aliases_block {
                    let new_slice = core::slice::from_raw_parts(text, length);
                    if let Some((dst, extra)) =
                        datablock_replace_in_place(&mut buf, &mut handle, n, new_slice, true, true)
                    {
                        let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
                        buf.write(buf::FLUSH_COUNT, flush_count);
                        let new_len = (length as i32).wrapping_add(1);
                        let l = lines_mut(&mut buf);
                        l.text = dst;
                        l.text_length = new_len;
                        l.number = n;
                        l.byte_offset = 0;
                        l.flags &= !(1 | 2 | 16);
                        if extra != 0 {
                            ml_update_chunk_live(&mut buf, n, extra, 3);
                        }
                        return 1;
                    }
                }
            }
        }
        if copy {
            assert!(!noalloc);
            text = reovim_xmemdupz(text.cast(), length).cast();
        }
        ml_replace_finish_owned(&mut buf, n, text, (length as i32).wrapping_add(1), noalloc)
    }
}

fn ml_mark_live(buf: &mut LiveBufferMut<'_>, n: i32) {
    {
        let l = lines_mut(buf);
        if n < 1 || n > l.count || l.file.is_null() {
            return;
        }
    }
    if lowest() == 0 || lowest() > n {
        set_lowest(n);
    }
    if crate::large_file::set_marked(buf.as_ref(), n, true) {
        lines_mut(buf).flags |= 4;
        return;
    }
    let Some(mut handle) = ml_find_live(buf, n, 0x13) else {
        return;
    };
    let index = (n - lines_mut(buf).low) as usize;
    if let Some(mut db) = handle.lock_data() {
        db.set_mark(index);
    }
    lines_mut(buf).flags |= 4;
}

/// # Safety
/// Current buffer marking cannot switch buffers, as in Native global command traversal.
pub unsafe extern "C-unwind" fn reovim_ml_mark(n: i32) {
    let Some(mut buf) = current_live_mut() else {
        return;
    };
    ml_mark_live(&mut buf, n);
}

fn ml_first_marked_live(buf: &mut LiveBufferMut<'_>) -> i32 {
    if lines_mut(buf).file.is_null() {
        return 0;
    }
    let mut n = lowest();
    if n <= 0 {
        return 0;
    }
    if let Some(found) = crate::large_file::pop_first_marked(buf.as_ref(), n.max(1)) {
        if found > 0 {
            lines_mut(buf).flags |= 4;
            set_lowest(found + 1);
        }
        return found;
    }
    while n <= lines_mut(buf).count {
        let Some(mut handle) = ml_find_live(buf, n, 0x13) else {
            return 0;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let count = (high - low + 1) as usize;
        let found_idx = handle
            .lock_data()
            .and_then(|mut db| db.pop_first_marked(count, (n - low).max(0) as usize));
        if let Some(found_idx) = found_idx {
            let found_line = low + found_idx as i32;
            lines_mut(buf).flags |= 4;
            set_lowest(found_line + 1);
            return found_line;
        }
        n = high + 1;
    }
    0
}

/// # Safety
/// Current-buffer mark scanning follows the Native lowest-marked and block traversal contracts.
pub unsafe extern "C-unwind" fn reovim_ml_first_marked() -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_first_marked_live(&mut buf)
}

fn ml_clear_marked_live(buf: &mut LiveBufferMut<'_>) {
    if lines_mut(buf).file.is_null() {
        return;
    }
    let mut n = lowest();
    if n <= 0 {
        return;
    }
    if crate::large_file::clear_marked(buf.as_ref()) {
        lines_mut(buf).flags |= 4;
        set_lowest(0);
        return;
    }
    while n <= lines_mut(buf).count {
        let Some(mut handle) = ml_find_live(buf, n, 0x13) else {
            return;
        };
        let (low, high) = {
            let l = lines_mut(buf);
            (l.low, l.high)
        };
        let count = (high - low + 1) as usize;
        let cleared = handle
            .lock_data()
            .is_some_and(|mut db| db.clear_marked(count, (n - low).max(0) as usize));
        if cleared {
            lines_mut(buf).flags |= 4;
        }
        n = high + 1;
    }
    set_lowest(0);
}

/// # Safety
/// Mark scanning operates only on the current live buffer and clears original mark bits.
pub unsafe extern "C-unwind" fn reovim_ml_clear_marked() {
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
/// # Safety
/// Output has four writable bytes and may be unaligned.
pub unsafe extern "C" fn reovim_ml_long_to_bytes(n: i64, s: *mut u8) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        ptr::copy_nonoverlapping(long_to_le4(n).as_ptr(), s, 4);
    }
}
/// # Safety
/// Input has four readable bytes and may be unaligned.
pub unsafe extern "C" fn reovim_ml_bytes_to_long(s: *const u8) -> i64 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { le4_to_long(ptr::read_unaligned(s.cast::<[u8; 4]>())) }
}
/// # Safety
/// ZeroBlock is the exact Native swap-header layout with initialized discriminator bytes.
pub unsafe extern "C" fn reovim_ml_check_id(z: *const ZeroBlock) -> bool {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { zero_block_has_valid_id(&*z) }
}
/// # Safety
/// Only initialized bounded byte arrays of the disk header are inspected.
pub unsafe extern "C" fn reovim_ml_check_strings(z: *const ZeroBlock) -> bool {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { zero_block_has_valid_strings(&*z) }
}
/// # Safety
/// Initialized magic fields use the Native ABI; signed short conversion preserves the format.
pub unsafe extern "C" fn reovim_ml_magic_wrong(z: *const ZeroBlock) -> i32 {
    // SAFETY: Caller provides a valid, initialized `ZeroBlock` pointer.
    unsafe { zero_block_magic_wrong(&*z) }
}
/// # Safety
/// Native current buffer is live and line numbers follow ml_get's contract.
pub unsafe extern "C-unwind" fn reovim_ml_get(n: i32) -> *mut u8 {
    let Some(mut buf) = current_live_mut() else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, n, false)
}
/// # Safety
/// Buffer and requested line obey ml_get_buf's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_get_buf(b: *mut c_void, n: i32) -> *mut u8 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*`.
    let Some(mut buf) = (unsafe { LiveBufferMut::from_raw(b) }) else {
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
/// # Safety
/// Current buffer is live and line number follows ml_get_len's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_length(n: i32) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_get_length_live(&mut buf, n)
}
/// # Safety
/// Current buffer is live and cached-line flags are initialized.
pub unsafe extern "C" fn reovim_ml_allocated() -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    lines_mut(&mut buf).flags & 2
}
/// # Safety
/// Current buffer and deleted text obey the Native length-count contract.
pub unsafe extern "C" fn reovim_ml_current_deleted(text: *mut u8, len: isize) {
    // SAFETY: Caller guarantees `curbuf` is live and `text` obeys Native's length contract.
    unsafe { reovim_ml_deleted_len(*current(), text, len) }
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
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let len = if text.is_null() {
            usize::MAX
        } else {
            string_len(text)
        };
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
    unsafe { reovim_ml_replace_buf(*current(), n, text, copy, false) }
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
    unsafe { reovim_ml_replace(*current(), n, text, len, copy, false) }
}
/// Returns whether buffer `b` has any active `nvim_buf_attach` channels or callbacks.
///
/// # Safety
/// `b` points to a live buffer.
#[inline]
pub unsafe fn reovim_ml_has_update_listeners(b: *mut c_void) -> bool {
    // SAFETY: `b` is a live buffer; `size` is the first `usize` field of both `kvec_t` vectors.
    let Some(live) = (unsafe { LiveBuffer::from_raw(b) }) else {
        return false;
    };
    live.read(buf::UPDATE_CHANNELS_SIZE) != 0 || live.read(buf::UPDATE_CALLBACKS_SIZE) != 0
}

fn ml_replace_bytes_live(buf: &mut LiveBufferMut<'_>, n: i32, bytes: &[u8], noalloc: bool) -> i32 {
    if !noalloc && !is_large_file(buf) {
        let cache_num = lines_mut(buf).number;
        if cache_num != n {
            ml_flush_live(buf, false);
        } else if lines_mut(buf).flags & (2 | 16) != 0 {
            let l = lines_mut(buf);
            l.free_cached_text();
            l.flags &= !(2 | 16);
        }
        if lines_mut(buf).flags & (2 | 16) == 0
            && let Some(mut handle) = ml_find_live(buf, n, 0x13)
            && let Some((dst, extra)) =
                datablock_replace_in_place(buf, &mut handle, n, bytes, true, true)
        {
            let flush_count = buf.read(buf::FLUSH_COUNT) + 1;
            buf.write(buf::FLUSH_COUNT, flush_count);
            let new_len = (bytes.len() as i32).wrapping_add(1);
            let l = lines_mut(buf);
            l.text = dst;
            l.text_length = new_len;
            l.number = n;
            l.byte_offset = 0;
            l.flags &= !(1 | 2 | 16);
            if extra != 0 {
                ml_update_chunk_live(buf, n, extra, 3);
            }
            return 1;
        }
    }
    let mut with_nul = Vec::with_capacity(bytes.len() + 1);
    with_nul.extend_from_slice(bytes);
    with_nul.push(0);
    let owned = dup_bytes(&with_nul);
    ml_replace_finish_owned(buf, n, owned, with_nul.len() as i32, noalloc)
}

/// Overwrites line `n` in place inside its memline data block when its byte length is unchanged
/// and no `on_bytes` update callbacks or dirty/allocated cached line flags are active.
/// Returns `true` if replaced in place, `false` if the caller should fall back to `ml_replace`.
///
/// # Safety
/// Current buffer and host pointers are live; `new_bytes` contains no interior NUL bytes.
pub unsafe fn reovim_ml_replace_same_len_in_place(n: i32, new_bytes: &[u8]) -> bool {
    let Some(mut buf) = current_live_mut() else {
        return false;
    };
    let expected_len = (new_bytes.len() as i32).wrapping_add(1);
    {
        let updates_active = buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0;
        let l = lines_mut(&mut buf);
        if l.number != n
            || l.flags & (2 | 16) != 0
            || l.file.is_null()
            || l.text_length != expected_len
            || updates_active
        {
            return false;
        }
    }
    let Some(mut handle) = ml_find_live(&mut buf, n, 0x13) else {
        return false;
    };
    let (low, _high) = {
        let l = lines_mut(&mut buf);
        (l.low, l.high)
    };
    let index = (n - low) as usize;
    let old = {
        let Some(mut db) = handle.lock_data() else {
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
    l.text = old;
    l.flags |= 4 | 8;
    true
}

fn ml_append_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    let len = text.len() as i32;
    {
        let l = lines_mut(buf);
        if n > l.count || l.file.is_null() {
            return 0;
        }
    }
    if lowest() != 0 && lowest() > n {
        set_lowest(n + 1);
    }
    if is_large_file(buf) {
        ml_flush_live(buf, false);
        if !crate::large_file::insert_line(buf.as_ref(), n, text) {
            return 0;
        }
        if flags & 2 != 0 {
            crate::large_file::set_marked(buf.as_ref(), n + 1, true);
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let count = lines_mut(buf).count;
            buf.write(buf::PREV_LINE_COUNT, count);
        }
        let l = lines_mut(buf);
        l.flags = (l.flags & !1) | 4 | 8;
        l.count += 1;
        l.number = 0;
        l.chunk_count = -1;
        return 1;
    }
    let mut needed = i64::from(len) + 4;
    let mut handle = match ml_find_live(buf, if n == 0 { 1 } else { n }, 0x12) {
        Some(h) => h,
        None => return 0,
    };
    lines_mut(buf).flags &= !1;
    let mut index = if n == 0 { -1 } else { n - lines_mut(buf).low };
    let mut count = {
        let l = lines_mut(buf);
        l.high - l.low
    };
    let need_next_block = {
        let l_count = lines_mut(buf).count;
        let Some(db) = handle.lock_data() else {
            return 0;
        };
        i64::from(db.free()) < needed && index == count - 1 && n < l_count
    };
    if need_next_block {
        {
            let l = lines_mut(buf);
            l.added -= 1;
            l.high -= 1;
        }

        handle = match ml_find_live(buf, n + 1, 0x12) {
            Some(h) => h,
            None => return 0,
        };
        index = -1;
        let l = lines_mut(buf);
        count = l.high - l.low;
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        let cur_count = lines_mut(buf).count;
        buf.write(buf::PREV_LINE_COUNT, cur_count);
    }
    lines_mut(buf).count += 1;
    let fits_in_block = handle
        .lock_data()
        .is_some_and(|db| i64::from(db.free()) >= needed);
    if fits_in_block {
        {
            let Some(mut db) = handle.lock_data() else {
                return 0;
            };
            db.insert_line_at(count, index, text, flags & 2 != 0);
        }
        let l = lines_mut(buf);
        l.flags |= 4;
        if flags & 1 == 0 {
            l.flags |= 8;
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
                let Some(db) = handle.lock_data() else {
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
        let Some(new_handle) = buf
            .linked_mut::<MemfileTag>(BUF_MEMFILE)
            .and_then(|mut mf| mf_new_data(&mut mf, flags & 1 != 0, NewDataSize::MinBytes(needed)))
        else {
            return 0;
        };
        assert_ne!(handle.as_ptr(), new_handle.as_ptr());
        let (mut left_h, mut right_h, mut left_count, mut right_count) = if index < 0 {
            (new_handle, handle, 0, count)
        } else {
            (handle, new_handle, count, 0)
        };
        let (mut left_nr, mut right_nr, mut left_pages, mut right_pages);
        {
            let Some(mut dl) = left_h.lock_data() else {
                return 0;
            };
            let Some(mut dr) = right_h.lock_data() else {
                return 0;
            };
            left_nr = dl.number;
            right_nr = dr.number;
            left_pages = dl.pages;
            right_pages = dr.pages;
            if !in_left {
                dr.prepend_raw_line(text, flags & 2 != 0);
                right_count += 1;
            }
            if moved != 0 {
                let dr_new_start = dr.header.start.wrapping_sub(data_moved as u32);
                dr.header.start = dr_new_start;
                dr.header.free = dr.header.free.wrapping_sub(total_moved as u32);
                let dl_rel = dl.header.start as usize - DATA_HEADER_BYTES;
                let dr_rel = dr_new_start as usize - DATA_HEADER_BYTES;
                let moved_bytes = data_moved as usize;
                dr.body[dr_rel..dr_rel + moved_bytes]
                    .copy_from_slice(&dl.body[dl_rel..dl_rel + moved_bytes]);
                let offset = dr_new_start.wrapping_sub(dl.header.start);
                dl.header.start = dl.header.start.wrapping_add(data_moved as u32);
                dl.header.free = dl.header.free.wrapping_add(total_moved as u32);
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
            dl.header.count = i64::from(left_count);
            dr.header.count = i64::from(right_count);
        }
        let (mut old_left, mut old_right) = if index < 0 {
            (n + 1, 0)
        } else {
            (0, if in_left { n + 2 } else { n + 1 })
        };
        if moved != 0 || in_left {
            lines_mut(buf).flags |= 4;
        }
        if flags & 1 == 0 && index >= 0 && in_left {
            lines_mut(buf).flags |= 8;
        }
        let new_put = if index < 0 { left_h } else { right_h };
        if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
            mf_put(&mut mf, new_put, true, false);
        }
        let lineadd = {
            let l = lines_mut(buf);
            let a = l.added;
            l.added = 0;
            a
        };
        ml_find_live(buf, 0, 2);
        let mut stack_index = lines_mut(buf).top - 1;
        while stack_index >= 0 {
            let (frame_nr, branch) = {
                let l = lines_mut(buf);
                let frame = &l.stack_slice_mut()[stack_index as usize];
                (frame.number, frame.index)
            };
            let Some(mut ptr_h) = buf
                .linked_mut::<MemfileTag>(BUF_MEMFILE)
                .and_then(|mf| mf_get(&mf, frame_nr, 1))
            else {
                return 0;
            };
            let room_in_parent = match ptr_h.lock_pointer() {
                Some(pb) => pb.header.count < pb.header.maximum,
                None => {
                    ml_error(7, buf, 0);
                    if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                        mf_put(&mut mf, ptr_h, false, false);
                    }
                    return 0;
                }
            };
            if room_in_parent {
                {
                    let Some(pb) = ptr_h.lock_pointer() else {
                        return 0;
                    };
                    let p_count = usize::from(pb.header.count);
                    let branch_u = branch as usize;
                    if branch_u + 1 < p_count {
                        pb.entries.copy_within(branch_u + 1..p_count, branch_u + 2);
                    }
                    pb.header.count += 1;
                    pb.entries[branch_u].count = left_count;
                    pb.entries[branch_u].number = left_nr;
                    pb.entries[branch_u].pages = left_pages;
                    pb.entries[branch_u + 1].count = right_count;
                    pb.entries[branch_u + 1].number = right_nr;
                    pb.entries[branch_u + 1].pages = right_pages;
                    if old_left != 0 {
                        pb.entries[branch_u].old_line = old_left;
                    }
                    if old_right != 0 {
                        pb.entries[branch_u + 1].old_line = old_right;
                    }
                }
                if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                    mf_put(&mut mf, ptr_h, true, false);
                }
                lines_mut(buf).top = stack_index + 1;
                if lineadd != 0 {
                    lines_mut(buf).top -= 1;
                    ml_lineadd_live(buf, lineadd);
                    let l = lines_mut(buf);
                    let top = l.top as usize;
                    l.top += 1;
                    l.stack_allocated_mut()[top].high += lineadd;
                }
                break;
            }
            let mut np_h = loop {
                let Some(mut new_pointer_h) = buf
                    .linked_mut::<MemfileTag>(BUF_MEMFILE)
                    .and_then(|mut mf| mf_new_pointer(&mut mf))
                else {
                    return 0;
                };
                let is_root = ptr_h.lock_pointer().is_some_and(|p| p.number == 1);
                if !is_root {
                    break new_pointer_h;
                }
                assert_ne!(ptr_h.as_ptr(), new_pointer_h.as_ptr());
                let buf_total = lines_mut(buf).count;
                {
                    let Some(p) = ptr_h.lock_pointer() else {
                        return 0;
                    };
                    let Some(np) = new_pointer_h.lock_pointer() else {
                        return 0;
                    };
                    let new_ptr_nr = np.number;
                    let p_count = usize::from(p.header.count);
                    np.header.count = p.header.count;
                    np.entries[..p_count].copy_from_slice(&p.entries[..p_count]);
                    p.header.count = 1;
                    p.entries[0] = Entry {
                        number: new_ptr_nr,
                        count: buf_total,
                        old_line: 1,
                        pages: 1,
                    };
                }
                if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                    mf_put(&mut mf, ptr_h, true, false);
                }
                ptr_h = new_pointer_h;
                lines_mut(buf).stack_allocated_mut()[stack_index as usize].index = 0;
                stack_index += 1;
            };
            assert_ne!(ptr_h.as_ptr(), np_h.as_ptr());
            let (next_left_nr, next_right_nr);
            {
                let Some(p) = ptr_h.lock_pointer() else {
                    return 0;
                };
                let Some(np) = np_h.lock_pointer() else {
                    return 0;
                };
                next_left_nr = p.number;
                next_right_nr = np.number;
                let branch_u = branch as usize;
                let total_moved_u = (i32::from(p.header.count) - branch - 1) as usize;
                if total_moved_u != 0 {
                    np.entries[..total_moved_u]
                        .copy_from_slice(&p.entries[branch_u + 1..branch_u + 1 + total_moved_u]);
                    np.header.count = total_moved_u as u16;
                    p.header.count = (p.header.count as i32 - (total_moved_u as i32 - 1)) as u16;
                    p.entries[branch_u + 1].number = right_nr;
                    p.entries[branch_u + 1].count = right_count;
                    p.entries[branch_u + 1].pages = right_pages;
                    if old_right != 0 {
                        p.entries[branch_u + 1].old_line = old_right;
                    }
                } else {
                    np.header.count = 1;
                    np.entries[0].number = right_nr;
                    np.entries[0].count = right_count;
                    np.entries[0].pages = right_pages;
                    np.entries[0].old_line = old_right;
                }
                p.entries[branch_u].number = left_nr;
                p.entries[branch_u].count = left_count;
                p.entries[branch_u].pages = left_pages;
                if old_left != 0 {
                    p.entries[branch_u].old_line = old_left;
                }
                old_left = 0;
                old_right = 0;
                right_count = np.active_entries().iter().map(|e| e.count).sum();
                left_count = p.active_entries().iter().map(|e| e.count).sum();
            }
            left_nr = next_left_nr;
            right_nr = next_right_nr;
            left_pages = 1;
            right_pages = 1;
            if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                mf_put(&mut mf, ptr_h, true, false);
                mf_put(&mut mf, np_h, true, false);
            }
            stack_index -= 1;
        }
        if stack_index < 0 {
            ml_error(8, buf, 0);
            lines_mut(buf).top = 0;
        }
    }
    ml_update_chunk_live(buf, n + 1, len, 1);
    bump_edit_generation();
    1
}

/// # Safety
/// Buffer tree/cache ownership and append flags obey Native; input text survives block allocation/flush.
pub unsafe extern "C-unwind" fn reovim_ml_append_impl(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller guarantees `b` is a live `buf_T*` and `text` is readable for `len` or C-string bytes.
    let (mut buf, slice) = unsafe {
        let Some(buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
        }
        (buf, core::slice::from_raw_parts(text, len.max(1) as usize))
    };
    ml_append_live(&mut buf, n, slice, flags)
}

fn record_large_file_deleted_line(buf: &mut LiveBufferMut<'_>, lnum: i32) {
    if lnum >= 1 && lnum <= lines_mut(buf).count {
        let bytes = ml_get_line_bytes(buf, lnum).to_vec();
        ml_deleted_len_live(buf, &bytes);
    }
}

fn ml_delete_live(buf: &mut LiveBufferMut<'_>, n: i32, flags: i32) -> i32 {
    if lowest() != 0 && lowest() > n {
        set_lowest(lowest() - 1);
    }
    if lines_mut(buf).count == 1 {
        if flags & 1 != 0 {
            ml_error(9, buf, 0);
        }
        let ret = ml_replace_bytes_live(buf, 1, b"", false);
        lines_mut(buf).flags |= 1;
        return ret;
    }
    if lines_mut(buf).file.is_null() {
        return 0;
    }
    if is_large_file(buf) {
        ml_flush_live(buf, false);
        record_large_file_deleted_line(buf, n);
        if !crate::large_file::delete_range(buf.as_ref(), n, n) {
            return 0;
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let count = lines_mut(buf).count;
            buf.write(buf::PREV_LINE_COUNT, count);
        }
        let l = lines_mut(buf);
        l.count -= 1;
        if l.count == 0 {
            // `large_file::delete_range` already restores the 1-line empty sentinel.
            l.count = 1;
            l.flags |= 1;
        }
        l.number = 0;
        l.flags |= 4 | 8;
        l.chunk_count = -1;
        return 1;
    }
    let Some(mut handle) = ml_find_live(buf, n, 0x11) else {
        return 0;
    };
    let (count, index) = {
        let l = lines_mut(buf);
        (l.high - l.low + 2, (n - l.low) as usize)
    };
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        let cur_count = lines_mut(buf).count;
        buf.write(buf::PREV_LINE_COUNT, cur_count);
    }
    lines_mut(buf).count -= 1;
    let (size, deleted_copy) = {
        let Some(db) = handle.lock_data() else {
            return 0;
        };
        let (_, size) = db.line_span(index);
        assert!(size >= 1);
        (size as i32, db.line_bytes(index)[..size - 1].to_vec())
    };
    ml_deleted_len_live(buf, &deleted_copy);
    if count == 1 {
        lines_mut(buf).locked = ptr::null_mut();
        if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
            mf_free(&mut mf, handle);
        }
        if !collapse_empty_block_ancestors(buf) {
            return 0;
        }
    } else {
        {
            let Some(mut db) = handle.lock_data() else {
                return 0;
            };
            db.delete_range_at(count as usize, index, 1, size as u32);
        }
        lines_mut(buf).flags |= 4 | 8;
    }
    ml_update_chunk_live(buf, n, size, 2);
    bump_edit_generation();
    1
}

fn collapse_empty_block_ancestors(buf: &mut LiveBufferMut<'_>) -> bool {
    let mut stack_index = lines_mut(buf).top - 1;
    while stack_index >= 0 {
        let (frame_nr, p_idx) = {
            let l = lines_mut(buf);
            let frame = &l.stack_slice_mut()[stack_index as usize];
            let (frame_nr, p_idx) = (frame.number, frame.index);
            l.top = stack_index;
            (frame_nr, p_idx)
        };
        let Some(mut p_handle) = buf
            .linked_mut::<MemfileTag>(BUF_MEMFILE)
            .and_then(|mf| mf_get(&mf, frame_nr, 1))
        else {
            lines_mut(buf).top = 0;
            return false;
        };
        let p_count = {
            let Some(pb) = p_handle.lock_pointer() else {
                if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                    mf_put(&mut mf, p_handle, false, false);
                }
                ml_error(10, buf, 0);
                lines_mut(buf).top = 0;
                return false;
            };
            pb.header.count -= 1;
            let p_count = usize::from(pb.header.count);
            if p_count != 0 && p_count != p_idx as usize {
                pb.entries
                    .copy_within(p_idx as usize + 1..p_count + 1, p_idx as usize);
            }
            p_count
        };
        if p_count == 0 {
            if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                mf_free(&mut mf, p_handle);
            }
        } else {
            if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                mf_put(&mut mf, p_handle, true, false);
            }
            let added = lines_mut(buf).added;
            if added != 0 {
                ml_lineadd_live(buf, added);
                let l = lines_mut(buf);
                l.top = stack_index + 1;
                l.stack_slice_mut()[stack_index as usize].high += added;
            } else {
                lines_mut(buf).top = stack_index + 1;
            }
            return true;
        }
        stack_index -= 1;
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

fn ml_update_chunk_live(buf: &mut LiveBufferMut<'_>, line: i32, len: i32, kind: i32) {
    if !add_line_cached(buf, line, len, kind) {
        update_chunk(buf, line, len, kind);
    }
}

/// # Safety
/// Chunk arrays and four Native cache slots belong to the buffer subsystem; traversal preserves cache invalidation.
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
    ml_update_chunk_live(&mut buf, line, len, kind);
}
/// The common append case: a line added right after the previous one, in a chunk that
/// neither grows the chunk array nor splits. Returns false, without changing anything,
/// whenever the general update below has more to do.
#[inline]
fn add_line_cached(buf: &mut LiveBufferMut<'_>, line: i32, len: i32, kind: i32) -> bool {
    let b = buf.as_ptr();
    let l = lines_mut(buf);
    if kind != 1
        || len == 0
        || l.chunk_count == -1
        || l.chunks.is_null()
        || b != last_buffer()
        || line != last_line() + 1
        || l.chunk_count + 1 >= l.chunk_capacity
    {
        return false;
    }
    let mut current_line = last_chunk_line();
    let mut current_index = last_chunk();
    let chunk_count = l.chunk_count;
    let total_lines = l.count;
    let chunks = l.chunks_cap_mut();
    if current_index < chunk_count - 1
        && line >= current_line + chunks[current_index as usize].lines
    {
        current_line += chunks[current_index as usize].lines;
        current_index += 1;
    }
    let added = chunks[current_index as usize].lines + 1;
    if added >= 800 || (added >= 400 && current_index == chunk_count - 1 && total_lines - line <= 1)
    {
        return false;
    }
    chunks[current_index as usize].bytes += len;
    chunks[current_index as usize].lines = added;
    set_last_line(line);
    set_last_chunk_line(current_line);
    set_last_chunk(current_index);
    true
}
#[inline(never)]
fn update_chunk(buf: &mut LiveBufferMut<'_>, line: i32, mut len: i32, kind: i32) {
    let b = buf.as_ptr();
    let mut current_line = last_chunk_line();
    let mut current_index = last_chunk();
    {
        let l = lines_mut(buf);
        if l.chunk_count == -1 || len == 0 {
            return;
        }
        if l.chunks.is_null() {
            l.ensure_chunks_cap(0);
        }
        if kind == 3 && l.count == 1 {
            l.chunk_count = 1;
            let text_length = l.text_length;
            l.chunks_cap_mut()[0] = Chunk {
                lines: 1,
                bytes: text_length,
            };
            return;
        }
        let chunk_count = l.chunk_count;
        if b != last_buffer() || line != last_line() + 1 || kind != 1 {
            let chunk_slice = &l.chunks_cap_mut()[..chunk_count as usize];
            let (idx, first_line) = find_chunk_for_line(chunk_slice, line);
            current_index = idx as i32;
            current_line = first_line;
        } else {
            let chunks = l.chunks_cap_mut();
            if current_index < chunk_count - 1
                && line >= current_line + chunks[current_index as usize].lines
            {
                current_line += chunks[current_index as usize].lines;
                current_index += 1;
            }
        }
        if kind == 2 {
            len = -len;
        }
        l.chunks_cap_mut()[current_index as usize].bytes += len;
    }
    if kind == 1 {
        let split_needed = {
            let l = lines_mut(buf);
            l.chunks_cap_mut()[current_index as usize].lines += 1;
            l.ensure_chunks_cap(1);
            let lines_in_chunk = l.chunks_cap_mut()[current_index as usize].lines;
            let chunk_count = l.chunk_count;
            let total = l.count;
            if lines_in_chunk >= 800 {
                let chunks = l.chunks_cap_mut();
                chunks.copy_within(
                    current_index as usize..chunk_count as usize,
                    current_index as usize + 1,
                );
                Some(true)
            } else if lines_in_chunk >= 400 && current_index == chunk_count - 1 && total - line <= 1
            {
                Some(false)
            } else {
                None
            }
        };
        if let Some(true) = split_needed {
            let mut size = 0;
            let mut line_count = 0;
            while current_line < lines_mut(buf).count && line_count < 400 {
                let Some(mut handle) = ml_find_live(buf, current_line, 0x13) else {
                    lines_mut(buf).chunk_count = -1;
                    return;
                };
                let (low, high) = {
                    let l = lines_mut(buf);
                    (l.low, l.high)
                };
                let count = high - low + 1;
                let index = current_line - low;
                current_line = high + 1;
                let rest = count - index;
                let end_index;
                if line_count + rest > 400 {
                    end_index = index + 400 - line_count - 1;
                    line_count = 400;
                } else {
                    end_index = count - 1;
                    line_count += rest;
                }
                if let Some(db) = handle.lock_data() {
                    size += db.range_bytes(index as usize, end_index as usize);
                }
            }
            let l = lines_mut(buf);
            let idx = current_index as usize;
            let chunks = l.chunks_cap_mut();
            chunks[idx].lines = line_count;
            chunks[idx + 1].lines -= line_count;
            chunks[idx].bytes = size;
            chunks[idx + 1].bytes -= size;
            l.chunk_count += 1;
            clear_last_buffer();
            return;
        } else if let Some(false) = split_needed {
            lines_mut(buf).chunk_count += 1;
            let total = lines_mut(buf).count;
            if line == total {
                lines_mut(buf).chunks_cap_mut()[current_index as usize + 1] =
                    Chunk { lines: 0, bytes: 0 };
            } else {
                let Some(mut handle) = ml_find_live(buf, total, 0x13) else {
                    lines_mut(buf).chunk_count = -1;
                    return;
                };
                let rest = match handle.lock_data() {
                    Some(db) => {
                        if db.count() == 1 {
                            (db.end() - db.start()) as i32
                        } else {
                            (db.index(db.count() - 2) & MASK) as i32 - db.start() as i32
                        }
                    }
                    None => 0,
                };
                let idx = current_index as usize + 1;
                let chunks = lines_mut(buf).chunks_cap_mut();
                chunks[idx].bytes = rest;
                chunks[idx].lines = 1;
                chunks[idx - 1].bytes -= rest;
                chunks[idx - 1].lines -= 1;
            }
        }
    } else if kind == 2 {
        clear_last_buffer();
        let l = lines_mut(buf);
        let chunk_count = l.chunk_count as usize;
        let chunks = l.chunks_cap_mut();
        chunks[current_index as usize].lines -= 1;
        l.chunk_count = coalesce_chunk_after_delete(
            &mut chunks[..chunk_count],
            chunk_count,
            current_index as usize,
        ) as i32;
        return;
    }
    set_last_buffer(b);
    set_last_line(line);
    set_last_chunk_line(current_line);
    set_last_chunk(current_index);
}

fn ml_find_offset_live(
    buf: &mut LiveBufferMut<'_>,
    n: i32,
    mut off: Option<&mut i32>,
    no_ff: bool,
    dos: i32,
) -> i32 {
    let mut extra = 0;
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
        if l.chunk_count == -1 || l.chunks.is_null() || n < 0 {
            if no_ff && !l.file.is_null() && matches!(n, 1 | 2) {
                return n - 1;
            }
            return -1;
        }
    }
    let offset = off.as_deref().copied().unwrap_or(0);
    if n == 0 && offset <= 0 {
        return 1;
    }
    let (mut line, mut size) = {
        let l = lines_mut(buf);
        let chunk_count = l.chunk_count as usize;
        let chunk_slice = &l.chunks_cap_mut()[..chunk_count];
        let (_, line, size) = find_chunk_for_offset(chunk_slice, n, offset, dos);
        (line, size)
    };
    while (n != 0 && line < n) || (offset != 0 && size < offset) {
        if line > lines_mut(buf).count {
            return -1;
        }
        let Some(mut handle) = ml_find_live(buf, line, 0x13) else {
            return -1;
        };
        let (low, high, total_count) = {
            let l = lines_mut(buf);
            (l.low, l.high, l.count)
        };
        let count = high - low + 1;
        let start_index = line - low;
        let Some(db) = handle.lock_data() else {
            return -1;
        };
        let text_end = db.line_end(start_index as usize) as i32;
        let i = if n != 0 {
            if line + count - start_index >= n {
                start_index + n - line - 1
            } else {
                count - 1
            }
        } else {
            let (end_idx, new_size, new_extra) =
                db.find_offset_in_block(count as usize, start_index as usize, offset, size, dos);
            size = new_size;
            extra = new_extra;
            end_idx as i32
        };
        let len = text_end - (db.index(i as usize) & MASK) as i32;
        size += len;
        if offset != 0 && size >= offset {
            if let Some(out) = off {
                if size + dos == offset {
                    *out = 0;
                } else if i == start_index {
                    *out = offset - size + len;
                } else {
                    *out = offset - size + len
                        - (text_end - (db.index((i - 1) as usize) & MASK) as i32);
                }
            }
            line += i - start_index + extra;
            if line > total_count {
                return -1;
            }
            return line;
        }
        line = high + 1;
    }
    if n != 0 {
        if dos != 0 {
            size += n - 1;
        }
        let count = lines_mut(buf).count;
        if (buf.read(buf::FIXEOL) == 0 || buf.read(buf::BINARY) != 0)
            && buf.read(buf::EOL) == 0
            && n > count
        {
            size -= dos + 1;
        }
    }
    if cache && size > 0 {
        lines_mut(buf).byte_offset = size as usize;
    }
    size
}

/// # Safety
/// off is writable when searching by byte offset; fileformat and option fields use Native layouts.
pub unsafe extern "C-unwind" fn reovim_ml_find_offset(
    b: *mut c_void,
    n: i32,
    off: *mut i32,
    no_ff: bool,
) -> i32 {
    // SAFETY: Caller guarantees `b` is live and `off` is null or writable.
    let (mut buf, off_ref, dos) = unsafe {
        let Some(buf) = LiveBufferMut::from_raw(b) else {
            return -1;
        };
        let dos = i32::from(!no_ff && reovim_upcall_opt_reovim_get_fileformat(b.cast_const()) == 1);
        (buf, off.as_mut(), dos)
    };
    ml_find_offset_live(&mut buf, n, off_ref, no_ff, dos)
}

// Position iteration shares the same cached-line controller as text mutation.
/// # Safety
/// Position references a live current-buffer line and valid byte column.
pub unsafe extern "C-unwind" fn reovim_ml_position(p: *const Position) -> *mut u8 {
    // SAFETY: Caller guarantees `p` points to a readable `Position`.
    let pos = unsafe { *p };
    let Some(mut buf) = current_live_mut() else {
        return ptr::null_mut();
    };
    ml_get_impl_live(&mut buf, pos.line, false).wrapping_add(pos.col as usize)
}
/// # Safety
/// Position references a live current buffer; the column obeys Native length arithmetic.
pub unsafe extern "C-unwind" fn reovim_ml_position_length(p: *const Position) -> i32 {
    // SAFETY: Caller guarantees `p` points to a readable `Position`.
    let pos = unsafe { *p };
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_get_length_live(&mut buf, pos.line) - pos.col
}
/// # Safety
/// Position references a live line or the Native MAXCOL sentinel.
pub unsafe extern "C-unwind" fn reovim_ml_position_char(p: *const Position) -> i32 {
    // SAFETY: Caller guarantees `p` points to a readable `Position` and current line is live.
    unsafe {
        let pos = *p;
        let Some(mut buf) = current_live_mut() else {
            return 0;
        };
        if pos.col == i32::MAX || pos.col > ml_get_length_live(&mut buf, pos.line) {
            0
        } else {
            let ptr = ml_get_impl_live(&mut buf, pos.line, false).wrapping_add(pos.col as usize);
            reovim_base::utf8::reovim_utf_ptr2char(ptr)
        }
    }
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
    if l.chunks.is_null() || l.chunk_count <= 0 {
        // `update_chunk` allocates the chunk array on first use; preserve parity.
        delete_block_lines_one_by_one(buf, first, sizes);
        return;
    }
    clear_last_buffer();
    let chunk_count = l.chunk_count as usize;
    let chunks = l.chunks_cap_mut();
    let (current_index, current_line) = find_chunk_for_line(&chunks[..chunk_count], first);
    if first + k <= current_line + chunks[current_index].lines {
        // Fast path: all `k` deleted lines lie within one chunk.
        chunks[current_index].lines -= k;
        chunks[current_index].bytes -= total_bytes;
        l.chunk_count =
            coalesce_chunk_after_delete(&mut chunks[..chunk_count], chunk_count, current_index)
                as i32;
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
        let cur_count = lines_mut(buf).count;
        if lines_mut(buf).flags & 1 != 0 || first > cur_count {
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
                l.count -= k;
                if l.count == 0 {
                    // `large_file::delete_range` already restores the 1-line empty sentinel.
                    l.count = 1;
                    l.flags |= 1;
                }
                l.number = 0;
                l.flags |= 4 | 8;
                l.chunk_count = -1;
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
        let (cur_flags, cur_count, has_file) = {
            let l = lines_mut(buf);
            (l.flags, l.count, !l.file.is_null())
        };
        if cur_flags & 1 != 0 || first > cur_count {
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
        let Some(mut handle) = ml_find_live(buf, first, 0x01) else {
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
        let need_codepoints = buf.read(buf::UPDATE_NEED_CODEPOINTS);
        let inhibit = reovim_base::editor_globals::inhibit_delete_count() != 0;
        let need_straddle_sizes = {
            let l = lines_mut(buf);
            if l.chunk_count == -1 {
                false
            } else if l.chunks.is_null() || l.chunk_count <= 0 {
                true
            } else {
                let chunk_count = l.chunk_count as usize;
                let (idx, cline) = find_chunk_for_line(&l.chunks_cap_mut()[..chunk_count], first);
                first + k > cline + l.chunks_cap_mut()[idx].lines
            }
        };
        let (total_bytes, line_bytes_copies, straddle_sizes) = {
            let Some(db) = handle.lock_data() else {
                break;
            };
            let total_bytes = db.range_bytes(index as usize, (index + k - 1) as usize) as u32;
            let copies = if !inhibit && need_codepoints {
                let mut v = Vec::with_capacity(k as usize);
                for j in 0..k {
                    let slot = (index + j) as usize;
                    let (_, sz) = db.line_span(slot);
                    v.push(db.line_bytes(slot)[..sz - 1].to_vec());
                }
                v
            } else {
                Vec::new()
            };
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
            (total_bytes, copies, sizes)
        };
        if !inhibit {
            if !need_codepoints {
                let bytes = total_bytes as usize;
                let d1 = buf.read(BUF_DELETED_BYTES).wrapping_add(bytes);
                buf.write(BUF_DELETED_BYTES, d1);
                let d2 = buf.read(buf::DELETED_BYTES2).wrapping_add(bytes);
                buf.write(buf::DELETED_BYTES2, d2);
            } else {
                for line_bytes in &line_bytes_copies {
                    ml_deleted_len_live(buf, line_bytes);
                }
            }
        }
        // Update chunks BEFORE mutating `DataBlock` indices (needed if straddling a chunk).
        update_chunk_delete_block(buf, first, k, total_bytes as i32, &straddle_sizes);
        if lowest() != 0 && lowest() > first {
            set_lowest((lowest() - k).max(first));
        }
        if buf.read(buf::PREV_LINE_COUNT) == 0 {
            let cur = lines_mut(buf).count;
            buf.write(buf::PREV_LINE_COUNT, cur);
        }
        {
            let l = lines_mut(buf);
            l.count -= k;
            l.added -= k;
            l.high -= k;
        }
        if k == blk_count {
            lines_mut(buf).locked = ptr::null_mut();
            if let Some(mut mf) = buf.linked_mut::<MemfileTag>(BUF_MEMFILE) {
                mf_free(&mut mf, handle);
            }
            if !collapse_empty_block_ancestors(buf) {
                return deleted;
            }
        } else {
            if let Some(mut db) = handle.lock_data() {
                db.delete_range_at(blk_count as usize, index as usize, k as usize, total_bytes);
            }
            lines_mut(buf).flags |= 4 | 8;
        }
        deleted += k;
    }
    deleted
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

/// Appends a slice of `(text_ptr, len_with_nul)` lines after 0-based `after_lnum` with
/// a single upfront flush and open check (`RS-097`/`RS-130`).
/// Returns the number of lines successfully appended.
/// # Safety
/// Every `(ptr, len)` entry is a valid NUL-terminated buffer of `len` bytes (`len > 0`).
pub unsafe fn reovim_ml_append_bulk_ptrs(
    b: *mut c_void,
    after_lnum: i32,
    items: &[(*mut u8, i32)],
    flags: i32,
) -> usize {
    if items.is_empty() {
        return 0;
    }
    // SAFETY: Caller guarantees live `b`, `host`, and valid `(ptr, len)` slices.
    unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if lines_mut(&mut buf).file.is_null() {
            if b == *current() {
                if reovim_upcall_l2_ml_open_buffer() == 0 {
                    return 0;
                }
            } else {
                return 0;
            }
        }
        if after_lnum > lines_mut(&mut buf).count {
            return 0;
        }
        if lines_mut(&mut buf).number != 0 {
            ml_flush_live(&mut buf, false);
        }
        let mut appended = 0usize;
        for (n, &(text, len)) in (after_lnum..).zip(items.iter()) {
            let slice = core::slice::from_raw_parts(text, len.max(1) as usize);
            if ml_append_live(&mut buf, n, slice, flags) == 0 {
                break;
            }
            appended += 1;
        }
        appended
    }
}

fn ml_append_flush_live(buf: &mut LiveBufferMut<'_>, n: i32, text: &[u8], flags: i32) -> i32 {
    if n > lines_mut(buf).count {
        return 0;
    }
    if lines_mut(buf).number != 0 {
        ml_flush_live(buf, false);
    }
    ml_append_live(buf, n, text, flags)
}

/// # Safety
/// Buffer, input text and host callbacks obey the append controller's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_append_flush(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller guarantees `b` is live and `text` is readable for `len` or C-string bytes.
    let (mut buf, slice) = unsafe {
        let Some(buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
        }
        (buf, core::slice::from_raw_parts(text, len.max(1) as usize))
    };
    ml_append_flush_live(&mut buf, n, slice, flags)
}
/// # Safety
/// Current-buffer globals remain live through open/flush callbacks; input survives those callbacks.
pub unsafe extern "C-unwind" fn reovim_ml_append_current(
    n: i32,
    text: *mut u8,
    mut len: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    let (mut buf, slice) = unsafe {
        let Some(mut buf) = current_live_mut() else {
            return 0;
        };
        if lines_mut(&mut buf).file.is_null() && reovim_upcall_l2_ml_open_buffer() == 0 {
            return 0;
        }
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
        }
        (buf, core::slice::from_raw_parts(text, len.max(1) as usize))
    };
    ml_append_flush_live(&mut buf, n, slice, flags)
}
/// # Safety
/// Buffer and text obey the append controller's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_append_buffer(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: i32,
    newfile: bool,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    let (mut buf, slice) = unsafe {
        let Some(mut buf) = LiveBufferMut::from_raw(b) else {
            return 0;
        };
        if lines_mut(&mut buf).file.is_null() {
            return 0;
        }
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
        }
        (buf, core::slice::from_raw_parts(text, len.max(1) as usize))
    };
    ml_append_flush_live(&mut buf, n, slice, i32::from(newfile))
}
/// # Safety
/// Current buffer and line number obey Native delete flags and cache ownership.
pub unsafe extern "C-unwind" fn reovim_ml_delete_current(n: i32, flags: i32) -> i32 {
    let Some(mut buf) = current_live_mut() else {
        return 0;
    };
    ml_flush_live(&mut buf, false);
    if n < 1 || n > lines_mut(&mut buf).count {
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
/// # Safety
/// Writable position and current buffer obey Native byte-column and cluster contracts.
pub unsafe extern "C-unwind" fn reovim_ml_increment(p: *mut Position) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let pos = &mut *p;
        let Some(mut buf) = current_live_mut() else {
            return -1;
        };
        if pos.col != i32::MAX {
            let text = ml_get_impl_live(&mut buf, pos.line, false).wrapping_add(pos.col as usize);
            if *text != 0 {
                let len = reovim_upcall_l3_utfc_ptr2len(text);
                pos.col += len;
                return if *text.add(len as usize) != 0 { 0 } else { 2 };
            }
        }
        if pos.line != lines_mut(&mut buf).count {
            pos.col = 0;
            pos.line += 1;
            pos.extra = 0;
            1
        } else {
            -1
        }
    }
}
/// # Safety
/// Writable position and buffer obey increment's cluster ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_increment_skip(p: *mut Position) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let r = reovim_ml_increment(p);
        if r >= 1 && (*p).col != 0 {
            reovim_ml_increment(p)
        } else {
            r
        }
    }
}
/// # Safety
/// Writable position and current buffer obey Native column/sentinel contracts.
pub unsafe extern "C-unwind" fn reovim_ml_decrement(p: *mut Position) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let pos = &mut *p;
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
        let text = ml_get_impl_live(&mut buf, pos.line, false);
        pos.col -= reovim_upcall_l3_utf_head_off(text, text.add(pos.col as usize));
        result
    }
}
/// # Safety
/// Writable position and current buffer obey decrement's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_decrement_skip(p: *mut Position) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let r = reovim_ml_decrement(p);
        if r == 1 && (*p).col != 0 {
            reovim_ml_decrement(p)
        } else {
            r
        }
    }
}

/// Bulk-appends `\n`-terminated lines from `body` into a freshly opened empty
/// current buffer (`from == 0`, `newfile == true`, `count == 1`, `EMPTY_ML_FLAG`).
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
    let b = buf.as_ptr();
    {
        let l = lines_mut(&mut buf);
        if l.file.is_null() || l.count != 1 || l.flags & 1 == 0 || l.chunk_count == -1 {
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
        let db = handle.lock_data()?;
        let initial_free = db.end().wrapping_sub(DATA_HEADER_BYTES as u32);
        if (first_len as u64).saturating_add(5) > u64::from(initial_free) {
            return None;
        }
        db.header.start = db.end();
        db.header.free = initial_free;
        db.header.count = 0;
    }
    if lowest() != 0 && lowest() > 0 {
        set_lowest(1);
    }
    if buf.read(buf::PREV_LINE_COUNT) == 0 {
        buf.write(buf::PREV_LINE_COUNT, 1);
    }
    let (mut l_high, mut l_added) = {
        let l = lines_mut(&mut buf);
        l.flags = (l.flags & !1) | 4;
        l.count = 0;
        l.high = l.low - 1;
        l.added = -1;
        if l.chunks.is_null() {
            l.ensure_chunks_cap(0);
        }
        l.chunk_count = 1;
        l.chunks_cap_mut()[0] = Chunk { lines: 0, bytes: 0 };
        (l.high, l.added)
    };
    let mut chunk_idx: i32 = 0;
    let mut chunk_start_line: i32 = 1;
    let mut l_count = 0i32;
    let mut pos = 0usize;
    let mut stack_buf = [0u8; 4096];

    loop {
        let overflow: Option<(usize, usize)> = {
            let mut db = handle.lock_data()?;
            let mut d_start = db.start();
            let mut d_free = db.free();
            let mut d_count = db.count();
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

                    let l = lines_mut(&mut buf);
                    let lines_in_chunk = {
                        let chunk = &mut l.chunks_cap_mut()[chunk_idx as usize];
                        chunk.lines += 1;
                        chunk.bytes += len as i32;
                        chunk.lines
                    };
                    if lines_in_chunk >= 400 {
                        l.ensure_chunks_cap(1);
                        chunk_start_line += l.chunks_cap_mut()[chunk_idx as usize].lines;
                        chunk_idx += 1;
                        l.chunk_count = chunk_idx + 1;
                        l.chunks_cap_mut()[chunk_idx as usize] = Chunk { lines: 0, bytes: 0 };
                    }
                    pos = nl_pos + 1;
                } else {
                    pending_overflow = Some((nl_pos, line_end));
                    break;
                }
            }
            db.header.start = d_start;
            db.header.free = d_free;
            db.header.count = d_count as i64;
            pending_overflow
        };

        let Some((nl_pos, line_end)) = overflow else {
            break;
        };
        let line_len = line_end - pos;
        let len = line_len + 1;
        {
            let l = lines_mut(&mut buf);
            l.count = l_count;
            l.high = l_high;
            l.added = l_added;
            l.flags |= 4;
        }
        set_last_buffer(b);
        set_last_line(l_count);
        set_last_chunk(chunk_idx);
        set_last_chunk_line(chunk_start_line);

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
        {
            let l = lines_mut(&mut buf);
            chunk_idx = l.chunk_count - 1;
            if last_buffer() == b && last_chunk() == chunk_idx {
                chunk_start_line = last_chunk_line();
            } else {
                chunk_start_line = l_count - l.chunks_cap_mut()[chunk_idx as usize].lines + 1;
            }
        }
        handle = ml_find_live(&mut buf, l_count, 0x13)?;
        l_high = lines_mut(&mut buf).high;
        l_added = lines_mut(&mut buf).added;
        pos = nl_pos + 1;
    }

    {
        let l = lines_mut(&mut buf);
        l.count = l_count;
        l.high = l_high;
        l.added = l_added;
        l.flags |= 4;
    }
    clear_last_buffer();

    if ml_append_live(&mut buf, l_count, b"\0", 1) == 0 {
        return None;
    }
    Some((l_count, pos))
}

/// Attaches a streaming-indexed `LargeFileStore` to the current empty buffer (`WS-S1`).
///
/// Matches `ml_append_bulk_current`'s post-condition: `(*l).count = line_count + 1` (including the
/// trailing empty placeholder line removed by `readfile` after handling any `tail`).
///
pub fn ml_attach_large_file_current(idx: crate::large_file::IndexedFile) -> Option<i32> {
    let mut buf = current_live_mut()?;
    {
        let l = lines_mut(&mut buf);
        if l.file.is_null() || l.count != 1 || l.flags & 1 == 0 {
            return None;
        }
    }
    bump_edit_generation();
    let line_count = crate::large_file::attach(buf.as_ref(), idx);
    let l = lines_mut(&mut buf);
    l.count = line_count + 1;
    l.flags = (l.flags & !1) | 4;
    l.number = 0;
    l.chunk_count = -1;
    clear_last_buffer();
    Some(line_count)
}

#[cfg(test)]
mod tests {
    fn cached_lines(count: i32, number: i32, file: *mut crate::memfile::MemFile) -> super::Lines {
        super::Lines {
            count,
            file,
            stack: core::ptr::null_mut(),
            top: 0,
            capacity: 0,
            flags: 0,
            text_length: 1,
            number,
            text: core::ptr::null_mut(),
            byte_offset: 0,
            fileformat: 0,
            locked: core::ptr::null_mut(),
            low: 0,
            high: 0,
            added: 0,
            chunks: core::ptr::null_mut(),
            chunk_capacity: 0,
            chunk_count: 0,
        }
    }

    #[test]
    fn read_cache_hit_matches_ml_get_fast_path_conditions() {
        // Never dereferenced: read_cache_hit only checks it for null.
        let file = core::ptr::NonNull::<crate::memfile::MemFile>::dangling().as_ptr();
        // Hit: file open, line in range, cached line is the requested one.
        assert!(super::read_cache_hit(&cached_lines(10, 5, file), 5));
        assert!(super::read_cache_hit(&cached_lines(10, 10, file), 10));
        // Line 0 is looked up as line 1.
        assert!(super::read_cache_hit(&cached_lines(10, 1, file), 0));
        // Misses: no memfile, past the last line, a different cached line.
        assert!(!super::read_cache_hit(
            &cached_lines(10, 5, core::ptr::null_mut()),
            5,
        ));
        assert!(!super::read_cache_hit(&cached_lines(10, 11, file), 11));
        assert!(!super::read_cache_hit(&cached_lines(10, 4, file), 5));
        assert!(!super::read_cache_hit(&cached_lines(10, 0, file), 0));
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
        ];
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

    #[test]
    fn chunk_table_helpers() {
        let mut chunks = [
            super::Chunk {
                lines: 100,
                bytes: 1000,
            },
            super::Chunk {
                lines: 200,
                bytes: 2500,
            },
            super::Chunk {
                lines: 50,
                bytes: 500,
            },
        ];
        assert_eq!(super::find_chunk_for_line(&chunks, 1), (0, 1));
        assert_eq!(super::find_chunk_for_line(&chunks, 101), (1, 101));
        assert_eq!(
            super::find_chunk_for_offset(&chunks, 101, 0, 0),
            (1, 101, 1000)
        );
        let new_count = super::coalesce_chunk_after_delete(&mut chunks, 3, 1);
        assert_eq!(new_count, 2);
        assert_eq!(chunks[1].lines, 250);
        assert_eq!(chunks[1].bytes, 3000);
    }
}
