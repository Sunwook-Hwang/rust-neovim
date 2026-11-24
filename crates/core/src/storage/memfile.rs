//! Swap block ownership, free-list reuse, disk retry and number translation.
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc},
    garray::ArrayHost,
    maps::{
        Map, reovim_map_del, reovim_map_destroy, reovim_map_get, reovim_map_put_ref, reovim_mh_get,
    },
};
use core::{ffi::c_void, mem, ptr};
const DIRTY: u32 = 1;
const LOCKED: u32 = 2;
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
#[repr(C)]
pub struct Host {
    pub arrays: *const ArrayHost,
    pub allocation: *const AllocationHost,
    pub interrupt: *mut bool,
    pub write_error: *mut bool,
    pub recursive: *const i32,
    pub first_buffer: *mut *mut c_void,
    pub buffer_next: usize,
    pub buffer_memfile: usize,
    pub buffer_lines: usize,
    pub buffer_may_swap: usize,
    pub flags: [i32; 5],
    pub block_size: unsafe extern "C" fn(i32) -> u64,
    pub seek: unsafe extern "C" fn(i32, i64, i32) -> i64,
    pub read: unsafe extern "C" fn(i32, *mut c_void, usize) -> isize,
    pub write: unsafe extern "C" fn(i32, *mut c_void, usize) -> isize,
    pub close: unsafe extern "C" fn(i32) -> i32,
    pub remove: unsafe extern "C" fn(*const u8) -> i32,
    pub open: unsafe extern "C" fn(*const u8, i32, i32) -> i32,
    pub cloexec: unsafe extern "C" fn(i32),
    pub link_exists: unsafe extern "C" fn(*const u8) -> bool,
    pub full_name: unsafe extern "C" fn(*const u8, bool) -> *mut u8,
    pub error: unsafe extern "C-unwind" fn(i32),
    pub char_available: unsafe extern "C" fn() -> bool,
    pub breakcheck: unsafe extern "C" fn(),
    pub fsync: unsafe extern "C" fn(i32) -> i32,
    pub get_line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    pub open_swap: unsafe extern "C-unwind" fn(*mut c_void),
}
unsafe fn field<T>(base: *mut c_void, offset: usize) -> *mut T {
    unsafe { base.cast::<u8>().add(offset).cast() }
}
pub(super) unsafe fn lookup(m: *mut Map, key: i64, h: &Host) -> *mut Block {
    unsafe {
        let empty: *mut Block = ptr::null_mut();
        *reovim_map_get(
            m,
            (&raw const key).cast(),
            8,
            1,
            mem::size_of::<*mut Block>(),
            (&raw const empty).cast(),
            h.arrays,
        )
        .cast::<*mut Block>()
    }
}
unsafe fn insert(m: *mut Map, key: i64, b: *mut Block, h: &Host) {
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
            h.arrays,
        )
        .cast::<*mut Block>()
        .write(b);
    }
}
unsafe fn remove(m: *mut Map, mut key: i64, h: &Host) {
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
            h.arrays,
        );
    }
}
/// # Safety
/// Native supplies live storage, allocator and filesystem services; fname ownership is consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_open(
    name: *mut u8,
    flags: i32,
    host: *const Host,
) -> *mut MemFile {
    unsafe {
        let h = &*host;
        let m = reovim_xmalloc(mem::size_of::<MemFile>(), h.allocation).cast::<MemFile>();
        // This allocation is not zeroed. Define the retry state before it can be read.
        (*m).reopen = false;
        (*m).open_flags = 0;
        if name.is_null() {
            (*m).name = ptr::null_mut();
            (*m).fullname = ptr::null_mut();
            (*m).fd = -1;
        } else if !reovim_mf_do_open(m, name, flags, h) {
            reovim_xfree(m.cast(), h.allocation);
            return ptr::null_mut();
        }
        (*m).free = ptr::null_mut();
        (*m).dirty = 0;
        ptr::write_bytes(&raw mut (*m).blocks, 0, 1);
        ptr::write_bytes(&raw mut (*m).translations, 0, 1);
        (*m).page_size = 4096;
        if (*m).fd >= 0 {
            let size = (h.block_size)((*m).fd);
            if (1048..=50000).contains(&size) {
                (*m).page_size = size as u32;
            }
        }
        let size = if (*m).fd < 0 || flags & (h.flags[0] | h.flags[1]) != 0 {
            0
        } else {
            (h.seek)((*m).fd, 0, 2)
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_open_file(
    m: *mut MemFile,
    name: *mut u8,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        if reovim_mf_do_open(m, name, h.flags[2] | h.flags[3] | h.flags[1], h) {
            (*m).dirty = 1;
            1
        } else {
            0
        }
    }
}
/// # Safety
/// m owns both maps, block allocations and filenames; no outside block borrow survives closing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_close(m: *mut MemFile, delete: bool, host: *const Host) {
    unsafe {
        if m.is_null() {
            return;
        }
        let h = &*host;
        if (*m).fd >= 0 && (h.close)((*m).fd) < 0 {
            (h.error)(0);
        }
        if delete && !(*m).name.is_null() {
            (h.remove)((*m).name);
        }
        let mut i = 0;
        while i < (*m).blocks.set.hash.keys {
            let b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
            reovim_mf_free_block(b, h);
            i += 1;
        }
        while !(*m).free.is_null() {
            reovim_xfree(reovim_mf_remove_free(m).cast(), h.allocation);
        }
        reovim_map_destroy(&raw mut (*m).blocks, h.arrays);
        reovim_map_destroy(&raw mut (*m).translations, h.arrays);
        reovim_mf_free_names(m, h);
        reovim_xfree(m.cast(), h.allocation);
    }
}
/// # Safety
/// Buffer fields use the Native offsets; get_line may load blocks but leaves the buffer live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_close_file(
    buf: *mut c_void,
    getlines: bool,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let m = *field::<*mut MemFile>(buf, h.buffer_memfile);
        if m.is_null() || (*m).fd < 0 {
            return;
        }
        if getlines {
            let mut line = 1;
            while line <= *field::<i32>(buf, h.buffer_lines) {
                (h.get_line)(buf, line);
                line += 1;
            }
        }
        if (h.close)((*m).fd) < 0 {
            (h.error)(0);
        }
        (*m).fd = -1;
        if !(*m).name.is_null() {
            (h.remove)((*m).name);
            reovim_mf_free_names(m, h);
        }
    }
}
/// # Safety
/// m is live; size is the validated recovered page size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_page_size(m: *mut MemFile, size: u32) {
    unsafe {
        (*m).page_size = size;
    }
}
/// # Safety
/// m owns the free list; page multiplication satisfies the Native allocation bounds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_new(
    m: *mut MemFile,
    negative: bool,
    pages: u32,
    host: *const Host,
) -> *mut Block {
    unsafe {
        let h = &*host;
        let free = (*m).free;
        let b;
        if !negative && !free.is_null() && (*free).pages >= pages {
            if (*free).pages > pages {
                b = reovim_mf_alloc_block(m, pages, h);
                (*b).number = (*free).number;
                (*free).number += i64::from(pages);
                (*free).pages -= pages;
            } else {
                let data = reovim_xmalloc((*m).page_size as usize * pages as usize, h.allocation);
                b = reovim_mf_remove_free(m);
                (*b).data = data;
            }
        } else {
            b = reovim_mf_alloc_block(m, pages, h);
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
        insert(&raw mut (*m).blocks, (*b).number, b, h);
        (*b).data
            .cast::<u8>()
            .write_bytes(0, (*m).page_size as usize * pages as usize);
        b
    }
}
/// # Safety
/// nr is a translated block number and the requested page count matches its disk block.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_get(
    m: *mut MemFile,
    nr: i64,
    pages: u32,
    host: *const Host,
) -> *mut Block {
    unsafe {
        let h = &*host;
        if nr >= (*m).maximum || nr <= (*m).minimum {
            return ptr::null_mut();
        }
        let mut b = lookup(&raw mut (*m).blocks, nr, h);
        if b.is_null() {
            if nr < 0 || nr >= (*m).infile {
                return ptr::null_mut();
            }
            if pages > 0 {
                b = reovim_mf_alloc_block(m, pages, h);
            }
            if b.is_null() {
                return b;
            }
            (*b).number = nr;
            (*b).flags = 0;
            (*b).pages = pages;
            if reovim_mf_read(m, b, h) == 0 {
                reovim_mf_free_block(b, h);
                return ptr::null_mut();
            }
        } else {
            remove(&raw mut (*m).blocks, (*b).number, h);
        }
        (*b).flags |= LOCKED;
        insert(&raw mut (*m).blocks, (*b).number, b, h);
        b
    }
}
/// # Safety
/// b belongs to m and is normally locked; callbacks preserve Native error behavior.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_put(
    m: *mut MemFile,
    b: *mut Block,
    dirty: bool,
    infile: bool,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let mut flags = (*b).flags;
        if flags & LOCKED == 0 {
            (h.error)(1);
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
            reovim_mf_translate_add(m, b, h);
        }
    }
}
/// # Safety
/// b's data is owned and no longer borrowed; the header becomes a free-list node or is freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_free(m: *mut MemFile, b: *mut Block, host: *const Host) {
    unsafe {
        let h = &*host;
        reovim_xfree((*b).data, h.allocation);
        remove(&raw mut (*m).blocks, (*b).number, &*host);
        if (*b).number < 0 {
            reovim_xfree(b.cast(), h.allocation);
            (*m).negative -= 1;
        } else {
            reovim_mf_insert_free(m, b);
        }
    }
}
/// # Safety
/// m is live; input polling follows Native recursion and interrupt contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_mf_sync(
    m: *mut MemFile,
    flags: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let saved = *h.interrupt;
        if (*m).fd < 0 {
            (*m).dirty = 0;
            return 0;
        }
        *h.interrupt = false;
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
                if reovim_mf_write(m, b, h) == 0 {
                    if status == 0 {
                        break;
                    }
                    status = 0;
                }
                if flags & 2 != 0 {
                    if (h.char_available)() {
                        break;
                    }
                } else if *h.recursive == 0 {
                    (h.breakcheck)();
                }
                if *h.interrupt {
                    break;
                }
            }
        }
        // Native's iteration retains the last value; only an empty list leaves b NULL.
        if b.is_null() || status == 0 {
            (*m).dirty = 0;
        }
        if flags & 4 != 0 && (h.fsync)((*m).fd) != 0 {
            status = 0;
        }
        *h.interrupt |= saved;
        status
    }
}
/// # Safety
/// m's active map slots contain live block pointers.
#[unsafe(no_mangle)]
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
pub unsafe extern "C-unwind" fn reovim_mf_release_all(host: *const Host) -> bool {
    unsafe {
        let h = &*host;
        let mut released = false;
        let mut buf = *h.first_buffer;
        while !buf.is_null() {
            let m = *field::<*mut MemFile>(buf, h.buffer_memfile);
            if !m.is_null() {
                if (*m).fd < 0 && *field::<bool>(buf, h.buffer_may_swap) {
                    (h.open_swap)(buf);
                }
                if (*m).fd >= 0 {
                    let mut i = 0;
                    while i < (*m).blocks.set.hash.size as i32 {
                        let b = *(*m).blocks.values.cast::<*mut Block>().add(i as usize);
                        if (*b).flags & LOCKED == 0
                            && ((*b).flags & DIRTY == 0 || reovim_mf_write(m, b, h) != 0)
                        {
                            remove(&raw mut (*m).blocks, (*b).number, h);
                            reovim_mf_free_block(b, h);
                            released = true;
                        } else {
                            i += 1;
                        }
                    }
                }
            }
            buf = *field::<*mut c_void>(buf, h.buffer_next);
        }
        released
    }
}
/// # Safety
/// pages and page size satisfy Native allocation bounds; inactive header fields stay uninitialized.
pub unsafe extern "C" fn reovim_mf_alloc_block(
    m: *const MemFile,
    pages: u32,
    host: *const Host,
) -> *mut Block {
    unsafe {
        let h = &*host;
        let b = reovim_xmalloc(mem::size_of::<Block>(), h.allocation).cast::<Block>();
        (*b).data = reovim_xmalloc((*m).page_size as usize * pages as usize, h.allocation);
        (*b).pages = pages;
        b
    }
}
/// # Safety
/// b owns its data allocation and both allocations are released exactly once.
pub unsafe extern "C" fn reovim_mf_free_block(b: *mut Block, host: *const Host) {
    unsafe {
        let h = &*host;
        reovim_xfree((*b).data, h.allocation);
        reovim_xfree(b.cast(), h.allocation);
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
pub unsafe extern "C-unwind" fn reovim_mf_read(
    m: *const MemFile,
    b: *mut Block,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*m).fd < 0 {
            return 0;
        }
        let page = (*m).page_size;
        let offset = (*b).number.wrapping_mul(i64::from(page));
        if (h.seek)((*m).fd, offset, 0) != offset {
            (h.error)(2);
            return 0;
        }
        assert!(page > 0 && (*b).pages <= u32::MAX / page);
        let size = page * (*b).pages;
        if (h.read)((*m).fd, (*b).data, size as usize) as u32 != size {
            (h.error)(3);
            return 0;
        }
        1
    }
}
/// # Safety
/// m and b are live; each write retry retains Native error, reopen and padding-block order.
pub unsafe extern "C-unwind" fn reovim_mf_write(
    m: *mut MemFile,
    b: *mut Block,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*m).fd < 0 && !(*m).reopen {
            return 0;
        }
        if (*b).number < 0 && reovim_mf_translate_add(m, b, h) == 0 {
            return 0;
        }
        let page = (*m).page_size;
        loop {
            let mut nr = (*b).number;
            let other = if nr > (*m).infile {
                nr = (*m).infile;
                lookup(&raw mut (*m).blocks, nr, h)
            } else {
                b
            };
            let offset = nr.wrapping_mul(i64::from(page));
            let pages = if other.is_null() { 1 } else { (*other).pages };
            let size = page.wrapping_mul(pages);
            for attempt in 1..=2 {
                if (*m).fd >= 0 {
                    if (h.seek)((*m).fd, offset, 0) != offset {
                        (h.error)(4);
                        return 0;
                    }
                    let data = if other.is_null() {
                        (*b).data
                    } else {
                        (*other).data
                    };
                    if (h.write)((*m).fd, data, size as usize) as u32 == size {
                        break;
                    }
                }
                if attempt == 1 {
                    if (*m).fd >= 0 {
                        (h.close)((*m).fd);
                    }
                    (*m).fd = (h.open)((*m).name, (*m).open_flags, 0o600);
                    (*m).reopen = (*m).fd < 0;
                }
                if attempt == 2 || (*m).fd < 0 {
                    if !*h.write_error {
                        (h.error)(5);
                    }
                    *h.write_error = true;
                    return 0;
                }
            }
            *h.write_error = false;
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
pub unsafe extern "C" fn reovim_mf_translate_add(
    m: *mut MemFile,
    b: *mut Block,
    host: *const Host,
) -> i32 {
    unsafe {
        if (*b).number >= 0 {
            return 1;
        }
        let h = &*host;
        let free = (*m).free;
        let pages = (*b).pages;
        let number;
        if !free.is_null() && (*free).pages >= pages {
            number = (*free).number;
            if (*free).pages > pages {
                (*free).number += i64::from(pages);
                (*free).pages -= pages;
            } else {
                reovim_xfree(reovim_mf_remove_free(m).cast(), h.allocation);
            }
        } else {
            number = (*m).maximum;
            (*m).maximum += i64::from(pages);
        }
        let old = (*b).number;
        remove(&raw mut (*m).blocks, old, h);
        (*b).number = number;
        insert(&raw mut (*m).blocks, number, b, h);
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
            h.arrays,
        )
        .cast::<i64>()
        .write(number);
        1
    }
}
/// # Safety
/// m owns a translation map; deleting a found entry decrements negative count exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_translate_delete(
    m: *mut MemFile,
    mut old: i64,
    host: *const Host,
) -> i64 {
    unsafe {
        let h = &*host;
        let map = &raw mut (*m).translations;
        let index = reovim_mh_get(&raw mut (*map).set, (&raw const old).cast(), 8, 1, h.arrays);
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
            h.arrays,
        );
        number
    }
}
/// # Safety
/// m owns both filename allocations; they may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_free_names(m: *mut MemFile, host: *const Host) {
    unsafe {
        let h = &*host;
        reovim_xfree((*m).name.cast(), h.allocation);
        (*m).name = ptr::null_mut();
        reovim_xfree((*m).fullname.cast(), h.allocation);
        (*m).fullname = ptr::null_mut();
    }
}
/// # Safety
/// name ownership transfers to m; Native full-name allocation follows original ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_set_names(m: *mut MemFile, name: *mut u8, host: *const Host) {
    unsafe {
        (*m).name = name;
        (*m).fullname = ((*host).full_name)(name, false);
    }
}
/// # Safety
/// m may be NULL; its allocated full filename becomes the simple filename.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_fullname(m: *mut MemFile, host: *const Host) {
    unsafe {
        let h = &*host;
        if m.is_null() || (*m).name.is_null() || (*m).fullname.is_null() {
            return;
        }
        reovim_xfree((*m).name.cast(), h.allocation);
        (*m).name = (*m).fullname;
        (*m).fullname = ptr::null_mut();
    }
}
/// # Safety
/// m is a live memfile.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mf_need_translation(m: *const MemFile) -> bool {
    unsafe { !(*m).name.is_null() && (*m).negative > 0 }
}
/// # Safety
/// name is allocated and consumed even on failure; flags use Native platform values.
pub unsafe extern "C-unwind" fn reovim_mf_do_open(
    m: *mut MemFile,
    name: *mut u8,
    mut flags: i32,
    host: *const Host,
) -> bool {
    unsafe {
        let h = &*host;
        reovim_mf_set_names(m, name, h);
        assert!(!(*m).name.is_null());
        if flags & h.flags[3] != 0 && (h.link_exists)((*m).name) {
            (*m).fd = -1;
            (h.error)(6);
        } else {
            flags |= h.flags[4];
            (*m).open_flags = flags;
            (*m).fd = (h.open)((*m).name, flags, 0o600);
        }
        if (*m).fd < 0 {
            reovim_mf_free_names(m, h);
            return false;
        }
        (h.cloexec)((*m).fd);
        true
    }
}
crate::foundations::layout!(
    reovim_memfile_block_layout,
    Block {
        number,
        data,
        pages,
        flags
    }
);
crate::foundations::layout!(
    reovim_memfile_layout,
    MemFile {
        name,
        fullname,
        fd,
        open_flags,
        reopen,
        free,
        blocks,
        translations,
        maximum,
        minimum,
        negative,
        infile,
        page_size,
        dirty
    }
);
crate::foundations::layout!(
    reovim_memfile_host_layout,
    Host {
        arrays,
        allocation,
        interrupt,
        write_error,
        recursive,
        first_buffer,
        buffer_next,
        buffer_memfile,
        buffer_lines,
        buffer_may_swap,
        flags,
        block_size,
        seek,
        read,
        write,
        close,
        remove,
        open,
        cloexec,
        link_exists,
        full_name,
        error,
        char_available,
        breakcheck,
        fsync,
        get_line,
        open_swap
    }
);

// The retired memfile.c: its host table and C entry points now live here.
// `REOVIM_RUST_CORE` has no libintl (`_()` is the identity), so messages are the C literals.
unsafe extern "C" {
    static reovim_array_host: ArrayHost;
    #[cfg(not(windows))]
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    #[cfg(windows)]
    #[link_name = "_lseeki64"]
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    fn read_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    fn write_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn os_fileinfo_fd(fd: i32, info: *mut crate::filesystem::Stat) -> bool;
    fn os_fileinfo_blocksize(info: *const crate::filesystem::Stat) -> u64;
    fn strerror(code: i32) -> *mut u8;
    fn iemsg(text: *const u8);
}
use crate::filesystem::descriptors::{os_set_cloexec, reovim_os_open as os_open};
use crate::filesystem::operations::{os_fsync, reovim_os_remove as os_remove};
use crate::filesystem::reovim_os_fileinfo_link as os_fileinfo_link;
use crate::input::os::retired::{os_breakcheck, os_char_avail};
use crate::message::emsg;
use crate::paths::retired::entry_full_name_save as FullName_save;
use crate::storage::memline::native::{ml_get_buf, ml_open_file};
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
unsafe extern "C" fn block_size(fd: i32) -> u64 {
    unsafe {
        let mut info = mem::MaybeUninit::<crate::filesystem::Stat>::uninit();
        if os_fileinfo_fd(fd, info.as_mut_ptr()) {
            os_fileinfo_blocksize(info.as_ptr())
        } else {
            0
        }
    }
}
unsafe extern "C" fn link_exists(name: *const u8) -> bool {
    unsafe {
        let mut info = mem::MaybeUninit::<crate::filesystem::Stat>::uninit();
        os_fileinfo_link(name, info.as_mut_ptr())
    }
}
unsafe extern "C" fn cloexec(fd: i32) {
    unsafe {
        os_set_cloexec(fd);
    }
}
unsafe fn perror(text: &core::ffi::CStr) {
    unsafe {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        crate::message::semsg_fmt(
            c"%s: %s".as_ptr().cast(),
            &[
                crate::message::FormatArg::Str(text.as_ptr().cast()),
                crate::message::FormatArg::Str(strerror(code)),
            ],
        );
    }
}
unsafe extern "C-unwind" fn error(kind: i32) {
    unsafe {
        match kind {
            0 => {
                emsg(c"E72: Close error on swap file".as_ptr().cast());
            }
            1 => iemsg(c"E293: Block was not locked".as_ptr().cast()),
            2 => perror(c"E294: Seek error in swap file read"),
            3 => perror(c"E295: Read error in swap file"),
            4 => perror(c"E296: Seek error in swap file write"),
            5 => {
                emsg(c"E297: Write error in swap file".as_ptr().cast());
            }
            6 => {
                emsg(
                    c"E300: Swap file already exists (symlink attack?)"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {}
        }
    }
}
unsafe impl Sync for Host {}
/// Every value equals the retired C initializer (checked by `tests/storage_retired_memfile_updates_verify.py`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_memfile_host: Host = Host {
    arrays: &raw const reovim_array_host,
    allocation: &raw const crate::foundations::memory_retired::reovim_allocation_host,
    interrupt: (&raw mut crate::startup::globals_retired::got_int).cast(),
    write_error: (&raw mut crate::startup::globals_retired::did_swapwrite_msg).cast(),
    // &main_loop.recursive: offsetof(Loop, recursive) == 1920.
    recursive: (&raw const crate::startup::globals_retired::main_loop)
        .cast::<u8>()
        .wrapping_add(1920)
        .cast(),
    first_buffer: (&raw mut crate::startup::globals_retired::firstbuf).cast(),
    // offsetof(buf_T, b_next / b_ml.ml_mfp / b_ml.ml_line_count / b_may_swap).
    buffer_next: 120,
    buffer_memfile: 16,
    buffer_lines: 8,
    buffer_may_swap: 11168,
    flags: OPEN_FLAGS,
    block_size,
    seek: lseek,
    read: read_eintr,
    write: write_eintr,
    close,
    remove: os_remove,
    open: os_open,
    cloexec,
    link_exists,
    full_name: FullName_save,
    error,
    char_available: os_char_avail,
    breakcheck: os_breakcheck,
    fsync: os_fsync,
    get_line: unsafe {
        mem::transmute::<
            unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8,
            unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
        >(ml_get_buf)
    },
    open_swap: ml_open_file,
};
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
const H: *const Host = &raw const reovim_memfile_host;
native! {
    fn mf_open(name: *mut u8, flags: i32) -> *mut MemFile = reovim_mf_open(name, flags, H);
    fn mf_open_file(m: *mut MemFile, name: *mut u8) -> i32 = reovim_mf_open_file(m, name, H);
    fn mf_close(m: *mut MemFile, delete: bool) = reovim_mf_close(m, delete, H);
    fn mf_close_file(buf: *mut c_void, getlines: bool) = reovim_mf_close_file(buf, getlines, H);
    fn mf_new_page_size(m: *mut MemFile, size: u32) = reovim_mf_page_size(m, size);
    fn mf_new(m: *mut MemFile, negative: bool, pages: u32) -> *mut Block = reovim_mf_new(m, negative, pages, H);
    fn mf_get(m: *mut MemFile, nr: i64, pages: u32) -> *mut Block = reovim_mf_get(m, nr, pages, H);
    fn mf_put(m: *mut MemFile, b: *mut Block, dirty: bool, infile: bool) = reovim_mf_put(m, b, dirty, infile, H);
    fn mf_free(m: *mut MemFile, b: *mut Block) = reovim_mf_free(m, b, H);
    fn mf_sync(m: *mut MemFile, flags: i32) -> i32 = reovim_mf_sync(m, flags, H);
    fn mf_set_dirty(m: *mut MemFile) = reovim_mf_set_dirty(m);
    fn mf_release_all() -> bool = reovim_mf_release_all(H);
    fn mf_trans_del(m: *mut MemFile, old: i64) -> i64 = reovim_mf_translate_delete(m, old, H);
    fn mf_free_fnames(m: *mut MemFile) = reovim_mf_free_names(m, H);
    fn mf_set_fnames(m: *mut MemFile, name: *mut u8) = reovim_mf_set_names(m, name, H);
    fn mf_fullname(m: *mut MemFile) = reovim_mf_fullname(m, H);
    fn mf_need_trans(m: *const MemFile) -> bool = reovim_mf_need_translation(m);
}
