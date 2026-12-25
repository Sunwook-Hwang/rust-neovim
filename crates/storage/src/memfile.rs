//! Swap block ownership, free-run reuse, disk retry and number translation.
//!
//! A [`MemFile`] owns its blocks; callers name them by [`BlockId`]. Its methods report nothing and
//! call nothing that can reach the editor, so [`mf_release_all`] can run at any allocation outside
//! them. The functions that do run callbacks ([`sync`], [`close_file`], [`mf_release_all`]) take
//! the buffer and borrow its file again after each one.
use crate::{
    memline::lines_mut,
    upcalls::{
        reovim_upcall_l2_mf_full_name_save as full_name_save,
        reovim_upcall_l2s_ml_get_buf as ml_get_buf,
        reovim_upcall_l2s_storage_open_file as ml_open_file,
        reovim_upcall_l5i_os_breakcheck as os_breakcheck,
        reovim_upcall_l5i_os_char_avail as os_char_avail,
    },
};
use core::{
    ffi::CStr,
    hash::{BuildHasherDefault, Hasher},
    num::NonZeroUsize,
    sync::atomic::{AtomicU64, Ordering},
};
use reovim_base::{
    allocation::reovim_xfree,
    buffer_store::BufferNumber,
    editor_globals::{did_swapwrite_msg, got_int, set_did_swapwrite_msg, set_got_int},
    typed_refs::{LiveBuffer, LiveBufferMut, buf},
};
use std::{
    borrow::Cow,
    collections::HashMap,
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

const DIRTY: u32 = 1;
const LOCKED: u32 = 2;
/// With `4` (fsync): order the swap writes before later writes instead of flushing the device
/// (`RS-180`). `:w` uses it because the target file's own full fsync follows and makes both durable.
pub const MFS_BARRIER: i32 = 0x20;
/// `offsetof(buf_T, b_ml.ml_mfp)`.
pub const BUFFER_MEMFILE: usize = 16;

/// `{O_TRUNC, O_EXCL, O_RDWR, O_CREAT, O_NOFOLLOW}` of the target C library.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const OPEN_FLAGS: [i32; 5] = [0x400, 0x800, 2, 0x200, 0x100];
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "aarch64", target_arch = "arm")
))]
const OPEN_FLAGS: [i32; 5] = [0o1000, 0o200, 2, 0o100, 0o100000];
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    not(any(target_arch = "aarch64", target_arch = "arm"))
))]
const OPEN_FLAGS: [i32; 5] = [0o1000, 0o200, 2, 0o100, 0o400000];
// win_defs.h defines O_NOFOLLOW as 0.
#[cfg(windows)]
const OPEN_FLAGS: [i32; 5] = [0x200, 0x400, 2, 0x100, 0];

#[inline(always)]
pub const fn flags() -> [i32; 5] {
    OPEN_FLAGS
}

/// Number of a block: its page in the swap file, or negative while it has no page yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockNr(pub i64);

/// Names a block of one [`MemFile`] until that block is freed or released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockId(NonZeroUsize);

impl BlockId {
    fn from_slot(slot: usize) -> Self {
        Self(NonZeroUsize::MIN.saturating_add(slot))
    }

    fn slot(self) -> usize {
        self.0.get() - 1
    }
}

/// Whether the file has changes that are not in the swap file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dirty {
    No = 0,
    Yes = 1,
    /// There are changes, but they need no sync yet.
    NoSync = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    /// Read an existing swap file.
    Recover,
    /// Make a new swap file; it must not exist.
    Create,
}

pub struct Block {
    number: BlockNr,
    pages: u32,
    flags: u32,
    data: Box<[u8]>,
    /// Index of this block in `MemFile::order`.
    position: usize,
}

impl Block {
    #[inline]
    pub fn number(&self) -> BlockNr {
        self.number
    }

    #[inline]
    pub fn pages(&self) -> u32 {
        self.pages
    }

    /// `pages` times the page size bytes, without any alignment.
    #[inline]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    #[inline]
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// Makes the next [`sync`] write the block.
    #[inline]
    pub fn mark_dirty(&mut self) {
        self.flags |= DIRTY;
    }

    /// Keeps the block in memory until [`MemFile::put`].
    #[inline]
    pub(crate) fn lock(&mut self) {
        self.flags |= LOCKED;
    }
}

/// Pages of freed blocks that a new block can take.
struct FreeRun {
    number: i64,
    pages: u32,
}

/// Hashes block numbers, which nobody chooses to collide: they only need spreading.
#[derive(Default)]
struct NumberHasher(u64);

impl Hasher for NumberHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_i64(&mut self, value: i64) {
        self.write_u64(value.cast_unsigned());
    }
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

type NumberMap<V> = HashMap<i64, V, BuildHasherDefault<NumberHasher>>;

/// The block that has a number, found by one look at a table. Pages count up from 0 and negative
/// numbers down from -1, one at a time, so a table has at most one place for each page of the swap
/// file or each negative number given out.
#[derive(Default)]
struct BlockIndex {
    pages: Vec<Option<BlockId>>,
    negative: Vec<Option<BlockId>>,
}

impl BlockIndex {
    #[inline]
    fn get(&self, number: i64) -> Option<BlockId> {
        let table = if number < 0 {
            &self.negative
        } else {
            &self.pages
        };
        *table.get(Self::place(number))?
    }

    /// 0, 1, 2, ... for 0, 1, 2, ... and for -1, -2, -3, ...
    #[inline]
    fn place(number: i64) -> usize {
        (number ^ (number >> 63)) as usize
    }

    fn table_mut(&mut self, number: i64) -> &mut Vec<Option<BlockId>> {
        if number < 0 {
            &mut self.negative
        } else {
            &mut self.pages
        }
    }

    /// Returns the block that had the number.
    fn insert(&mut self, number: i64, id: BlockId) -> Option<BlockId> {
        let (table, place) = (self.table_mut(number), Self::place(number));
        if place >= table.len() {
            table.resize(place + 1, None);
        }
        table[place].replace(id)
    }

    fn remove(&mut self, number: i64) {
        if let Some(entry) = self.table_mut(number).get_mut(Self::place(number)) {
            *entry = None;
        }
    }
}

/// Why a swap file operation failed. The reasons are those of the moment of failure.
#[derive(Debug)]
pub enum SwapError {
    Close,
    NotLocked,
    ReadSeek(io::Error),
    Read(io::Error),
    WriteSeek(io::Error),
    Write,
    /// The name of a new swap file is in use: another editor took it after this one had found it free.
    /// The caller tries another name.
    Taken,
    /// The swap file could not be opened; the caller says so in its own words.
    Open,
    /// There is no open swap file. Not worth a message.
    NoFile,
}

impl SwapError {
    /// Shows the error. This may run editor code: no borrow of a [`MemFile`] may be live.
    #[cold]
    #[inline(never)]
    pub fn report(&self) {
        match self {
            Self::Close => reovim_base::upcalls::semsg(b"E72: Close error on swap file"),
            Self::NotLocked => reovim_base::upcalls::siemsg(b"E293: Block was not locked"),
            Self::ReadSeek(e) => semsg_reason("E294: Seek error in swap file read", e),
            Self::Read(e) => semsg_reason("E295: Read error in swap file", e),
            Self::WriteSeek(e) => semsg_reason("E296: Seek error in swap file write", e),
            Self::Write => report_write_result(false),
            Self::Taken | Self::Open | Self::NoFile => {}
        }
    }
}

// `REOVIM_RUST_CORE` has no libintl (`_()` is the identity), so messages are the C literals.
fn semsg_reason(prefix: &str, error: &io::Error) {
    // Rust appends " (os error N)" to the system's text.
    let error = error.to_string();
    let reason = error.split(" (os error ").next().unwrap_or_default();
    reovim_base::upcalls::semsg(format!("{prefix}: {reason}").as_bytes());
}

/// Reports a swap file write that failed, once until a write succeeds.
pub fn report_write_result(ok: bool) {
    if !ok && !did_swapwrite_msg() {
        reovim_base::upcalls::semsg(b"E297: Write error in swap file");
    }
    set_did_swapwrite_msg(!ok);
}

/// Chooses the memfile page size from the OS block size, clamping to `[1048, 50000]` or defaulting to `4096`.
#[inline]
pub(crate) fn choose_page_size(fd_block_size: u64) -> u32 {
    if (1048..=50000).contains(&fd_block_size) {
        fd_block_size as u32
    } else {
        4096
    }
}

/// Computes the initial number of pages in an existing swap file of `file_size` bytes.
#[inline]
pub(crate) fn initial_block_count(file_size: i64, page_size: u32) -> i64 {
    if file_size <= 0 {
        0
    } else {
        let ps = i64::from(page_size);
        assert!(file_size <= i64::MAX - (ps - 1));
        (file_size + ps - 1) / ps
    }
}

/// Computes the byte offset in the swap file for block `block_nr`.
#[inline]
pub(crate) fn block_byte_offset(block_nr: i64, page_size: u32) -> i64 {
    block_nr.wrapping_mul(i64::from(page_size))
}

/// Computes `pages * page_size` with overflow check.
#[inline]
pub(crate) fn block_byte_len_checked(pages: u32, page_size: u32) -> u32 {
    assert!(page_size > 0 && pages <= u32::MAX / page_size);
    page_size * pages
}

/// Returns whether block number `nr` lies within `(minimum, maximum)`.
#[inline]
pub(crate) fn block_is_in_range(nr: i64, minimum: i64, maximum: i64) -> bool {
    nr < maximum && nr > minimum
}

/// Returns whether block number `nr` exists on disk (`0 <= nr < infile`).
#[inline]
pub(crate) fn block_is_on_disk(nr: i64, infile: i64) -> bool {
    nr >= 0 && nr < infile
}

/// Pure state transition for [`MemFile::put`].
/// Returns `(new_block_flags, new_memfile_dirty, was_unlocked)`.
#[inline]
pub(crate) fn put_block_state(
    block_flags: u32,
    dirty: bool,
    memfile_dirty: Dirty,
) -> (u32, Dirty, bool) {
    let was_unlocked = block_flags & LOCKED == 0;
    let mut flags = block_flags & !LOCKED;
    let mut mf_dirty = memfile_dirty;
    if dirty {
        flags |= DIRTY;
        if mf_dirty != Dirty::NoSync {
            mf_dirty = Dirty::Yes;
        }
    }
    (flags, mf_dirty, was_unlocked)
}

/// Returns whether a block should be written during [`sync`]; `ok` is false after a failed write.
#[inline]
pub(crate) fn should_sync_block(
    nr: i64,
    block_flags: u32,
    sync_flags: i32,
    ok: bool,
    infile: i64,
) -> bool {
    if (sync_flags & 1 == 0 && nr < 0) || block_flags & DIRTY == 0 {
        return false;
    }
    if !ok && !block_is_on_disk(nr, infile) {
        return false;
    }
    !(sync_flags & 8 != 0 && nr != 0)
}

/// Selects the next block number to write: fills the gap at `infile` before writing `target_nr`.
/// Returns `(nr_to_write, is_gap_fill)`.
#[inline]
pub(crate) fn next_write_block_nr(target_nr: i64, infile: i64) -> (i64, bool) {
    if target_nr > infile {
        (infile, true)
    } else {
        (target_nr, false)
    }
}

/// Advances the on-disk `infile` high-water mark after writing `pages` starting at `written_nr`.
#[inline]
pub(crate) fn advance_infile(written_nr: i64, pages: u32, current_infile: i64) -> i64 {
    current_infile.max(written_nr + i64::from(pages))
}

/// A swap file name and the full path it had when it was made.
#[derive(Debug)]
pub struct SwapNames {
    name: CString,
    full: Option<CString>,
}

impl SwapNames {
    /// Resolves the full path of `name`. This uses the editor's allocator, which may call
    /// [`mf_release_all`]: no borrow of a [`MemFile`] may be live.
    pub fn new(name: CString) -> Self {
        // SAFETY: `name` is NUL-terminated; the result is null or an owned NUL-terminated string.
        let full = unsafe {
            let raw = full_name_save(name.as_ptr().cast(), false);
            let full = (!raw.is_null()).then(|| CStr::from_ptr(raw.cast()).to_owned());
            reovim_xfree(raw.cast());
            full
        };
        Self { name, full }
    }
}

#[cfg(unix)]
fn file_path(name: &CStr) -> Cow<'_, Path> {
    use std::os::unix::ffi::OsStrExt;
    Cow::Borrowed(Path::new(std::ffi::OsStr::from_bytes(name.to_bytes())))
}
#[cfg(not(unix))]
fn file_path(name: &CStr) -> Cow<'_, Path> {
    Cow::Owned(name.to_string_lossy().into_owned().into())
}

/// Opens the swap file `name`. A new one takes only a name that nobody uses, not even a symbolic link:
/// `create_new` leaves that to the system, so no other editor can come in between.
fn open_swap(name: &CStr, mode: OpenMode) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    if mode == OpenMode::Create {
        options.write(true).create_new(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(OPEN_FLAGS[4]);
    }
    options.open(file_path(name))
}

#[cfg(unix)]
fn disk_block_size(file: &File) -> u64 {
    use std::os::unix::fs::MetadataExt;
    file.metadata().map_or(0, |info| info.blksize())
}
#[cfg(not(unix))]
fn disk_block_size(_file: &File) -> u64 {
    // libuv reports this size for every file.
    4096
}

/// Size of `file` in bytes, 0 if it cannot be found.
fn file_size(mut file: &File) -> i64 {
    file.seek(SeekFrom::End(0)).map_or(0, u64::cast_signed)
}

/// Closes `file` and tells whether that worked, which dropping it does not.
#[cfg(unix)]
fn close_swap(file: File) -> Result<(), SwapError> {
    use std::os::fd::IntoRawFd;
    // SAFETY: `into_raw_fd` gives up the open descriptor, which is closed only here.
    if unsafe { crate::ffi::libc_ext::close(file.into_raw_fd()) } < 0 {
        return Err(SwapError::Close);
    }
    Ok(())
}
#[cfg(not(unix))]
fn close_swap(file: File) -> Result<(), SwapError> {
    drop(file);
    Ok(())
}

/// Flushes `file` to the device.
#[cfg(unix)]
fn full_fsync(file: &File) -> bool {
    use std::os::fd::AsRawFd;
    crate::upcalls::reovim_upcall_l2_mf_os_fsync(file.as_raw_fd()) == 0
}
#[cfg(not(unix))]
fn full_fsync(file: &File) -> bool {
    file.sync_all().is_ok()
}

/// Orders the writes to `file` before any later write without a full device flush (APFS
/// `F_BARRIERFSYNC`). Falls back to [`full_fsync`] where the barrier is missing or refused.
fn barrier_fsync(file: &File) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        const F_BARRIERFSYNC: i32 = 85;
        // SAFETY: `file` keeps the descriptor open; F_BARRIERFSYNC takes no argument.
        if unsafe { crate::ffi::libc_ext::fcntl(file.as_raw_fd(), F_BARRIERFSYNC) } != -1 {
            return true;
        }
    }
    full_fsync(file)
}

/// Tells one memfile from another, also from a later one in the same memory. What to hold across
/// code that can give the buffer another memfile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemFileId(u64);

impl MemFileId {
    fn next() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        Self(MADE.fetch_add(1, Ordering::Relaxed))
    }
}

/// The blocks of a buffer, in memory and in its swap file.
pub struct MemFile {
    id: MemFileId,
    slab: Vec<Option<Block>>,
    vacant: Vec<BlockId>,
    index: BlockIndex,
    /// All blocks, new ones last; a removed block's place is taken by the last one. [`sync`]
    /// numbers negative blocks in this order, so it decides the bytes of the swap file.
    order: Vec<BlockId>,
    /// Negative numbers that got a page, until the pointer blocks no longer use them.
    translations: NumberMap<i64>,
    /// The last run is the only one a new block may use.
    free: Vec<FreeRun>,
    name: Option<CString>,
    full_name: Option<CString>,
    file: Option<File>,
    mode: OpenMode,
    /// The swap file was closed after a failed write and could not be opened again.
    reopen: bool,
    maximum: i64,
    minimum: i64,
    negative: i64,
    infile: i64,
    page_size: u32,
    dirty: Dirty,
}

impl MemFile {
    /// Without names the blocks are kept in memory only.
    pub fn open(names: Option<SwapNames>, mode: OpenMode) -> Result<Self, SwapError> {
        let mut m = Self {
            id: MemFileId::next(),
            slab: Vec::new(),
            vacant: Vec::new(),
            index: BlockIndex::default(),
            order: Vec::new(),
            translations: NumberMap::default(),
            free: Vec::new(),
            name: None,
            full_name: None,
            file: None,
            mode,
            reopen: false,
            maximum: 0,
            minimum: -1,
            negative: 0,
            infile: 0,
            page_size: 4096,
            dirty: Dirty::No,
        };
        if let Some(names) = names {
            m.open_named(names, mode)?;
        }
        if let Some(file) = &m.file {
            m.page_size = choose_page_size(disk_block_size(file));
            if mode == OpenMode::Recover {
                m.maximum = initial_block_count(file_size(file), m.page_size);
                m.infile = m.maximum;
            }
        }
        Ok(m)
    }

    pub fn id(&self) -> MemFileId {
        self.id
    }

    /// Gives a file that is in memory only a new swap file.
    pub fn open_file(&mut self, names: SwapNames) -> Result<(), SwapError> {
        self.open_named(names, OpenMode::Create)?;
        self.dirty = Dirty::Yes;
        Ok(())
    }

    fn open_named(&mut self, names: SwapNames, mode: OpenMode) -> Result<(), SwapError> {
        self.clear_names();
        self.file = None;
        self.mode = mode;
        self.file = Some(open_swap(&names.name, mode).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                SwapError::Taken
            } else {
                SwapError::Open
            }
        })?);
        self.set_names(names);
        Ok(())
    }

    /// Frees all blocks; `delete` also removes the swap file.
    pub fn close(mut self, delete: bool) -> Result<(), SwapError> {
        let closed = self.close_descriptor();
        if delete {
            self.remove_file();
        }
        closed
    }

    /// Closes the swap file but keeps its names and all blocks.
    pub fn close_descriptor(&mut self) -> Result<(), SwapError> {
        self.file.take().map_or(Ok(()), close_swap)
    }

    /// Opens the swap file of the current name again for reading and writing.
    pub fn reopen_existing(&mut self) -> bool {
        self.file = self.name.as_deref().and_then(|name| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(file_path(name))
                .ok()
        });
        self.file.is_some()
    }

    fn remove_file(&self) {
        if let Some(name) = &self.name {
            let _ = fs::remove_file(file_path(name));
        }
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        self.file.is_some()
    }

    /// Gives the swap file to group `gid`.
    #[cfg(unix)]
    pub fn set_group(&self, gid: u32) -> io::Result<()> {
        let file = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        std::os::unix::fs::fchown(file, None, Some(gid))
    }

    #[inline]
    pub fn name(&self) -> Option<&CStr> {
        self.name.as_deref()
    }

    pub fn clear_names(&mut self) {
        self.name = None;
        self.full_name = None;
    }

    pub fn set_names(&mut self, names: SwapNames) {
        self.name = Some(names.name);
        self.full_name = names.full;
    }

    /// Makes the name absolute, for a change of the current directory.
    pub fn use_full_name(&mut self) {
        if self.name.is_some()
            && let Some(full) = self.full_name.take()
        {
            self.name = Some(full);
        }
    }

    #[inline]
    pub fn dirty(&self) -> Dirty {
        self.dirty
    }

    #[inline]
    pub fn set_dirty(&mut self, dirty: Dirty) {
        self.dirty = dirty;
    }

    #[inline]
    pub fn page_size(&self) -> u32 {
        self.page_size
    }

    #[inline]
    pub fn set_page_size(&mut self, size: u32) {
        self.page_size = size;
    }

    /// Recovery: takes the page size that block 0, read as `header` with a smaller one, gives.
    /// Returns false if it is smaller than the current page size.
    pub fn adopt_page_size(&mut self, header: BlockId, size: u32) -> bool {
        let previous = core::mem::replace(&mut self.page_size, size);
        if size < previous {
            return false;
        }
        self.maximum = self.file.as_ref().map_or(0, file_size) / i64::from(size);
        self.infile = self.maximum;
        // A damaged header can ask for gigabytes, which cost nothing as long as they are not used.
        let mut data = vec![0; size as usize].into_boxed_slice();
        let block = self.block_mut(header);
        data[..block.data.len()].copy_from_slice(&block.data);
        block.data = data;
        true
    }

    /// Number of pages, which is one more than the highest block number.
    #[inline]
    pub fn block_count(&self) -> i64 {
        self.maximum
    }

    /// Number of blocks that are or were negative and still have to be translated.
    #[inline]
    pub fn negative_count(&self) -> i64 {
        self.negative
    }

    #[inline]
    pub fn need_translation(&self) -> bool {
        self.name.is_some() && self.negative > 0
    }

    /// The first `pages` pages of the swap file were written by someone else.
    pub fn raise_infile(&mut self, pages: i64) {
        self.infile = self.infile.max(pages);
    }

    /// # Panics
    /// If the block was freed.
    #[inline]
    pub fn block(&self, id: BlockId) -> &Block {
        self.slab[id.slot()].as_ref().expect("live block")
    }

    /// Block `id` if it still is block `number`: it may have been released since, and its place
    /// taken.
    #[inline]
    pub(crate) fn resident(&self, id: BlockId, number: BlockNr) -> Option<&Block> {
        self.slab
            .get(id.slot())?
            .as_ref()
            .filter(|block| block.number == number)
    }

    /// # Panics
    /// If the block was freed.
    #[inline]
    pub fn block_mut(&mut self, id: BlockId) -> &mut Block {
        self.slab[id.slot()].as_mut().expect("live block")
    }

    /// Two different blocks at once.
    ///
    /// # Panics
    /// If they are the same block or one was freed.
    pub fn blocks_mut(&mut self, ids: [BlockId; 2]) -> [&mut Block; 2] {
        self.slab
            .get_disjoint_mut(ids.map(BlockId::slot))
            .expect("two blocks")
            .map(|block| block.as_mut().expect("live block"))
    }

    /// The block with number `nr` if it is in memory; does not lock it.
    #[inline]
    pub fn find(&self, nr: BlockNr) -> Option<BlockId> {
        self.index.get(nr.0)
    }

    fn insert(&mut self, mut block: Block) -> BlockId {
        block.position = self.order.len();
        let number = block.number.0;
        let id = match self.vacant.pop() {
            Some(id) => {
                self.slab[id.slot()] = Some(block);
                id
            }
            None => {
                self.slab.push(Some(block));
                BlockId::from_slot(self.slab.len() - 1)
            }
        };
        self.link(id, number);
        id
    }

    fn link(&mut self, id: BlockId, number: i64) {
        self.order.push(id);
        let old = self.index.insert(number, id);
        debug_assert!(old.is_none(), "block {number} exists already");
    }

    fn unlink(&mut self, id: BlockId) {
        let Block {
            number, position, ..
        } = *self.block(id);
        self.index.remove(number.0);
        self.order.swap_remove(position);
        if let Some(&moved) = self.order.get(position) {
            self.block_mut(moved).position = position;
        }
    }

    fn remove(&mut self, id: BlockId) -> Block {
        self.unlink(id);
        self.vacant.push(id);
        self.slab[id.slot()].take().expect("live block")
    }

    /// Takes the start of the last free run, if that run is long enough.
    fn take_free_pages(&mut self, pages: u32) -> Option<i64> {
        let run = self.free.last_mut().filter(|run| run.pages >= pages)?;
        let number = run.number;
        if run.pages > pages {
            run.number += i64::from(pages);
            run.pages -= pages;
        } else {
            self.free.pop();
        }
        Some(number)
    }

    fn take_pages(&mut self, pages: u32) -> i64 {
        self.take_free_pages(pages).unwrap_or_else(|| {
            let number = self.maximum;
            self.maximum += i64::from(pages);
            number
        })
    }

    fn zeroed(&self, pages: u32) -> Box<[u8]> {
        vec![0; block_byte_len_checked(pages, self.page_size) as usize].into_boxed_slice()
    }

    /// A new locked, dirty block of zeros. A `negative` one gets its page when it is written.
    pub fn new_block(&mut self, negative: bool, pages: u32) -> BlockId {
        let data = self.zeroed(pages);
        let number = if negative {
            let number = self.minimum;
            self.minimum -= 1;
            self.negative += 1;
            number
        } else {
            self.take_pages(pages)
        };
        self.dirty = Dirty::Yes;
        self.insert(Block {
            number: BlockNr(number),
            pages,
            flags: LOCKED | DIRTY,
            data,
            position: 0,
        })
    }

    /// Locks block `nr`, reading its `pages` pages if it is not in memory. `None` if there is no
    /// such block.
    pub fn get(&mut self, nr: BlockNr, pages: u32) -> Result<Option<BlockId>, SwapError> {
        if !block_is_in_range(nr.0, self.minimum, self.maximum) {
            return Ok(None);
        }
        Ok(self.fetch(nr, pages)?.map(|(id, block)| {
            block.lock();
            id
        }))
    }

    /// Block `nr`, which is read (its `pages` pages) if it is not in memory. `None` if there is no
    /// such block. This does not lock it.
    #[inline]
    pub(crate) fn fetch(
        &mut self,
        nr: BlockNr,
        pages: u32,
    ) -> Result<Option<(BlockId, &mut Block)>, SwapError> {
        let id = match self.find(nr) {
            Some(id) => id,
            None => match self.load(nr, pages)? {
                Some(id) => id,
                None => return Ok(None),
            },
        };
        Ok(Some((id, self.block_mut(id))))
    }

    /// Reads block `nr`, which is not in memory; `None` if the swap file has no such block.
    #[cold]
    #[inline(never)]
    fn load(&mut self, nr: BlockNr, pages: u32) -> Result<Option<BlockId>, SwapError> {
        if pages == 0
            || !block_is_in_range(nr.0, self.minimum, self.maximum)
            || !block_is_on_disk(nr.0, self.infile)
        {
            return Ok(None);
        }
        let data = self.read(nr, pages)?;
        Ok(Some(self.insert(Block {
            number: nr,
            pages,
            flags: 0,
            data,
            position: 0,
        })))
    }

    /// A block was changed, as [`Self::put`] notes it for one that is unlocked.
    #[inline]
    pub(crate) fn note_change(&mut self) {
        if self.dirty != Dirty::NoSync {
            self.dirty = Dirty::Yes;
        }
    }

    fn read(&mut self, nr: BlockNr, pages: u32) -> Result<Box<[u8]>, SwapError> {
        let mut data = self.zeroed(pages);
        let offset = block_byte_offset(nr.0, self.page_size).cast_unsigned();
        let file = self.file.as_mut().ok_or(SwapError::NoFile)?;
        if file.seek(SeekFrom::Start(offset)).ok() != Some(offset) {
            return Err(SwapError::ReadSeek(io::Error::last_os_error()));
        }
        let count = loop {
            match file.read(&mut data) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                result => break result.ok(),
            }
        };
        if count != Some(data.len()) {
            return Err(SwapError::Read(io::Error::last_os_error()));
        }
        Ok(data)
    }

    /// Unlocks a block. `infile` gives a negative block its page now. All of this is also done
    /// when the block was not locked, which is an error.
    pub fn put(&mut self, id: BlockId, dirty: bool, infile: bool) -> Result<(), SwapError> {
        let memfile_dirty = self.dirty;
        let block = self.block_mut(id);
        let (flags, memfile_dirty, was_unlocked) =
            put_block_state(block.flags, dirty, memfile_dirty);
        block.flags = flags;
        self.dirty = memfile_dirty;
        if infile {
            self.translate_add(id);
        }
        if was_unlocked {
            return Err(SwapError::NotLocked);
        }
        Ok(())
    }

    /// Drops a block whose content is not needed any more; its pages can be used again.
    pub fn free(&mut self, id: BlockId) {
        let Block { number, pages, .. } = self.remove(id);
        if number.0 < 0 {
            self.negative -= 1;
        } else {
            self.free.push(FreeRun {
                number: number.0,
                pages,
            });
        }
    }

    /// Frees every block but the header. A `LargeFileStore` writes the text blocks of the swap file
    /// itself, so no block of the memline may be written over them.
    pub(crate) fn free_text_blocks(&mut self) {
        for number in 1..self.maximum {
            if let Some(id) = self.find(BlockNr(number)) {
                self.free(id);
            }
        }
        if self.dirty == Dirty::No {
            self.dirty = Dirty::Yes;
        }
    }

    /// Marks all blocks but the header to be written, for a new swap file.
    pub fn set_dirty_all(&mut self) {
        for block in self.slab.iter_mut().flatten() {
            if block.number.0 > 0 {
                block.flags |= DIRTY;
            }
        }
        self.dirty = Dirty::Yes;
    }

    /// Gives a negative block its page.
    fn translate_add(&mut self, id: BlockId) {
        let Block { number, pages, .. } = *self.block(id);
        if number.0 >= 0 {
            return;
        }
        let new = self.take_pages(pages);
        self.unlink(id);
        let position = self.order.len();
        let block = self.block_mut(id);
        block.number = BlockNr(new);
        block.position = position;
        self.link(id, new);
        self.translations.insert(number.0, new);
    }

    /// The page that negative block `old` got, which its only user takes over; `old` itself if it
    /// has none.
    pub fn translate_delete(&mut self, old: BlockNr) -> BlockNr {
        self.translations.remove(&old.0).map_or(old, |number| {
            self.negative -= 1;
            BlockNr(number)
        })
    }

    /// Writes a block, after the pages between it and the end of the swap file.
    fn write(&mut self, id: BlockId) -> Result<(), SwapError> {
        if self.file.is_none() && !self.reopen {
            return Err(SwapError::NoFile);
        }
        self.translate_add(id);
        let target = self.block(id).number.0;
        loop {
            let (nr, is_gap_fill) = next_write_block_nr(target, self.infile);
            let source = if is_gap_fill {
                self.find(BlockNr(nr))
            } else {
                Some(id)
            };
            // A page that no block in memory has gets any content.
            let pages = source.map_or(1, |source| self.block(source).pages);
            self.write_pages(nr, pages, source.unwrap_or(id))?;
            set_did_swapwrite_msg(false);
            if let Some(source) = source {
                self.block_mut(source).flags &= !DIRTY;
            }
            self.infile = advance_infile(nr, pages, self.infile);
            if nr == target {
                return Ok(());
            }
        }
    }

    /// Writes the first `pages` pages of `source` at `nr`; after a failure once more, with the swap
    /// file opened again.
    fn write_pages(&mut self, nr: i64, pages: u32, source: BlockId) -> Result<(), SwapError> {
        let offset = block_byte_offset(nr, self.page_size).cast_unsigned();
        let len = self.page_size.wrapping_mul(pages) as usize;
        reovim_base::own_work::done();
        for retry in [false, true] {
            if retry {
                // The old descriptor is closed first.
                self.file = None;
                self.file = self
                    .name
                    .as_deref()
                    .and_then(|name| open_swap(name, self.mode).ok());
                self.reopen = self.file.is_none();
            }
            if let Some(mut file) = self.file.as_ref() {
                if file.seek(SeekFrom::Start(offset)).ok() != Some(offset) {
                    return Err(SwapError::WriteSeek(io::Error::last_os_error()));
                }
                if file.write_all(&self.block(source).data[..len]).is_ok() {
                    return Ok(());
                }
            }
        }
        Err(SwapError::Write)
    }

    /// The next block that [`sync`] has to write, from place `*next` of the order.
    fn next_to_sync(&self, next: &mut usize, sync_flags: i32, ok: bool) -> Option<BlockId> {
        while let Some(&id) = self.order.get(*next) {
            *next += 1;
            let block = self.block(id);
            if should_sync_block(block.number.0, block.flags, sync_flags, ok, self.infile) {
                return Some(id);
            }
        }
        None
    }

    /// Drops the block at `place` of the order if it is not locked, after writing it if it is dirty.
    /// Returns whether it is gone, `None` if there is no such place.
    fn release(&mut self, place: usize) -> Option<Result<bool, SwapError>> {
        let id = *self.order.get(place)?;
        let flags = self.block(id).flags;
        if flags & LOCKED != 0 {
            return Some(Ok(false));
        }
        if flags & DIRTY != 0
            && let Err(error) = self.write(id)
        {
            return Some(Err(error));
        }
        self.remove(id);
        Some(Ok(true))
    }
}

/// Whether the main loop is already processing events.
fn main_loop_is_recursive() -> bool {
    let recursive = crate::startup::globals_retired::main_loop
        .get()
        .cast_const()
        .cast::<u8>()
        .wrapping_add(1920)
        .cast::<i32>();
    // SAFETY: `main_loop` is a static, and its `recursive` count is at this offset.
    unsafe { *recursive != 0 }
}

/// Writes the changed blocks of `buf` to its swap file and returns whether that worked.
///
/// `flags`: 1 also negative blocks, 2 stop when a character was typed, 4 fsync (with
/// [`MFS_BARRIER`] only a barrier), 8 only block 0.
pub fn sync(buf: &mut LiveBufferMut<'_>, flags: i32) -> bool {
    let Some(file) = lines_mut(buf).file.as_deref_mut() else {
        return false;
    };
    if !file.is_open() {
        file.dirty = Dirty::No;
        return false;
    }
    let is_empty = file.order.is_empty();
    let interrupted = got_int();
    set_got_int(false);
    let mut ok = true;
    let mut next = 0;
    while let Some(file) = lines_mut(buf).file.as_deref_mut()
        && let Some(id) = file.next_to_sync(&mut next, flags, ok)
    {
        if let Err(error) = file.write(id) {
            error.report();
            if !ok {
                break;
            }
            ok = false;
        }
        if flags & 2 != 0 {
            if os_char_avail() {
                break;
            }
        } else if !main_loop_is_recursive() {
            os_breakcheck();
        }
        if got_int() {
            break;
        }
    }
    if let Some(file) = lines_mut(buf).file.as_deref_mut() {
        if is_empty || !ok {
            file.dirty = Dirty::No;
        }
        if flags & 4 != 0 {
            ok &= file.file.as_ref().is_some_and(|file| {
                if flags & MFS_BARRIER != 0 {
                    barrier_fsync(file)
                } else {
                    full_fsync(file)
                }
            });
        }
    } else {
        ok = false;
    }
    set_got_int(got_int() | interrupted);
    ok
}

/// Closes and removes the swap file of `buf`; its blocks stay in memory. `getlines` first loads all
/// lines.
pub fn close_file(buf: &mut LiveBufferMut<'_>, getlines: bool) {
    if !has_open_file(buf) {
        return;
    }
    if getlines {
        for line in 1..=buf.read(buf::LINES) {
            // SAFETY: `buf` is a live buffer; the returned text is not used.
            unsafe { ml_get_buf(buf.as_ptr(), line) };
        }
    }
    let Some(file) = lines_mut(buf).file.as_deref_mut().filter(|f| f.is_open()) else {
        return;
    };
    let closed = file.close_descriptor();
    file.remove_file();
    file.clear_names();
    if let Err(error) = closed {
        error.report();
    }
}

fn has_open_file(buf: &mut LiveBufferMut<'_>) -> bool {
    lines_mut(buf).file.as_ref().is_some_and(|f| f.is_open())
}

/// Frees the memory of all blocks that are not in use, writing the changed ones to their swap file.
/// Returns whether there were any. The allocator calls it when it runs out of memory.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn mf_release_all() -> bool {
    let mut released = false;
    let mut current = BufferNumber::of_opt(reovim_base::live_state::buffers().next());
    while let Some(mut buf) = current.get_mut() {
        released |= release_blocks(&mut buf);
        // The rest has to wait for the next call if this buffer was wiped out.
        current = BufferNumber::of_opt(current.get().and_then(LiveBuffer::next));
    }
    released
}

fn release_blocks(buf: &mut LiveBufferMut<'_>) -> bool {
    if lines_mut(buf).file.is_none() {
        return false;
    }
    if !has_open_file(buf) && buf.read(buf::MAY_SWAP) {
        let number = BufferNumber::of(buf.as_ref());
        ml_open_file(buf);
        // The prompt about another swap file can wipe the buffer out.
        if !number.is_live() {
            return false;
        }
    }
    if !has_open_file(buf) {
        return false;
    }
    let mut released = false;
    let mut place = 0;
    while let Some(file) = lines_mut(buf).file.as_deref_mut()
        && let Some(result) = file.release(place)
    {
        match result {
            Ok(true) => released = true,
            Ok(false) => place += 1,
            Err(error) => {
                error.report();
                place += 1;
            }
        }
    }
    released
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::AtomicU32;
    use std::path::PathBuf;

    fn in_memory() -> MemFile {
        MemFile::open(None, OpenMode::Recover).expect("no file to open")
    }

    /// A path for a swap file, removed when the test ends.
    struct TempPath(PathBuf);

    impl TempPath {
        fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let nr = COUNT.fetch_add(1, Ordering::Relaxed);
            Self(std::env::temp_dir().join(format!("rvim-memfile-{}-{nr}", std::process::id())))
        }

        fn names(&self) -> SwapNames {
            let name = CString::new(self.0.to_str().expect("UTF-8 path")).expect("no NUL");
            SwapNames {
                full: Some(name.clone()),
                name,
            }
        }

        fn create(&self) -> MemFile {
            let mut m = in_memory();
            m.open_file(self.names()).expect("new swap file");
            m
        }

        fn recover(&self) -> MemFile {
            let mut m = MemFile::open(Some(self.names()), OpenMode::Recover).expect("swap file");
            // The files of these tests have pages of this size on every file system.
            m.set_page_size(4096);
            m.maximum = initial_block_count(m.file.as_ref().map_or(0, file_size), 4096);
            m.infile = m.maximum;
            m
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn filled(m: &mut MemFile, negative: bool, pages: u32, byte: u8) -> BlockId {
        let id = m.new_block(negative, pages);
        m.block_mut(id).data_mut().fill(byte);
        m.put(id, true, false).expect("block is locked");
        id
    }

    fn numbers(m: &MemFile) -> Vec<i64> {
        for (place, &id) in m.order.iter().enumerate() {
            assert_eq!(m.block(id).position, place);
            assert_eq!(m.find(m.block(id).number()), Some(id));
        }
        let indexed = m.index.pages.iter().chain(&m.index.negative).flatten();
        assert_eq!(indexed.count(), m.order.len());
        m.order.iter().map(|&id| m.block(id).number.0).collect()
    }

    #[test]
    fn page_size_and_initial_blocks() {
        assert_eq!(choose_page_size(512), 4096);
        assert_eq!(choose_page_size(4096), 4096);
        assert_eq!(choose_page_size(16384), 16384);
        assert_eq!(choose_page_size(100_000), 4096);

        assert_eq!(initial_block_count(0, 4096), 0);
        assert_eq!(initial_block_count(-1, 4096), 0);
        assert_eq!(initial_block_count(1, 4096), 1);
        assert_eq!(initial_block_count(4096, 4096), 1);
        assert_eq!(initial_block_count(4097, 4096), 2);
    }

    #[test]
    fn block_range_offset_and_state_helpers() {
        assert_eq!(block_byte_offset(3, 4096), 12288);
        assert_eq!(block_byte_len_checked(2, 4096), 8192);
        assert!(block_is_in_range(0, -1, 5));
        assert!(!block_is_in_range(-1, -1, 5));
        assert!(!block_is_in_range(5, -1, 5));
        assert!(block_is_on_disk(0, 3));
        assert!(!block_is_on_disk(-1, 3));
        assert!(!block_is_on_disk(3, 3));

        assert_eq!(
            put_block_state(LOCKED, true, Dirty::No),
            (DIRTY, Dirty::Yes, false)
        );
        assert_eq!(
            put_block_state(LOCKED, true, Dirty::NoSync),
            (DIRTY, Dirty::NoSync, false)
        );
        assert_eq!(put_block_state(0, false, Dirty::No), (0, Dirty::No, true));

        assert!(should_sync_block(1, DIRTY, 0, true, 5));
        assert!(!should_sync_block(-1, DIRTY, 0, true, 5));
        assert!(should_sync_block(-1, DIRTY, 1, true, 5));
        assert!(!should_sync_block(1, DIRTY, 8, true, 5));
        assert!(should_sync_block(0, DIRTY, 8, true, 5));
        assert!(!should_sync_block(5, DIRTY, 0, false, 5));

        assert_eq!(next_write_block_nr(5, 3), (3, true));
        assert_eq!(next_write_block_nr(2, 3), (2, false));
        assert_eq!(advance_infile(3, 2, 3), 5);
        assert_eq!(advance_infile(1, 1, 5), 5);
    }

    #[test]
    fn handles_are_one_word_with_a_null_niche() {
        assert_eq!(size_of::<Option<BlockId>>(), 8);
        assert_eq!(size_of::<Option<Box<MemFile>>>(), 8);
    }

    #[test]
    fn a_freed_slot_is_used_again() {
        let mut m = in_memory();
        let a = filled(&mut m, false, 1, 1);
        let b = filled(&mut m, false, 1, 2);
        m.free(a);
        assert_eq!(m.find(BlockNr(0)), None);
        let c = filled(&mut m, false, 1, 3);
        assert_eq!(c, a);
        assert_eq!(m.slab.len(), 2);
        assert_eq!(m.block(b).data()[0], 2);
        assert_eq!(m.block(c).data()[0], 3);
    }

    #[test]
    fn a_new_block_is_zeroed_locked_and_dirty() {
        let mut m = in_memory();
        let a = filled(&mut m, false, 2, 9);
        assert_eq!(m.block(a).pages(), 2);
        m.free(a);
        m.set_dirty(Dirty::NoSync);
        let b = m.new_block(false, 2);
        assert_eq!(m.block(b).data(), &[0; 8192]);
        assert_eq!(m.block(b).flags, LOCKED | DIRTY);
        assert_eq!(m.dirty(), Dirty::Yes);
        assert!(m.put(b, false, false).is_ok());
        assert!(matches!(m.put(b, false, false), Err(SwapError::NotLocked)));
    }

    #[test]
    fn the_last_block_takes_the_place_of_a_removed_one() {
        let mut m = in_memory();
        let ids: Vec<_> = (0..5).map(|n| filled(&mut m, false, 1, n)).collect();
        m.free(ids[1]);
        assert_eq!(numbers(&m), [0, 4, 2, 3]);
        m.free(ids[3]);
        assert_eq!(numbers(&m), [0, 4, 2]);
        m.free(ids[0]);
        assert_eq!(numbers(&m), [2, 4]);
    }

    #[test]
    fn translation_moves_the_block_to_the_end_of_a_running_walk() {
        let path = TempPath::new();
        let mut m = path.create();
        filled(&mut m, false, 1, b'0');
        for byte in *b"abc" {
            filled(&mut m, true, 1, byte);
        }
        assert_eq!(numbers(&m), [0, -1, -2, -3]);
        // The walk of `sync`: writing -1 moves -3 into its place, which the walk has passed.
        let mut next = 0;
        let mut written = Vec::new();
        while let Some(id) = m.next_to_sync(&mut next, 1, true) {
            written.push(m.block(id).number.0);
            m.write(id).expect("written");
        }
        assert_eq!(written, [0, -1, -2]);
        assert_eq!(numbers(&m), [0, -3, 1, 2]);
        assert_eq!(m.negative_count(), 3);
        // The next sync gets the block that was left out.
        next = 0;
        let last = m.next_to_sync(&mut next, 1, true).expect("dirty block");
        assert_eq!(m.block(last).number(), BlockNr(-3));
        m.write(last).expect("written");
        assert_eq!(numbers(&m), [0, 2, 1, 3]);
        let bytes = fs::read(&path.0).expect("swap file");
        let pages: Vec<u8> = bytes.chunks(4096).map(|page| page[0]).collect();
        assert_eq!(pages, *b"0abc");
    }

    #[test]
    fn free_runs_are_a_stack_of_which_only_the_top_is_used() {
        let mut m = in_memory();
        let ids: Vec<_> = [1, 3, 2, 1]
            .into_iter()
            .map(|pages| filled(&mut m, false, pages, 0))
            .collect();
        let new = |m: &mut MemFile, pages| {
            let id = m.new_block(false, pages);
            m.block(id).number().0
        };
        m.free(ids[1]); // pages 1-3
        m.free(ids[2]); // pages 4-5
        // Too small, although the run below it would do.
        assert_eq!(new(&mut m, 3), 7);
        // Split, then the exact rest, then the run below.
        assert_eq!(new(&mut m, 1), 4);
        assert_eq!(new(&mut m, 1), 5);
        assert_eq!(new(&mut m, 3), 1);
        assert!(m.free.is_empty());
        assert_eq!(new(&mut m, 1), 10);
    }

    #[test]
    fn negative_blocks_leave_free_runs_alone() {
        let mut m = in_memory();
        let a = filled(&mut m, false, 1, 0);
        m.free(a);
        let b = filled(&mut m, true, 1, 0);
        assert_eq!(m.block(b).number(), BlockNr(-1));
        assert_eq!(m.free.len(), 1);
        // Freeing one gives no pages back.
        m.free(b);
        assert_eq!(m.free.len(), 1);
        assert_eq!(m.negative_count(), 0);
    }

    #[test]
    fn a_translation_is_used_once() {
        let path = TempPath::new();
        let mut m = path.create();
        let header = filled(&mut m, false, 1, 0);
        let spare = filled(&mut m, false, 2, 0);
        m.free(spare);
        let id = m.new_block(true, 1);
        assert!(m.need_translation());
        m.put(id, true, true).expect("block is locked");
        // The translation does use the free run.
        assert_eq!(m.block(id).number(), BlockNr(1));
        assert_eq!(
            m.free.last().map(|run| (run.number, run.pages)),
            Some((2, 1))
        );
        assert_eq!(m.negative_count(), 1);
        assert_eq!(m.translate_delete(BlockNr(-1)), BlockNr(1));
        assert_eq!(m.negative_count(), 0);
        assert!(!m.need_translation());
        assert_eq!(m.translate_delete(BlockNr(-1)), BlockNr(-1));
        assert_eq!(m.negative_count(), 0);
        assert_eq!(m.block(header).number(), BlockNr(0));
    }

    #[test]
    fn blocks_come_back_from_the_file() {
        let path = TempPath::new();
        let mut m = path.create();
        let a = filled(&mut m, false, 1, b'a');
        let b = filled(&mut m, false, 2, b'b');
        m.write(a).expect("written");
        m.write(b).expect("written");
        // `release` drops blocks that are written; `get` reads them again.
        assert!(matches!(m.release(0), Some(Ok(true))));
        assert!(matches!(m.release(0), Some(Ok(true))));
        assert!(m.release(0).is_none());
        let b = m.get(BlockNr(1), 2).expect("read").expect("block 1");
        assert_eq!(m.block(b).data(), &[b'b'; 8192]);
        assert!(matches!(m.release(0), Some(Ok(false))), "it is locked");
        assert!(matches!(m.get(BlockNr(3), 1), Ok(None)));
        assert!(matches!(m.get(BlockNr(0), 0), Ok(None)));
        m.close(false).expect("closed");

        let mut m = path.recover();
        let a = m.get(BlockNr(0), 1).expect("read").expect("block 0");
        assert_eq!(m.block(a).data(), &[b'a'; 4096]);
        m.close(true).expect("closed");
        assert!(!path.0.exists());
    }

    #[test]
    fn writing_past_the_end_fills_the_gap() {
        let path = TempPath::new();
        let mut m = path.create();
        let a = filled(&mut m, false, 1, b'a');
        let b = filled(&mut m, false, 2, b'b');
        let hole = filled(&mut m, false, 1, b'x');
        m.free(hole);
        let run = m.free.pop();
        let c = filled(&mut m, false, 1, b'c');
        m.free.extend(run);
        m.write(c).expect("written");
        let bytes = fs::read(&path.0).expect("swap file");
        let pages: Vec<u8> = bytes.chunks(4096).map(|page| page[0]).collect();
        // Page 3 has no block, so it gets the content of the block being written.
        assert_eq!(pages, *b"abbcc");
        for id in [a, b, c] {
            assert_eq!(m.block(id).flags & DIRTY, 0);
        }
        assert_eq!(m.infile, 5);
    }

    #[test]
    fn a_short_read_is_an_error_and_leaves_no_block() {
        let path = TempPath::new();
        fs::write(&path.0, [1; 5000]).expect("file");
        let mut m = path.recover();
        assert_eq!(m.maximum, 2);
        assert!(matches!(m.get(BlockNr(0), 1), Ok(Some(_))));
        assert!(matches!(m.get(BlockNr(1), 1), Err(SwapError::Read(_))));
        assert_eq!(numbers(&m), [0]);
        m.close_descriptor().expect("closed");
        assert!(matches!(m.get(BlockNr(1), 1), Err(SwapError::NoFile)));
    }

    #[test]
    fn a_failed_write_opens_the_file_again() {
        let path = TempPath::new();
        let mut m = path.create();
        let a = filled(&mut m, false, 1, b'a');
        // Writing fails on a read-only descriptor. The new one must not find the old file.
        m.file = Some(File::open(&path.0).expect("swap file"));
        assert!(matches!(m.write(a), Err(SwapError::Write)));
        assert!(!m.is_open() && m.reopen);
        assert_eq!(m.block(a).flags & DIRTY, DIRTY);
        fs::remove_file(&path.0).expect("removed");
        m.write(a).expect("written to a new file");
        assert!(m.is_open() && !m.reopen);
        assert_eq!(fs::read(&path.0).expect("swap file"), [b'a'; 4096]);
    }

    #[test]
    fn a_new_swap_file_must_not_exist() {
        let path = TempPath::new();
        fs::write(&path.0, b"").expect("file");
        let mut m = in_memory();
        assert!(matches!(m.open_file(path.names()), Err(SwapError::Taken)));
        assert!(!m.is_open() && m.name().is_none());
        assert!(m.dirty() == Dirty::No);
        let id = filled(&mut m, false, 1, 0);
        assert!(matches!(m.write(id), Err(SwapError::NoFile)));
    }

    #[test]
    fn recovery_takes_the_page_size_of_the_header() {
        let path = TempPath::new();
        fs::write(&path.0, [7; 3 * 4096 + 10]).expect("file");
        let mut m = path.recover();
        m.set_page_size(1048);
        let header = m.get(BlockNr(0), 1).expect("read").expect("block 0");
        assert!(m.adopt_page_size(header, 4096));
        assert_eq!((m.maximum, m.infile), (3, 3));
        assert_eq!(m.block(header).data().len(), 4096);
        assert_eq!(m.block(header).data()[..1048], [7; 1048]);
        assert!(!m.adopt_page_size(header, 1048));
    }

    #[test]
    fn text_blocks_are_freed_in_number_order() {
        let mut m = in_memory();
        for pages in [1, 2, 1] {
            filled(&mut m, false, pages, 0);
        }
        m.set_dirty(Dirty::No);
        m.free_text_blocks();
        assert_eq!(numbers(&m), [0]);
        let runs: Vec<_> = m.free.iter().map(|run| (run.number, run.pages)).collect();
        assert_eq!(runs, [(1, 2), (3, 1)]);
        assert_eq!(m.dirty(), Dirty::Yes);
    }

    #[test]
    fn a_released_block_is_not_taken_for_the_one_in_its_place() {
        let path = TempPath::new();
        let mut m = path.create();
        let first = filled(&mut m, false, 1, b'a');
        let number = m.block(first).number();
        assert!(m.resident(first, number).is_some());
        assert!(matches!(m.release(0), Some(Ok(true))));
        assert!(m.resident(first, number).is_none());

        let second = filled(&mut m, false, 1, b'b');
        assert_eq!(second, first, "the place is used again");
        assert!(m.resident(first, number).is_none());
        assert!(m.resident(second, m.block(second).number()).is_some());
    }
}
