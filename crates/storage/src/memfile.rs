//! Swap block ownership, free-list reuse, disk retry and number translation.
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    maps::{
        Map, reovim_map_del, reovim_map_destroy, reovim_map_get, reovim_map_put_ref, reovim_mh_get,
    },
};
use core::{ffi::c_void, mem, ptr};
use reovim_base::typed_refs::{BufferIter, BufferRef, buf};
const DIRTY: u32 = 1;
const LOCKED: u32 = 2;
/// With `4` (fsync): order the swap writes before later writes instead of flushing the device
/// (`RS-180`). `:w` uses it because the target file's own full fsync follows and makes both durable.
pub const MFS_BARRIER: i32 = 0x20;

/// Orders `fd`'s writes before any later write without a full device flush (APFS
/// `F_BARRIERFSYNC`). Falls back to `os_fsync` where the barrier is missing or refused.
fn barrier_fsync(fd: i32) -> i32 {
    #[cfg(target_os = "macos")]
    {
        const F_BARRIERFSYNC: i32 = 85;
        // SAFETY: `fd` is the memfile's open descriptor; F_BARRIERFSYNC takes no argument.
        if unsafe { crate::ffi::libc_ext::fcntl(fd, F_BARRIERFSYNC) } != -1 {
            return 0;
        }
    }
    // SAFETY: `fd` is the memfile's open descriptor.
    unsafe { os_fsync(fd) }
}
#[repr(C)]
pub struct Block {
    pub number: i64,
    pub data: *mut c_void,
    pub pages: u32,
    pub flags: u32,
}
#[repr(C)]
pub struct MemFile {
    pub name: *mut u8,
    pub fullname: *mut u8,
    pub fd: i32,
    pub open_flags: i32,
    pub reopen: bool,
    pub free: *mut Block,
    pub blocks: Map,
    pub translations: Map,
    pub maximum: i64,
    pub minimum: i64,
    pub negative: i64,
    pub infile: i64,
    pub page_size: u32,
    pub dirty: i32,
}
/// `offsetof(buf_T, b_ml.ml_mfp)`.
pub const BUFFER_MEMFILE: usize = 16;
#[inline(always)]
pub fn recursive() -> *const i32 {
    crate::startup::globals_retired::main_loop
        .get()
        .cast_const()
        .cast::<u8>()
        .wrapping_add(1920)
        .cast()
}
#[inline(always)]
pub fn first_buffer() -> *mut *mut c_void {
    crate::startup::globals_retired::firstbuf.get().cast()
}
#[inline(always)]
pub const fn flags() -> [i32; 5] {
    OPEN_FLAGS
}

impl MemFile {
    /// Pushes an unowned block header onto `self`'s free list.
    #[inline]
    fn insert_free(&mut self, b: &mut Block) {
        b.data = self.free.cast();
        self.free = ptr::from_mut(b);
    }
}

pub unsafe fn lookup(m: *mut Map, key: i64) -> *mut Block {
    // SAFETY: Caller passes a live `Map` whose values are `*mut Block`.
    unsafe {
        let empty: *mut Block = ptr::null_mut();
        *reovim_map_get(
            m,
            (&raw const key).cast(),
            8,
            1,
            mem::size_of::<*mut Block>(),
            (&raw const empty).cast(),
        )
        .cast::<*mut Block>()
    }
}
fn insert(m: *mut Map, key: i64, b: *mut Block) {
    // SAFETY: Caller passes a live `Map` and valid `Block` pointer.
    unsafe {
        let empty: *mut Block = ptr::null_mut();
        reovim_map_put_ref(
            m,
            (&raw const key).cast(),
            8,
            1,
            mem::size_of::<*mut Block>(),
            (&raw const empty).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<*mut Block>()
        .write(b);
    }
}
fn remove(m: *mut Map, mut key: i64) {
    // SAFETY: Caller passes a live `Map`.
    unsafe {
        let mut old: *mut Block = ptr::null_mut();
        reovim_map_del(
            m,
            (&raw mut key).cast(),
            8,
            1,
            mem::size_of::<*mut Block>(),
            (&raw mut old).cast(),
            ptr::null_mut(),
        );
    }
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

/// Pure state transition for `reovim_mf_put`.
/// Returns `(new_block_flags, new_memfile_dirty, was_unlocked)`.
#[inline]
pub(crate) fn put_block_state(
    block_flags: u32,
    dirty: bool,
    memfile_dirty: i32,
) -> (u32, i32, bool) {
    let was_unlocked = block_flags & LOCKED == 0;
    let mut flags = block_flags & !LOCKED;
    let mut mf_dirty = memfile_dirty;
    if dirty {
        flags |= DIRTY;
        if mf_dirty != 2 {
            mf_dirty = 1;
        }
    }
    (flags, mf_dirty, was_unlocked)
}

/// Returns whether a block should be written during `reovim_mf_sync`.
#[inline]
pub(crate) fn should_sync_block(
    nr: i64,
    block_flags: u32,
    sync_flags: i32,
    status: i32,
    infile: i64,
) -> bool {
    if (sync_flags & 1 == 0 && nr < 0) || block_flags & DIRTY == 0 {
        return false;
    }
    if status != 1 && !block_is_on_disk(nr, infile) {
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

/// # Safety
/// Native supplies live storage, allocator and filesystem services; fname ownership is consumed.
pub unsafe extern "C-unwind" fn reovim_mf_open(name: *mut u8, flags: i32) -> *mut MemFile {
    // SAFETY: Caller supplies valid filename ownership (or null) and allocator/OS services are live.
    unsafe {
        let m = reovim_xmalloc(mem::size_of::<MemFile>()).cast::<MemFile>();
        // This allocation is not zeroed. Define the retry state before it can be read.
        (*m).reopen = false;
        (*m).open_flags = 0;
        if name.is_null() {
            (*m).name = ptr::null_mut();
            (*m).fullname = ptr::null_mut();
            (*m).fd = -1;
        } else if !reovim_mf_do_open(m, name, flags) {
            reovim_xfree(m.cast());
            return ptr::null_mut();
        }
        (*m).free = ptr::null_mut();
        (*m).dirty = 0;
        ptr::write_bytes(&raw mut (*m).blocks, 0, 1);
        ptr::write_bytes(&raw mut (*m).translations, 0, 1);
        (*m).page_size = if (*m).fd >= 0 {
            choose_page_size(block_size((*m).fd))
        } else {
            4096
        };
        let size = if (*m).fd < 0 || flags & (OPEN_FLAGS[0] | OPEN_FLAGS[1]) != 0 {
            0
        } else {
            lseek((*m).fd, 0, 2)
        };
        (*m).maximum = initial_block_count(size, (*m).page_size);
        (*m).minimum = -1;
        (*m).negative = 0;
        (*m).infile = (*m).maximum;
        m
    }
}
/// # Safety
/// m is live and name is an allocated filename consumed by open.
pub unsafe extern "C-unwind" fn reovim_mf_open_file(m: *mut MemFile, name: *mut u8) -> i32 {
    // SAFETY: Caller guarantees `m` is live and `name` is a valid allocated path consumed by open.
    unsafe {
        if reovim_mf_do_open(m, name, OPEN_FLAGS[2] | OPEN_FLAGS[3] | OPEN_FLAGS[1]) {
            (*m).dirty = 1;
            1
        } else {
            0
        }
    }
}
/// # Safety
/// m owns both maps, block allocations and filenames; no outside block borrow survives closing.
pub unsafe extern "C-unwind" fn reovim_mf_close(m: *mut MemFile, delete: bool) {
    // SAFETY: Caller guarantees `m` is null or exclusively owned and no block borrows outlive close.
    unsafe {
        if m.is_null() {
            return;
        }
        if (*m).fd >= 0 && close((*m).fd) < 0 {
            error(0);
        }
        if delete && !(*m).name.is_null() {
            os_remove((*m).name);
        }
        let count = (*m).blocks.set.hash.keys as usize;
        if count > 0 {
            let values =
                core::slice::from_raw_parts((*m).blocks.values.cast::<*mut Block>(), count);
            for &b in values {
                reovim_mf_free_block(b);
            }
        }
        while !(*m).free.is_null() {
            reovim_xfree(reovim_mf_remove_free(m).cast());
        }
        reovim_map_destroy(&raw mut (*m).blocks);
        reovim_map_destroy(&raw mut (*m).translations);
        reovim_mf_free_names(m);
        reovim_xfree(m.cast());
    }
}
/// # Safety
/// Buffer fields use the Native offsets; get_line may load blocks but leaves the buffer live.
pub unsafe extern "C-unwind" fn reovim_mf_close_file(buf: *mut c_void, getlines: bool) {
    // SAFETY: Caller guarantees `buf` is a live `buf_T` (or null) and `b_ml.ml_mfp` is owned.
    unsafe {
        let Some(b) = BufferRef::from_raw(buf).map(|r| r.as_live()) else {
            return;
        };
        let m = b.read(buf::MEMFILE).cast::<MemFile>();
        if m.is_null() || (*m).fd < 0 {
            return;
        }
        if getlines {
            for line in 1..=b.read(buf::LINES) {
                ml_get_buf(buf, line);
            }
        }
        if close((*m).fd) < 0 {
            error(0);
        }
        (*m).fd = -1;
        if !(*m).name.is_null() {
            os_remove((*m).name);
            reovim_mf_free_names(m);
        }
    }
}
/// # Safety
/// m is live; size is the validated recovered page size.
pub unsafe extern "C" fn reovim_mf_page_size(m: *mut MemFile, size: u32) {
    // SAFETY: Caller guarantees `m` is live and uniquely accessible.
    unsafe {
        (*m).page_size = size;
    }
}
/// # Safety
/// m owns the free list; page multiplication satisfies the Native allocation bounds.
pub unsafe extern "C" fn reovim_mf_new(m: *mut MemFile, negative: bool, pages: u32) -> *mut Block {
    // SAFETY: Caller guarantees `m` is live and `pages * page_size` fits the allocation bounds.
    unsafe {
        let free = (*m).free;
        let byte_len = block_byte_len_checked(pages, (*m).page_size) as usize;
        let b;
        if !negative && !free.is_null() && (*free).pages >= pages {
            if (*free).pages > pages {
                b = reovim_mf_alloc_block(m, pages);
                (*b).number = (*free).number;
                (*free).number += i64::from(pages);
                (*free).pages -= pages;
            } else {
                let data = reovim_xmalloc(byte_len);
                b = reovim_mf_remove_free(m);
                (*b).data = data;
            }
        } else {
            b = reovim_mf_alloc_block(m, pages);
            if negative {
                (*b).number = (*m).minimum;
                (*m).minimum -= 1;
                (*m).negative += 1;
            } else {
                (*b).number = (*m).maximum;
                (*m).maximum += i64::from(pages);
            }
        }
        (*b).flags = LOCKED | DIRTY;
        (*m).dirty = 1;
        (*b).pages = pages;
        insert(&raw mut (*m).blocks, (*b).number, b);
        core::slice::from_raw_parts_mut((*b).data.cast::<u8>(), byte_len).fill(0);
        b
    }
}
/// # Safety
/// nr is a translated block number and the requested page count matches its disk block.
pub unsafe extern "C-unwind" fn reovim_mf_get(m: *mut MemFile, nr: i64, pages: u32) -> *mut Block {
    // SAFETY: Caller guarantees `m` is live and `pages` matches the on-disk block size.
    unsafe {
        if !block_is_in_range(nr, (*m).minimum, (*m).maximum) {
            return ptr::null_mut();
        }
        let mut b = lookup(&raw mut (*m).blocks, nr);
        if b.is_null() {
            if !block_is_on_disk(nr, (*m).infile) {
                return ptr::null_mut();
            }
            if pages > 0 {
                b = reovim_mf_alloc_block(m, pages);
            }
            if b.is_null() {
                return b;
            }
            (*b).number = nr;
            (*b).flags = 0;
            (*b).pages = pages;
            if reovim_mf_read(m, b) == 0 {
                reovim_mf_free_block(b);
                return ptr::null_mut();
            }
            insert(&raw mut (*m).blocks, nr, b);
        }
        (*b).flags |= LOCKED;
        b
    }
}
/// # Safety
/// b belongs to m and is normally locked; callbacks preserve Native error behavior.
pub unsafe extern "C-unwind" fn reovim_mf_put(
    m: *mut MemFile,
    b: *mut Block,
    dirty: bool,
    infile: bool,
) {
    // SAFETY: Caller guarantees `m` and `b` are live and `b` belongs to `m`.
    unsafe {
        let (flags, mf_dirty, was_unlocked) = put_block_state((*b).flags, dirty, (*m).dirty);
        if was_unlocked {
            error(1);
        }
        (*b).flags = flags;
        (*m).dirty = mf_dirty;
        if infile {
            reovim_mf_translate_add(m, b);
        }
    }
}
/// # Safety
/// b's data is owned and no longer borrowed; the header becomes a free-list node or is freed.
pub unsafe extern "C" fn reovim_mf_free(m: *mut MemFile, b: *mut Block) {
    // SAFETY: Caller guarantees `m` and `b` are live and `b` is no longer borrowed.
    unsafe {
        reovim_xfree((*b).data);
        remove(&raw mut (*m).blocks, (*b).number);
        if (*b).number < 0 {
            reovim_xfree(b.cast());
            (*m).negative -= 1;
        } else {
            (&mut *m).insert_free(&mut *b);
        }
    }
}
/// Frees every block but the header. A `LargeFileStore` writes the text blocks of the swap file
/// itself, so no block of the memline may be written over them.
///
/// # Safety
/// m is live and none of its blocks is locked.
pub(crate) unsafe fn free_text_blocks(m: *mut MemFile) {
    // SAFETY: Caller guarantees `m` is live and its map values are live unlocked blocks.
    unsafe {
        for number in 1..(*m).maximum {
            let b = lookup(&raw mut (*m).blocks, number);
            if !b.is_null() {
                reovim_mf_free(m, b);
            }
        }
        (*m).dirty = 1.max((*m).dirty);
    }
}
/// Reports a swap file write that failed, once until a write succeeds.
pub fn report_write_result(ok: bool) {
    if !ok && !reovim_base::editor_globals::did_swapwrite_msg() {
        error(5);
    }
    reovim_base::editor_globals::set_did_swapwrite_msg(!ok);
}
/// # Safety
/// m is live; input polling follows Native recursion and interrupt contracts.
pub unsafe extern "C-unwind" fn reovim_mf_sync(m: *mut MemFile, flags: i32) -> i32 {
    // SAFETY: Caller guarantees `m` is live and its active block map holds valid `Block` pointers.
    unsafe {
        let saved = reovim_base::editor_globals::got_int();
        if (*m).fd < 0 {
            (*m).dirty = 0;
            return 0;
        }
        reovim_base::editor_globals::set_got_int(false);
        let mut status = 1;
        let mut b: *mut Block = ptr::null_mut();
        let mut i = 0usize;
        while i < (*m).blocks.set.hash.keys as usize {
            let values = core::slice::from_raw_parts(
                (*m).blocks.values.cast::<*mut Block>(),
                (*m).blocks.set.hash.keys as usize,
            );
            b = values[i];
            i += 1;
            if should_sync_block((*b).number, (*b).flags, flags, status, (*m).infile) {
                if reovim_mf_write(m, b) == 0 {
                    if status == 0 {
                        break;
                    }
                    status = 0;
                }
                if flags & 2 != 0 {
                    if os_char_avail() {
                        break;
                    }
                } else if *recursive() == 0 {
                    os_breakcheck();
                }
                if reovim_base::editor_globals::got_int() {
                    break;
                }
            }
        }
        // Native's iteration retains the last value; only an empty list leaves b NULL.
        if b.is_null() || status == 0 {
            (*m).dirty = 0;
        }
        if flags & 4 != 0
            && (if flags & MFS_BARRIER != 0 {
                barrier_fsync((*m).fd)
            } else {
                os_fsync((*m).fd)
            }) != 0
        {
            status = 0;
        }
        reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | saved);
        status
    }
}
/// # Safety
/// m's active map slots contain live block pointers.
pub unsafe extern "C" fn reovim_mf_set_dirty(m: *mut MemFile) {
    // SAFETY: Caller guarantees `m` is live and all active map slots contain live block pointers.
    unsafe {
        let count = (*m).blocks.set.hash.keys as usize;
        if count > 0 {
            let values =
                core::slice::from_raw_parts((*m).blocks.values.cast::<*mut Block>(), count);
            for &b in values {
                if (*b).number > 0 {
                    (*b).flags |= DIRTY;
                }
            }
        }
        (*m).dirty = 1;
    }
}
/// # Safety
/// Native buffer traversal and swap opening obey the same OOM/reentry restrictions as mf_release_all.
pub unsafe extern "C-unwind" fn reovim_mf_release_all() -> bool {
    // SAFETY: Main-thread buffer list and each buffer's memfile/block map are live across release.
    unsafe {
        let mut released = false;
        for buf in BufferIter::from_raw(*first_buffer()) {
            let m = buf.read(buf::MEMFILE).cast::<MemFile>();
            if !m.is_null() {
                if (*m).fd < 0 && buf.read(buf::MAY_SWAP) {
                    ml_open_file(buf.as_ptr());
                }
                if (*m).fd >= 0 {
                    let mut i = 0usize;
                    while i < (*m).blocks.set.hash.size as usize {
                        let count = (*m).blocks.set.hash.size as usize;
                        let values = core::slice::from_raw_parts(
                            (*m).blocks.values.cast::<*mut Block>(),
                            count,
                        );
                        let b = values[i];
                        if (*b).flags & LOCKED == 0
                            && ((*b).flags & DIRTY == 0 || reovim_mf_write(m, b) != 0)
                        {
                            remove(&raw mut (*m).blocks, (*b).number);
                            reovim_mf_free_block(b);
                            released = true;
                        } else {
                            i += 1;
                        }
                    }
                }
            }
        }
        released
    }
}
/// Allocates a block header and `pages * page_size` byte data buffer.
fn reovim_mf_alloc_block(m: *const MemFile, pages: u32) -> *mut Block {
    // SAFETY: Caller guarantees `m` is live and `pages * page_size` satisfies allocation bounds.
    unsafe {
        let b = reovim_xmalloc(mem::size_of::<Block>()).cast::<Block>();
        (*b).data = reovim_xmalloc((*m).page_size as usize * pages as usize);
        (*b).pages = pages;
        b
    }
}
/// Frees a block header and its owned data allocation.
fn reovim_mf_free_block(b: *mut Block) {
    // SAFETY: Caller guarantees `b` and `(*b).data` are uniquely owned and released once.
    unsafe {
        reovim_xfree((*b).data);
        reovim_xfree(b.cast());
    }
}
/// Pops the head block header from `m`'s nonempty free list.
fn reovim_mf_remove_free(m: *mut MemFile) -> *mut Block {
    // SAFETY: Caller guarantees `m` is live and its free list is nonempty.
    unsafe {
        let b = (*m).free;
        (*m).free = (*b).data.cast();
        b
    }
}
/// # Safety
/// b's writable data allocation holds pages times the page size.
pub unsafe extern "C-unwind" fn reovim_mf_read(m: *const MemFile, b: *mut Block) -> i32 {
    // SAFETY: Caller guarantees `m` and `b` are live and `(*b).data` holds `pages * page_size` bytes.
    unsafe {
        if (*m).fd < 0 {
            return 0;
        }
        let page = (*m).page_size;
        let offset = block_byte_offset((*b).number, page);
        if lseek((*m).fd, offset, 0) != offset {
            error(2);
            return 0;
        }
        let size = block_byte_len_checked((*b).pages, page);
        if crate::filesystem_descriptors::reovim_fileio_read_eintr(
            (*m).fd,
            (*b).data.cast(),
            size as usize,
            crate::filesystem_buffered::errno_ptr(),
            4, // EINTR
        ) as u32
            != size
        {
            error(3);
            return 0;
        }
        1
    }
}
/// # Safety
/// m and b are live; each write retry retains Native error, reopen and padding-block order.
pub unsafe extern "C-unwind" fn reovim_mf_write(m: *mut MemFile, b: *mut Block) -> i32 {
    // SAFETY: Caller guarantees `m` and `b` are live and `(*b).data` holds `pages * page_size` bytes.
    unsafe {
        if (*m).fd < 0 && !(*m).reopen {
            return 0;
        }
        if (*b).number < 0 && reovim_mf_translate_add(m, b) == 0 {
            return 0;
        }
        let page = (*m).page_size;
        loop {
            let (nr, is_gap_fill) = next_write_block_nr((*b).number, (*m).infile);
            let other = if is_gap_fill {
                lookup(&raw mut (*m).blocks, nr)
            } else {
                b
            };
            let offset = block_byte_offset(nr, page);
            let pages = if other.is_null() { 1 } else { (*other).pages };
            let size = page.wrapping_mul(pages);
            for attempt in 1..=2 {
                if (*m).fd >= 0 {
                    if lseek((*m).fd, offset, 0) != offset {
                        error(4);
                        return 0;
                    }
                    let data = if other.is_null() {
                        (*b).data
                    } else {
                        (*other).data
                    };
                    if crate::filesystem_descriptors::reovim_fileio_write_eintr(
                        (*m).fd,
                        data.cast(),
                        size as usize,
                        crate::filesystem_buffered::errno_ptr(),
                        4, // EINTR
                    ) as u32
                        == size
                    {
                        break;
                    }
                }
                if attempt == 1 {
                    if (*m).fd >= 0 {
                        close((*m).fd);
                    }
                    (*m).fd = os_open((*m).name, (*m).open_flags, 0o600);
                    (*m).reopen = (*m).fd < 0;
                }
                if attempt == 2 || (*m).fd < 0 {
                    if !reovim_base::editor_globals::did_swapwrite_msg() {
                        error(5);
                    }
                    reovim_base::editor_globals::set_did_swapwrite_msg(true);
                    return 0;
                }
            }
            reovim_base::editor_globals::set_did_swapwrite_msg(false);
            if !other.is_null() {
                (*other).flags &= !DIRTY;
            }
            (*m).infile = advance_infile(nr, pages, (*m).infile);
            if nr == (*b).number {
                break;
            }
        }
        1
    }
}
/// Assigns a positive swap block number to a negative-numbered block `b`.
fn reovim_mf_translate_add(m: *mut MemFile, b: *mut Block) -> i32 {
    // SAFETY: Caller guarantees `m` is live and `b` belongs to `m`'s block map.
    unsafe {
        if (*b).number >= 0 {
            return 1;
        }
        let free = (*m).free;
        let pages = (*b).pages;
        let number;
        if !free.is_null() && (*free).pages >= pages {
            number = (*free).number;
            if (*free).pages > pages {
                (*free).number += i64::from(pages);
                (*free).pages -= pages;
            } else {
                reovim_xfree(reovim_mf_remove_free(m).cast());
            }
        } else {
            number = (*m).maximum;
            (*m).maximum += i64::from(pages);
        }
        let old = (*b).number;
        remove(&raw mut (*m).blocks, old);
        (*b).number = number;
        insert(&raw mut (*m).blocks, number, b);
        let initial = 0i64;
        reovim_map_put_ref(
            &raw mut (*m).translations,
            (&raw const old).cast(),
            8,
            1,
            8,
            (&raw const initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<i64>()
        .write(number);
        1
    }
}
/// # Safety
/// m owns a translation map; deleting a found entry decrements negative count exactly once.
pub unsafe extern "C" fn reovim_mf_translate_delete(m: *mut MemFile, mut old: i64) -> i64 {
    // SAFETY: Caller guarantees `m` is live and owns its `translations` map.
    unsafe {
        let map = &raw mut (*m).translations;
        let index = reovim_mh_get(&raw mut (*map).set, (&raw const old).cast(), 8, 1);
        if index == u32::MAX {
            return old;
        }
        (*m).negative -= 1;
        let values =
            core::slice::from_raw_parts((*map).values.cast::<i64>(), (*map).set.hash.keys as usize);
        let number = values[index as usize];
        let mut result = 0i64;
        reovim_map_del(
            map,
            (&raw mut old).cast(),
            8,
            1,
            8,
            (&raw mut result).cast(),
            ptr::null_mut(),
        );
        number
    }
}
/// # Safety
/// m owns both filename allocations; they may be NULL.
pub unsafe extern "C" fn reovim_mf_free_names(m: *mut MemFile) {
    // SAFETY: Caller guarantees `m` is live and owns `name` and `fullname` (or they are null).
    unsafe {
        reovim_xfree((*m).name.cast());
        (*m).name = ptr::null_mut();
        reovim_xfree((*m).fullname.cast());
        (*m).fullname = ptr::null_mut();
    }
}
/// # Safety
/// name ownership transfers to m; Native full-name allocation follows original ordering.
pub unsafe extern "C" fn reovim_mf_set_names(m: *mut MemFile, name: *mut u8) {
    // SAFETY: Caller guarantees `m` is live and transfers ownership of `name`.
    unsafe {
        (*m).name = name;
        (*m).fullname = FullName_save(name, false);
    }
}
/// # Safety
/// m may be NULL; its allocated full filename becomes the simple filename.
pub unsafe extern "C" fn reovim_mf_fullname(m: *mut MemFile) {
    // SAFETY: Caller guarantees `m` is null or live and owns `name` and `fullname`.
    unsafe {
        if m.is_null() || (*m).name.is_null() || (*m).fullname.is_null() {
            return;
        }
        reovim_xfree((*m).name.cast());
        (*m).name = (*m).fullname;
        (*m).fullname = ptr::null_mut();
    }
}
/// # Safety
/// m is a live memfile.
pub unsafe extern "C" fn reovim_mf_need_translation(m: *const MemFile) -> bool {
    // SAFETY: Caller guarantees `m` is a live `MemFile`.
    unsafe { !(*m).name.is_null() && (*m).negative > 0 }
}
/// # Safety
/// name is allocated and consumed even on failure; flags use Native platform values.
pub unsafe extern "C-unwind" fn reovim_mf_do_open(
    m: *mut MemFile,
    name: *mut u8,
    mut flags: i32,
) -> bool {
    // SAFETY: Caller guarantees `m` is live and transfers ownership of `name`.
    unsafe {
        reovim_mf_set_names(m, name);
        assert!(!(*m).name.is_null());
        if flags & OPEN_FLAGS[3] != 0 && link_exists((*m).name) {
            (*m).fd = -1;
            error(6);
        } else {
            flags |= OPEN_FLAGS[4];
            (*m).open_flags = flags;
            (*m).fd = os_open((*m).name, flags, 0o600);
        }
        if (*m).fd < 0 {
            reovim_mf_free_names(m);
            return false;
        }
        let _ = crate::filesystem_descriptors::os_set_cloexec((*m).fd);
        true
    }
}

// The retired memfile.c: its host table and C entry points now live here.
// `REOVIM_RUST_CORE` has no libintl (`_()` is the identity), so messages are the C literals.
use crate::ffi::libc_ext::{close, lseek};
use crate::filesystem_descriptors::reovim_os_open as os_open;
use crate::upcalls::{
    reovim_upcall_l2_mf_block_size as block_size,
    reovim_upcall_l2_mf_full_name_save as FullName_save, reovim_upcall_l2_mf_os_fsync as os_fsync,
    reovim_upcall_l2_path_link_exists as link_exists, reovim_upcall_l2s_ml_get_buf as ml_get_buf,
    reovim_upcall_l2s_storage_open_file as ml_open_file, reovim_upcall_l3_os_remove as os_remove,
    reovim_upcall_l5i_os_breakcheck as os_breakcheck,
    reovim_upcall_l5i_os_char_avail as os_char_avail,
};

fn error(kind: i32) {
    let emit_err = |msg: &[u8]| {
        // SAFETY: `msg` is a valid readable byte slice for the duration of the upcall.
        unsafe {
            reovim_base::upcalls::reovim_upcall_l0_semsg_bytes(msg.as_ptr(), msg.len());
        }
    };
    let perror = |prefix: &str| {
        // Rust appends " (os error N)" to the system's text.
        let os_err = std::io::Error::last_os_error().to_string();
        let reason = os_err.split(" (os error ").next().unwrap_or_default();
        let text = format!("{prefix}: {reason}");
        emit_err(text.as_bytes());
    };
    match kind {
        0 => emit_err(b"E72: Close error on swap file"),
        1 => {
            let msg = b"E293: Block was not locked";
            // SAFETY: Static byte slice passed to `siemsg_bytes` upcall.
            unsafe {
                reovim_base::upcalls::reovim_upcall_l0_siemsg_bytes(msg.as_ptr(), msg.len());
            }
        }
        2 => perror("E294: Seek error in swap file read"),
        3 => perror("E295: Read error in swap file"),
        4 => perror("E296: Seek error in swap file write"),
        5 => emit_err(b"E297: Write error in swap file"),
        6 => emit_err(b"E300: Swap file already exists (symlink attack?)"),
        _ => {}
    }
}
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
/// Every value equals the retired C initializer (checked by `tests/storage_retired_memfile_updates_verify.py`).
macro_rules! native {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $inner:ident($($call:expr),*);)*) => {$(
        /// # Safety
        /// Same contract as the retired memfile.c entry point of this name.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            // SAFETY: Caller upholds the C ABI contract of the retired `memfile.c` entry point.
            unsafe { $inner($($call),*) }
        }
    )*};
}
native! {
    fn mf_open(name: *mut u8, flags: i32) -> *mut MemFile = reovim_mf_open(name, flags);
    fn mf_open_file(m: *mut MemFile, name: *mut u8) -> i32 = reovim_mf_open_file(m, name);
    fn mf_close(m: *mut MemFile, delete: bool) = reovim_mf_close(m, delete);
    fn mf_close_file(buf: *mut c_void, getlines: bool) = reovim_mf_close_file(buf, getlines);
    fn mf_new_page_size(m: *mut MemFile, size: u32) = reovim_mf_page_size(m, size);
    fn mf_new(m: *mut MemFile, negative: bool, pages: u32) -> *mut Block = reovim_mf_new(m, negative, pages);
    fn mf_get(m: *mut MemFile, nr: i64, pages: u32) -> *mut Block = reovim_mf_get(m, nr, pages);
    fn mf_put(m: *mut MemFile, b: *mut Block, dirty: bool, infile: bool) = reovim_mf_put(m, b, dirty, infile);
    fn mf_free(m: *mut MemFile, b: *mut Block) = reovim_mf_free(m, b);
    fn mf_sync(m: *mut MemFile, flags: i32) -> i32 = reovim_mf_sync(m, flags);
    fn mf_set_dirty(m: *mut MemFile) = reovim_mf_set_dirty(m);
    fn mf_release_all() -> bool = reovim_mf_release_all();
    fn mf_trans_del(m: *mut MemFile, old: i64) -> i64 = reovim_mf_translate_delete(m, old);
    fn mf_free_fnames(m: *mut MemFile) = reovim_mf_free_names(m);
    fn mf_set_fnames(m: *mut MemFile, name: *mut u8) = reovim_mf_set_names(m, name);
    fn mf_fullname(m: *mut MemFile) = reovim_mf_fullname(m);
    fn mf_need_trans(m: *const MemFile) -> bool = reovim_mf_need_translation(m);
}

#[cfg(test)]
mod tests {
    use super::*;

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

        assert_eq!(put_block_state(LOCKED, true, 0), (DIRTY, 1, false));
        assert_eq!(put_block_state(LOCKED, true, 2), (DIRTY, 2, false));
        assert_eq!(put_block_state(0, false, 0), (0, 0, true));

        assert!(should_sync_block(1, DIRTY, 0, 1, 5));
        assert!(!should_sync_block(-1, DIRTY, 0, 1, 5));
        assert!(should_sync_block(-1, DIRTY, 1, 1, 5));
        assert!(!should_sync_block(1, DIRTY, 8, 1, 5));
        assert!(should_sync_block(0, DIRTY, 8, 1, 5));
        assert!(!should_sync_block(5, DIRTY, 0, 0, 5));

        assert_eq!(next_write_block_nr(5, 3), (3, true));
        assert_eq!(next_write_block_nr(2, 3), (2, false));
        assert_eq!(advance_infile(3, 2, 3), 5);
        assert_eq!(advance_infile(1, 1, 5), 5);
    }
}
