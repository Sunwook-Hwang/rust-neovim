//! Swap block ownership, free-list reuse, disk retry and number translation.
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    maps::{
        Map, reovim_map_del, reovim_map_destroy, reovim_map_get, reovim_map_put_ref, reovim_mh_get,
    },
};
use core::{ffi::c_void, mem, ptr};
const DIRTY: u32 = 1;
const LOCKED: u32 = 2;
/// With `4` (fsync): order the swap writes before later writes instead of flushing the device
/// (`RS-180`). `:w` uses it because the target file's own full fsync follows and makes both durable.
pub const MFS_BARRIER: i32 = 0x20;

/// Orders `fd`'s writes before any later write without a full device flush (APFS
/// `F_BARRIERFSYNC`). Falls back to `os_fsync` where the barrier is missing or refused.
unsafe fn barrier_fsync(fd: i32) -> i32 {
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
const MEMFILE_HOST_BUFFER_LINES: usize = 8;
const MEMFILE_HOST_BUFFER_MAY_SWAP: usize = 11168;
/// `offsetof(buf_T, b_next)`.
pub const BUFFER_NEXT: usize = 120;
/// `offsetof(buf_T, b_ml.ml_mfp)`.
pub const BUFFER_MEMFILE: usize = 16;
#[inline(always)]
pub fn interrupt() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}
#[inline(always)]
pub fn write_error() -> *mut bool {
    (&raw mut crate::startup::globals_retired::did_swapwrite_msg).cast()
}
#[inline(always)]
pub fn recursive() -> *const i32 {
    (&raw const crate::startup::globals_retired::main_loop)
        .cast::<u8>()
        .wrapping_add(1920)
        .cast()
}
#[inline(always)]
pub fn first_buffer() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::firstbuf).cast()
}
#[inline(always)]
pub const fn flags() -> [i32; 5] {
    OPEN_FLAGS
}

unsafe fn field<T>(base: *mut c_void, offset: usize) -> *mut T {
    unsafe { base.cast::<u8>().add(offset).cast() }
}
pub unsafe fn lookup(m: *mut Map, key: i64) -> *mut Block {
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
unsafe fn insert(m: *mut Map, key: i64, b: *mut Block) {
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
unsafe fn remove(m: *mut Map, mut key: i64) {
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
/// # Safety
/// Native supplies live storage, allocator and filesystem services; fname ownership is consumed.
pub unsafe extern "C-unwind" fn reovim_mf_open(name: *mut u8, flags: i32) -> *mut MemFile {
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
        (*m).page_size = 4096;
        if (*m).fd >= 0 {
            let size = block_size((*m).fd);
            if (1048..=50000).contains(&size) {
                (*m).page_size = size as u32;
            }
        }
        let size = if (*m).fd < 0 || flags & (OPEN_FLAGS[0] | OPEN_FLAGS[1]) != 0 {
            0
        } else {
            lseek((*m).fd, 0, 2)
        };
        if size <= 0 {
            (*m).maximum = 0;
        } else {
            assert!(size <= i64::MAX - i64::from((*m).page_size - 1));
            (*m).maximum = (size + i64::from((*m).page_size) - 1) / i64::from((*m).page_size);
        }
        (*m).minimum = -1;
        (*m).negative = 0;
        (*m).infile = (*m).maximum;
        m
    }
}
/// # Safety
/// m is live and name is an allocated filename consumed by open.
pub unsafe extern "C-unwind" fn reovim_mf_open_file(m: *mut MemFile, name: *mut u8) -> i32 {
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
        let mut i = 0;
        while i < (*m).blocks.set.hash.keys {
            let b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
            reovim_mf_free_block(b);
            i += 1;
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
    unsafe {
        let m = *field::<*mut MemFile>(buf, BUFFER_MEMFILE);
        if m.is_null() || (*m).fd < 0 {
            return;
        }
        if getlines {
            let mut line = 1;
            while line <= *field::<i32>(buf, MEMFILE_HOST_BUFFER_LINES) {
                ml_get_buf(buf, line);
                line += 1;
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
    unsafe {
        (*m).page_size = size;
    }
}
/// # Safety
/// m owns the free list; page multiplication satisfies the Native allocation bounds.
pub unsafe extern "C" fn reovim_mf_new(m: *mut MemFile, negative: bool, pages: u32) -> *mut Block {
    unsafe {
        let free = (*m).free;
        let b;
        if !negative && !free.is_null() && (*free).pages >= pages {
            if (*free).pages > pages {
                b = reovim_mf_alloc_block(m, pages);
                (*b).number = (*free).number;
                (*free).number += i64::from(pages);
                (*free).pages -= pages;
            } else {
                let data = reovim_xmalloc((*m).page_size as usize * pages as usize);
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
        (*b).data
            .cast::<u8>()
            .write_bytes(0, (*m).page_size as usize * pages as usize);
        b
    }
}
/// # Safety
/// nr is a translated block number and the requested page count matches its disk block.
pub unsafe extern "C-unwind" fn reovim_mf_get(m: *mut MemFile, nr: i64, pages: u32) -> *mut Block {
    unsafe {
        if nr >= (*m).maximum || nr <= (*m).minimum {
            return ptr::null_mut();
        }
        let mut b = lookup(&raw mut (*m).blocks, nr);
        if b.is_null() {
            if nr < 0 || nr >= (*m).infile {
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
    unsafe {
        let mut flags = (*b).flags;
        if flags & LOCKED == 0 {
            error(1);
        }
        flags &= !LOCKED;
        if dirty {
            flags |= DIRTY;
            if (*m).dirty != 2 {
                (*m).dirty = 1;
            }
        }
        (*b).flags = flags;
        if infile {
            reovim_mf_translate_add(m, b);
        }
    }
}
/// # Safety
/// b's data is owned and no longer borrowed; the header becomes a free-list node or is freed.
pub unsafe extern "C" fn reovim_mf_free(m: *mut MemFile, b: *mut Block) {
    unsafe {
        reovim_xfree((*b).data);
        remove(&raw mut (*m).blocks, (*b).number);
        if (*b).number < 0 {
            reovim_xfree(b.cast());
            (*m).negative -= 1;
        } else {
            reovim_mf_insert_free(m, b);
        }
    }
}
/// # Safety
/// m is live; input polling follows Native recursion and interrupt contracts.
pub unsafe extern "C-unwind" fn reovim_mf_sync(m: *mut MemFile, flags: i32) -> i32 {
    unsafe {
        let saved = *interrupt();
        if (*m).fd < 0 {
            (*m).dirty = 0;
            return 0;
        }
        *interrupt() = false;
        let mut status = 1;
        let mut b: *mut Block = ptr::null_mut();
        let mut i = 0;
        while i < (*m).blocks.set.hash.keys {
            b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
            i += 1;
            if (flags & 1 != 0 || (*b).number >= 0)
                && (*b).flags & DIRTY != 0
                && (status == 1 || ((*b).number >= 0 && (*b).number < (*m).infile))
            {
                if flags & 8 != 0 && (*b).number != 0 {
                    continue;
                }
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
                if *interrupt() {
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
        *interrupt() |= saved;
        status
    }
}
/// # Safety
/// m's active map slots contain live block pointers.
pub unsafe extern "C" fn reovim_mf_set_dirty(m: *mut MemFile) {
    unsafe {
        let mut i = 0;
        while i < (*m).blocks.set.hash.keys {
            let b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
            if (*b).number > 0 {
                (*b).flags |= DIRTY;
            }
            i += 1;
        }
        (*m).dirty = 1;
    }
}
/// # Safety
/// Native buffer traversal and swap opening obey the same OOM/reentry restrictions as mf_release_all.
pub unsafe extern "C-unwind" fn reovim_mf_release_all() -> bool {
    unsafe {
        let mut released = false;
        let mut buf = *first_buffer();
        while !buf.is_null() {
            let m = *field::<*mut MemFile>(buf, BUFFER_MEMFILE);
            if !m.is_null() {
                if (*m).fd < 0 && *field::<bool>(buf, MEMFILE_HOST_BUFFER_MAY_SWAP) {
                    ml_open_file(buf);
                }
                if (*m).fd >= 0 {
                    let mut i = 0;
                    while i < (*m).blocks.set.hash.size as i32 {
                        let b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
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
            buf = *field::<*mut c_void>(buf, BUFFER_NEXT);
        }
        released
    }
}
/// # Safety
/// pages and page size satisfy Native allocation bounds; inactive header fields stay uninitialized.
pub unsafe extern "C" fn reovim_mf_alloc_block(m: *const MemFile, pages: u32) -> *mut Block {
    unsafe {
        let b = reovim_xmalloc(mem::size_of::<Block>()).cast::<Block>();
        (*b).data = reovim_xmalloc((*m).page_size as usize * pages as usize);
        (*b).pages = pages;
        b
    }
}
/// # Safety
/// b owns its data allocation and both allocations are released exactly once.
pub unsafe extern "C" fn reovim_mf_free_block(b: *mut Block) {
    unsafe {
        reovim_xfree((*b).data);
        reovim_xfree(b.cast());
    }
}
/// # Safety
/// b is an unowned free header, and m's free list contains headers without data allocations.
pub unsafe extern "C" fn reovim_mf_insert_free(m: *mut MemFile, b: *mut Block) {
    unsafe {
        (*b).data = (*m).free.cast();
        (*m).free = b;
    }
}
/// # Safety
/// m's free list is nonempty.
pub unsafe extern "C" fn reovim_mf_remove_free(m: *mut MemFile) -> *mut Block {
    unsafe {
        let b = (*m).free;
        (*m).free = (*b).data.cast();
        b
    }
}
/// # Safety
/// b's writable data allocation holds pages times the page size.
pub unsafe extern "C-unwind" fn reovim_mf_read(m: *const MemFile, b: *mut Block) -> i32 {
    unsafe {
        if (*m).fd < 0 {
            return 0;
        }
        let page = (*m).page_size;
        let offset = (*b).number.wrapping_mul(i64::from(page));
        if lseek((*m).fd, offset, 0) != offset {
            error(2);
            return 0;
        }
        assert!(page > 0 && (*b).pages <= u32::MAX / page);
        let size = page * (*b).pages;
        if read_eintr((*m).fd, (*b).data, size as usize) as u32 != size {
            error(3);
            return 0;
        }
        1
    }
}
/// # Safety
/// m and b are live; each write retry retains Native error, reopen and padding-block order.
pub unsafe extern "C-unwind" fn reovim_mf_write(m: *mut MemFile, b: *mut Block) -> i32 {
    unsafe {
        if (*m).fd < 0 && !(*m).reopen {
            return 0;
        }
        if (*b).number < 0 && reovim_mf_translate_add(m, b) == 0 {
            return 0;
        }
        let page = (*m).page_size;
        loop {
            let mut nr = (*b).number;
            let other = if nr > (*m).infile {
                nr = (*m).infile;
                lookup(&raw mut (*m).blocks, nr)
            } else {
                b
            };
            let offset = nr.wrapping_mul(i64::from(page));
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
                    if write_eintr((*m).fd, data, size as usize) as u32 == size {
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
                    if !*write_error() {
                        error(5);
                    }
                    *write_error() = true;
                    return 0;
                }
            }
            *write_error() = false;
            if !other.is_null() {
                (*other).flags &= !DIRTY;
            }
            if nr + i64::from(pages) > (*m).infile {
                (*m).infile = nr + i64::from(pages);
            }
            if nr == (*b).number {
                break;
            }
        }
        1
    }
}
/// # Safety
/// b belongs to m's map; free-list allocation and key translation preserve pointer identity.
pub unsafe extern "C" fn reovim_mf_translate_add(m: *mut MemFile, b: *mut Block) -> i32 {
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
    unsafe {
        let map = &raw mut (*m).translations;
        let index = reovim_mh_get(&raw mut (*map).set, (&raw const old).cast(), 8, 1);
        if index == u32::MAX {
            return old;
        }
        (*m).negative -= 1;
        let number = *(*map).values.cast::<i64>().add(index as usize);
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
    unsafe {
        (*m).name = name;
        (*m).fullname = FullName_save(name, false);
    }
}
/// # Safety
/// m may be NULL; its allocated full filename becomes the simple filename.
pub unsafe extern "C" fn reovim_mf_fullname(m: *mut MemFile) {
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
    unsafe { !(*m).name.is_null() && (*m).negative > 0 }
}
/// # Safety
/// name is allocated and consumed even on failure; flags use Native platform values.
pub unsafe extern "C-unwind" fn reovim_mf_do_open(
    m: *mut MemFile,
    name: *mut u8,
    mut flags: i32,
) -> bool {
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
        cloexec((*m).fd);
        true
    }
}

// The retired memfile.c: its host table and C entry points now live here.
// `REOVIM_RUST_CORE` has no libintl (`_()` is the identity), so messages are the C literals.
use crate::ffi::libc_ext::{close, lseek};
use crate::filesystem_descriptors::reovim_os_open as os_open;
use crate::upcalls::{
    reovim_upcall_l2_mf_block_size as block_size, reovim_upcall_l2_mf_cloexec as cloexec,
    reovim_upcall_l2_mf_error as error, reovim_upcall_l2_mf_full_name_save as FullName_save,
    reovim_upcall_l2_mf_link_exists as link_exists, reovim_upcall_l2_mf_ml_get_buf as ml_get_buf,
    reovim_upcall_l2_mf_ml_open_file as ml_open_file,
    reovim_upcall_l2_mf_os_breakcheck as os_breakcheck,
    reovim_upcall_l2_mf_os_char_avail as os_char_avail, reovim_upcall_l2_mf_os_fsync as os_fsync,
    reovim_upcall_l2_mf_os_remove as os_remove, reovim_upcall_l2_mf_read_eintr as read_eintr,
    reovim_upcall_l2_mf_write_eintr as write_eintr,
};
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
