//! Swap-file lifecycle and portable header fields compose the Rust block tree.
use super::*;
use crate::{
    allocation::reovim_xstrdup,
    text::reovim_text_strlcpy,
    value::{mbyte::Position, window::WindowHost},
};
#[repr(C)]
#[derive(Default)]
pub struct FileStat {
    pub seconds: i64,
    pub nanos: i64,
    pub size: u64,
    pub inode: u64,
    pub mode: i32,
}
// `buf_T` field offsets (buffer_defs.h) and swap-file constants.
pub(super) const B_SPELL: usize = 11171;
pub(super) const B_P_SWF: usize = 10672;
pub(crate) const B_MAY_SWAP: usize = 11168;
pub(crate) const B_P_RO: usize = 10616;
pub(crate) const B_CHANGED: usize = 208;
pub(crate) const B_FLAGS: usize = 140;
pub(super) const B_FFNAME: usize = 160;
pub(crate) const B_P_FENC: usize = 10400;
const B_MTIME: usize = 328;
const B_MTIME_NS: usize = 336;
const B_MTIME_READ: usize = 344;
const B_MTIME_READ_NS: usize = 352;
const B_ORIG_SIZE: usize = 360;
const B_ORIG_MODE: usize = 368;
/// `O_RDONLY`.
const READONLY_FLAG: i32 = 0;
/// `MAXPATHL`.
pub(crate) const PATH_CAPACITY: usize = 4096;

#[repr(C)]
pub struct LifecycleHost(pub u8);

impl LifecycleHost {
    #[inline(always)]
    pub fn lines(&self) -> *const Host {
        &raw const super::native::REOVIM_MEMLINE_HOST.0
    }
    #[inline(always)]
    pub(crate) fn window(&self) -> *const WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub fn undo(&self) -> *const crate::storage::undo::UndoHost {
        &raw const crate::storage::undo::retired::reovim_storage_undo_host
    }
    #[inline(always)]
    pub(crate) fn command_flags(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::cmdmod).cast()
    }
    #[inline(always)]
    pub(crate) fn update_count(&self) -> *const i64 {
        (&raw const crate::startup::globals_retired::p_uc).cast()
    }
    #[inline(always)]
    pub(crate) fn directory(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_dir).cast()
    }
    #[inline(always)]
    pub(crate) fn silent(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn no_wait(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::no_wait_return).cast()
    }
    #[inline(always)]
    pub(crate) fn need_wait(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_wait_return).cast()
    }
    #[inline(always)]
    pub(crate) fn did_check(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_check_timestamps).cast()
    }
    #[inline(always)]
    pub(crate) fn need_check(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_check_timestamps).cast()
    }
    #[inline(always)]
    pub(crate) fn version(&self) -> *const *mut u8 {
        (&raw const crate::value::abi_types::Versions).cast()
    }
}
unsafe fn mf(h: &LifecycleHost) -> &MemfileHost {
    unsafe { &*(*h.lines()).memfile() }
}
unsafe fn line_state(b: *mut c_void, h: &LifecycleHost) -> *mut Lines {
    unsafe { lines(b, &*h.lines()) }
}
unsafe fn boolean(b: *mut c_void, o: usize) -> bool {
    unsafe { *field::<bool>(b, o) }
}
unsafe fn integer(b: *mut c_void, o: usize) -> i32 {
    unsafe { *field::<i32>(b, o) }
}
unsafe fn filename(b: *mut c_void) -> *mut u8 {
    unsafe { *field(b, B_FFNAME) }
}
/// # Safety
/// ZeroBlock is writable and buffer encoding is terminated; the metadata trailer remains intact.
pub unsafe extern "C" fn reovim_storage_add_encoding(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let _h = &*host;
        let encoding = *field::<*const u8>(b, B_P_FENC);
        let len = string_len(encoding);
        let name = (*z).filename.as_mut_ptr();
        if string_len(name) + len + 1 > 898 {
            (*z).filename[898] &= !8;
        } else {
            ptr::copy(encoding, name.add(898 - len), len);
            *name.add(898 - len - 1) = 0;
            (*z).filename[898] |= 8;
        }
    }
}
/// # Safety
/// The buffer owns a memfile and live original-file name; directory comparison retains Native semantics.
pub unsafe extern "C" fn reovim_storage_directory_flag(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if super::native::same_directory((*m).name, filename(b)) {
            (*z).filename[898] |= 4;
        } else {
            (*z).filename[898] &= !4;
        }
    }
}
/// # Safety
/// Header and buffer fields are writable; Native path/stat callbacks do not retain borrowed arrays.
pub unsafe extern "C" fn reovim_storage_header_name(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let full = filename(b);
        let name = (*z).filename.as_mut_ptr();
        if full.is_null() {
            *name = 0;
        } else {
            let mut user = [0u8; 40];
            super::native::home_replace(ptr::null_mut(), full, name, 890, true);
            if *name == b'~' {
                let result = super::native::os_get_username(user.as_mut_ptr(), 40);
                let user_len = string_len(user.as_ptr());
                let name_len = string_len(name);
                if result == 0 || user_len + name_len > 889 {
                    reovim_text_strlcpy(name, full, 890);
                } else {
                    ptr::copy(name.add(1), name.add(user_len + 1), name_len);
                    ptr::copy_nonoverlapping(user.as_ptr(), name.add(1), user_len);
                }
            }
            let mut st = FileStat::default();
            let found = super::native::storage_stat(full, &mut st);
            if found {
                reovim_ml_long_to_bytes(st.seconds, (*z).mtime.as_mut_ptr());
                reovim_ml_long_to_bytes(st.inode as i64, (*z).inode.as_mut_ptr());
            } else {
                reovim_ml_long_to_bytes(0, (*z).mtime.as_mut_ptr());
                reovim_ml_long_to_bytes(0, (*z).inode.as_mut_ptr());
            }
            *field::<i64>(b, B_MTIME) = st.seconds;
            *field::<i64>(b, B_MTIME_NS) = st.nanos;
            *field::<i64>(b, B_MTIME_READ) = st.seconds;
            *field::<i64>(b, B_MTIME_READ_NS) = st.nanos;
            *field::<u64>(b, B_ORIG_SIZE) = st.size;
            *field::<i32>(b, B_ORIG_MODE) = st.mode;
        }
        // Native deliberately uses curbuf here, even when updating another buffer.
        reovim_storage_add_encoding(z, *(*h.lines()).current(), h);
    }
}
/// # Safety
/// Buffer memfile is initialized; updates retain block lock and dirty ordering.
pub unsafe extern "C-unwind" fn reovim_storage_update_header(
    b: *mut c_void,
    what: i32,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if m.is_null() {
            return;
        }
        let block = memfile::reovim_mf_get(m, 0, 1, mf(h));
        if block.is_null() {
            return;
        }
        let z = (*block).data.cast::<ZeroBlock>();
        if !reovim_ml_check_id(z) {
            super::native::storage_error(3, b);
        } else if what == 0 {
            reovim_storage_header_name(z, b, h);
        } else {
            reovim_storage_directory_flag(z, b, h);
        }
        memfile::reovim_mf_put(m, block, true, false, mf(h));
    }
}
/// # Safety
/// Live buffer can receive a new memline; allocated blocks have at least one Native page.
pub unsafe extern "C-unwind" fn reovim_storage_open(
    b: *mut c_void,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = line_state(b, h);
        (*l).capacity = 0;
        (*l).stack = ptr::null_mut();
        (*l).top = 0;
        (*l).locked = ptr::null_mut();
        (*l).number = 0;
        (*l).byte_offset = 0;
        (*l).chunks = ptr::null_mut();
        (*l).chunk_count = 0;
        if *h.command_flags() & 0x2000 != 0 {
            *field::<i32>(b, B_P_SWF) = 0;
        }
        *field::<bool>(b, B_MAY_SWAP) =
            (*field::<*mut c_void>(b, crate::value::window::BUF_TERMINAL)).is_null()
                && *h.update_count() != 0
                && integer(b, B_P_SWF) != 0;
        let m = memfile::reovim_mf_open(ptr::null_mut(), 0, mf(h));
        if m.is_null() {
            (*l).file = ptr::null_mut();
            return 0;
        }
        (*l).file = m;
        (*l).flags = 1;
        (*l).count = 1;
        let mut block = memfile::reovim_mf_new(m, false, 1, mf(h));
        let mut error = 10;
        let mut failed = (*block).number != 0;
        if !failed {
            let z = (*block).data.cast::<ZeroBlock>();
            (*z).id = *b"b0";
            (*z).magic_long = 0x30313233;
            (*z).magic_int = 0x20212223;
            (*z).magic_short = 0x1213;
            (*z).magic_char = 0x55;
            ptr::copy_nonoverlapping(b"VIM ".as_ptr(), (*z).version.as_mut_ptr(), 4);
            reovim_text_strlcpy((*z).version.as_mut_ptr().add(4), *h.version(), 6);
            reovim_ml_long_to_bytes(i64::from((*m).page_size), (*z).page_size.as_mut_ptr());
            if !boolean(b, B_SPELL) {
                (*z).filename[899] = if integer(b, B_CHANGED) != 0 { 0x55 } else { 0 };
                (*z).filename[898] = crate::options::option_retired::c_get_fileformat(b) as u8 + 1;
                reovim_storage_header_name(z, b, h);
                super::native::os_get_username((*z).user.as_mut_ptr(), 40);
                (*z).user[39] = 0;
                super::native::os_get_hostname((*z).hostname.as_mut_ptr(), 40);
                (*z).hostname[39] = 0;
                reovim_ml_long_to_bytes(super::native::os_get_pid(), (*z).pid.as_mut_ptr());
            }
            memfile::reovim_mf_put(m, block, true, false, mf(h));
            if !boolean(b, crate::value::window::BUFFER_HELP) && !boolean(b, B_SPELL) {
                memfile::reovim_mf_sync(m, 0, mf(h));
            }
            error = 11;
            block = reovim_ml_new_pointer(m, h.lines());
            assert!(!block.is_null());
            failed = (*block).number != 1;
            if !failed {
                let p = (*block).data.cast::<PointerBlock>();
                (*p).count = 1;
                entries(p).write(Entry {
                    number: 2,
                    count: 1,
                    old_line: 1,
                    pages: 1,
                });
                memfile::reovim_mf_put(m, block, true, false, mf(h));
                error = 12;
                block = reovim_ml_new_data(m, false, 1, h.lines());
                failed = (*block).number != 2;
                if !failed {
                    let d = (*block).data.cast::<DataBlock>();
                    (*d).start -= 1;
                    *indices(d) = (*d).start;
                    (*d).free -= 5;
                    (*d).count = 1;
                    *d.cast::<u8>().add((*d).start as usize) = 0;
                    return 1;
                }
            }
        }
        if failed {
            super::native::storage_error(error, b);
        }
        memfile::reovim_mf_put(m, block, false, false, mf(h));
        memfile::reovim_mf_close(m, true, mf(h));
        (*l).file = ptr::null_mut();
        0
    }
}
/// # Safety
/// The named buffer owns a memfile; directory discovery may call Native UI/autocommands.
pub unsafe extern "C-unwind" fn reovim_storage_open_file(
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if m.is_null()
            || (*m).fd >= 0
            || integer(b, B_P_SWF) == 0
            || *h.command_flags() & 0x2000 != 0
            || !(*field::<*mut c_void>(b, crate::value::window::BUF_TERMINAL)).is_null()
        {
            return;
        }
        if boolean(b, B_SPELL) {
            let name = super::native::vim_tempname();
            if !name.is_null() {
                memfile::reovim_mf_open_file(m, name, mf(h));
            }
            *field::<bool>(b, B_MAY_SWAP) = false;
            return;
        }
        let mut directory = *h.directory();
        let mut found = false;
        while *directory != 0 {
            let name =
                super::native::find_swap_name(b, &mut directory, ptr::null_mut(), &mut found);
            if directory.is_null() {
                break;
            }
            if name.is_null() {
                continue;
            }
            if memfile::reovim_mf_open_file(m, name, mf(h)) == 1 {
                (*m).dirty = 2;
                reovim_storage_update_header(b, 1, h);
                if memfile::reovim_mf_sync(m, 8, mf(h)) == 1 {
                    memfile::reovim_mf_set_dirty(m);
                    break;
                }
                memfile::reovim_mf_close_file(b, false, mf(h));
            }
        }
        if **h.directory() != 0 && (*m).name.is_null() {
            *h.need_wait() = true;
            *h.no_wait() += 1;
            super::native::storage_error(4, b);
            *h.no_wait() -= 1;
        }
        *field::<bool>(b, B_MAY_SWAP) = false;
    }
}
/// # Safety
/// Named buffer memfile and filename allocations remain live through rename/discovery callbacks.
pub unsafe extern "C-unwind" fn reovim_storage_set_name(
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if (*m).fd < 0 {
            if *h.update_count() != 0 && *h.command_flags() & 0x2000 == 0 {
                reovim_storage_open_file(b, h);
            }
            return;
        }
        let mut success = false;
        let mut directory = *h.directory();
        let mut found = false;
        while *directory != 0 {
            let name = super::native::find_swap_name(b, &mut directory, (*m).name, &mut found);
            if directory.is_null() {
                break;
            }
            if name.is_null() {
                continue;
            }
            if super::native::path_fnamecmp(name, (*m).name) == 0 {
                reovim_xfree(name.cast(), (*h.lines()).allocation());
                success = true;
                break;
            }
            if (*m).fd >= 0 {
                crate::ffi::libc_ext::close((*m).fd);
                (*m).fd = -1;
            }
            if super::native::vim_rename((*m).name, name) == 0 {
                success = true;
                memfile::reovim_mf_free_names(m, mf(h));
                memfile::reovim_mf_set_names(m, name, mf(h));
                reovim_storage_update_header(b, 1, h);
                break;
            }
            reovim_xfree(name.cast(), (*h.lines()).allocation());
        }
        if (*m).fd == -1 {
            (*m).fd =
                crate::filesystem::descriptors::reovim_os_open((*m).name, mf(h).flags()[2], 0);
            if (*m).fd < 0 {
                super::native::storage_error(1, b);
                return;
            }
            crate::filesystem::descriptors::os_set_cloexec((*m).fd);
        }
        if !success {
            super::native::storage_error(2, b);
        }
    }
}
/// # Safety
/// Live buffer owns its memline allocations and does not retain borrowed text after closure.
pub unsafe extern "C-unwind" fn reovim_storage_close(
    b: *mut c_void,
    delete: i32,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let l = line_state(b, h);
        if (*l).file.is_null() {
            return;
        }
        reovim_storage::large_file::detach(b);
        memfile::reovim_mf_close((*l).file, delete != 0, mf(h));
        if (*l).number != 0 && (*l).flags & (2 | 16) != 0 {
            reovim_xfree((*l).text.cast(), (*h.lines()).allocation());
        }
        reovim_xfree((*l).stack.cast(), (*h.lines()).allocation());
        reovim_xfree((*l).chunks.cast(), (*h.lines()).allocation());
        (*l).chunks = ptr::null_mut();
        (*l).file = ptr::null_mut();
        *field::<i32>(b, B_FLAGS) &= !1;
    }
}
/// # Safety
/// Native buffer chain is live; callbacks preserve its traversal contract and next is read after each call.
pub unsafe extern "C-unwind" fn reovim_storage_all(
    mode: i32,
    delete: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window();
        let mut b = *w.first_buffer();
        while !b.is_null() {
            match mode {
                0 => {
                    if integer(b, B_P_RO) == 0 || integer(b, B_CHANGED) != 0 {
                        reovim_storage_open_file(b, h);
                    }
                }
                1 => reovim_storage_close(b, i32::from(delete), h),
                _ => {
                    if !crate::storage::undo::reovim_undo_buffer_changed(b, h.undo()) {
                        reovim_storage_close(b, 1, h);
                    }
                }
            };
            b = *field(b, crate::value::window::BUFFER_NEXT);
        }
        if mode == 1 {
            super::native::spell_delete_wordlist();
            super::native::vim_deltempdir();
        }
    }
}
/// # Safety
/// Current-buffer globals and message-silent state remain live across swap dialog callbacks.
pub unsafe extern "C-unwind" fn reovim_storage_check_swap(
    newfile: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let saved = *h.silent();
        *h.silent() = 0;
        let b = *(*h.lines()).current();
        if boolean(b, B_MAY_SWAP) && (integer(b, B_P_RO) == 0 || !newfile) {
            reovim_storage_open_file(b, h);
        }
        *h.silent() = saved;
    }
}
/// # Safety
/// Buffer memfile and translation maps obey preservation contracts; interrupt state is restored with OR.
pub unsafe extern "C-unwind" fn reovim_storage_preserve(
    b: *mut c_void,
    message: bool,
    fsync: bool,
    host: *const LifecycleHost,
) {
    unsafe { preserve(b, message, fsync, false, host) }
}

pub(crate) unsafe fn preserve_before_write(
    b: *mut c_void,
    fsync: bool,
    host: *const LifecycleHost,
) {
    unsafe { preserve(b, false, fsync, true, host) }
}

unsafe fn preserve(
    b: *mut c_void,
    message: bool,
    fsync: bool,
    before_write: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        let saved = *mf(h).interrupt();
        if m.is_null() || (*m).name.is_null() {
            if message {
                super::native::storage_error(5, b);
            }
            return;
        }
        *mf(h).interrupt() = false;
        reovim_ml_flush(b, false, h.lines());
        // Explicit `:preserve` on a lazy `LargeFileStore` buffer: materialize all lines into
        // `memline` so `mf_sync` writes a complete, recoverable swapfile instead of a 1-line stub.
        if !before_write && message && reovim_storage::large_file::is_active(b) {
            let l = line_state(b, h);
            (*l).count = 1;
            (*l).flags &= !1;
            (*l).number = 0;
            (*l).chunk_count = -1;
            *(*h.lines()).last_buffer() = ptr::null_mut();
            let _ =
                reovim_storage::large_file::materialize_and_detach(b, |lnum, ptr, len_with_nul| {
                    if lnum == 1 {
                        reovim_storage::memline::reovim_ml_replace_buf(
                            b,
                            1,
                            ptr,
                            true,
                            false,
                            h.lines(),
                        ) != 0
                    } else {
                        reovim_storage::memline::reovim_ml_append_impl(
                            b,
                            lnum - 1,
                            ptr,
                            len_with_nul as i32,
                            0,
                            h.lines(),
                        ) != 0
                    }
                });
            reovim_ml_flush(b, false, h.lines());
        }
        reovim_ml_find(b, 0, 2, h.lines());
        // The target file flush can cover a swap barrier only along the write path.
        let barrier = if before_write {
            memfile::MFS_BARRIER
        } else {
            0
        };
        let flush_first_pass = fsync && (!before_write || (*m).negative == 0);
        let pass1_flags = 1 | barrier | if flush_first_pass { 4 } else { 0 };
        let pass2_flags = 1 | barrier | if fsync { 4 } else { 0 };
        let mut status = memfile::reovim_mf_sync(m, pass1_flags, mf(h));
        (*line_state(b, h)).top = 0;
        if memfile::reovim_mf_need_translation(m) && !*mf(h).interrupt() {
            let mut n = 1;
            let mut failed = false;
            while memfile::reovim_mf_need_translation(m) && n <= (*line_state(b, h)).count {
                if reovim_ml_find(b, n, 0x13, h.lines()).is_null() {
                    status = 0;
                    failed = true;
                    break;
                }
                n = (*line_state(b, h)).high + 1;
            }
            if !failed {
                reovim_ml_find(b, 0, 2, h.lines());
                if memfile::reovim_mf_sync(m, pass2_flags, mf(h)) == 0 {
                    status = 0;
                }
                (*line_state(b, h)).top = 0;
            }
        }
        *mf(h).interrupt() |= saved;
        if message {
            super::native::storage_error(if status == 1 { 6 } else { 7 }, b);
        }
    }
}
pub(crate) unsafe fn close_all(delete_files: bool) {
    unsafe { reovim_storage_all(1, delete_files, crate::fileio::lifecycle_host()) }
}

pub(crate) unsafe fn close_notmod() {
    unsafe { reovim_storage_all(2, true, crate::fileio::lifecycle_host()) }
}

pub(crate) unsafe fn sync_all(check_file: i32, check_char: i32, fsync: bool) {
    unsafe {
        reovim_storage_sync_all(
            check_file,
            check_char,
            fsync,
            crate::fileio::lifecycle_host(),
        );
    }
}

/// # Safety
/// Native buffers, file metadata and polling callbacks remain live throughout the ordered traversal.
pub unsafe extern "C-unwind" fn reovim_storage_sync_all(
    check_file: i32,
    check_char: i32,
    fsync: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window();
        let mut b = *w.first_buffer();
        while !b.is_null() {
            let m = (*line_state(b, h)).file;
            if !m.is_null() && !(*m).name.is_null() {
                reovim_ml_flush(b, false, h.lines());
                reovim_ml_find(b, 0, 2, h.lines());
                if crate::storage::undo::reovim_undo_buffer_changed(b, h.undo())
                    && check_file != 0
                    && memfile::reovim_mf_need_translation((*line_state(b, h)).file)
                    && !filename(b).is_null()
                {
                    let mut st = FileStat::default();
                    if !super::native::storage_stat(filename(b), &mut st)
                        || st.seconds != *field::<i64>(b, B_MTIME_READ)
                        || st.nanos != *field::<i64>(b, B_MTIME_READ_NS)
                        || st.size != *field::<u64>(b, B_ORIG_SIZE)
                    {
                        reovim_storage_preserve(b, false, fsync, h);
                        *h.did_check() = false;
                        *h.need_check() = true;
                    }
                }
                if (*(*line_state(b, h)).file).dirty == 1 {
                    let flags = if check_char != 0 { 2 } else { 0 }
                        | if fsync && crate::storage::undo::reovim_undo_buffer_changed(b, h.undo())
                        {
                            4
                        } else {
                            0
                        };
                    memfile::reovim_mf_sync((*line_state(b, h)).file, flags, mf(h));
                    if check_char != 0 && crate::upcalls_l5_input::reovim_upcall_l5i_os_char_avail()
                    {
                        break;
                    }
                }
            }
            b = *field(b, crate::value::window::BUFFER_NEXT);
        }
    }
}
/// # Safety
/// Header's map block is looked up without changing its lock state or hash order.
pub unsafe extern "C-unwind" fn reovim_storage_set_flags(
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if m.is_null() {
            return;
        }
        let block = memfile::lookup(&raw mut (*m).blocks, 0, mf(h));
        if block.is_null() {
            return;
        }
        let z = (*block).data.cast::<ZeroBlock>();
        (*z).filename[899] = if integer(b, B_CHANGED) != 0 { 0x55 } else { 0 };
        (*z).filename[898] = ((*z).filename[898] & !3)
            | (crate::options::option_retired::c_get_fileformat(b) + 1) as u8;
        reovim_storage_add_encoding(z, b, h);
        (*block).flags |= 1;
        memfile::reovim_mf_sync(m, 8, mf(h));
    }
}
/// # Safety
/// Current window/buffer cursor contracts hold; cursor callbacks may access the current Native state.
pub unsafe extern "C-unwind" fn reovim_storage_goto_byte(count: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let w = &*h.window();
        let mut offset = count;
        reovim_ml_flush(*(*h.lines()).current(), false, h.lines());
        super::native::setpcmark();
        if offset != 0 {
            offset -= 1;
        }
        let n = reovim_ml_find_offset(*(*h.lines()).current(), 0, &mut offset, false, h.lines());
        let win = *w.current_win();
        if n < 1 {
            (*field::<Position>(win, w.win_cursor())).line =
                (*line_state(*(*h.lines()).current(), h)).count;
            *field::<i32>(win, crate::value::window::WIN_CURSWANT) = i32::MAX;
            super::native::coladvance(win, i32::MAX);
        } else {
            field::<Position>(win, w.win_cursor()).write(Position {
                line: n,
                col: offset,
                extra: 0,
            });
            *field::<i32>(win, crate::value::window::WIN_SET_CURSWANT) = 1;
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*w.current_win());
        super::native::mb_adjust_cursor();
    }
}
/// # Safety
/// Directory end is a writable trailing separator; path callbacks allocate owned terminated names.
pub unsafe extern "C" fn reovim_storage_percent_name(
    directory: *mut u8,
    end: *mut u8,
    name: *const u8,
    host: *const LifecycleHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let full = super::native::fix_fname(if name.is_null() {
            c"".as_ptr().cast()
        } else {
            name
        });
        if full.is_null() {
            return ptr::null_mut();
        }
        let copy = reovim_xstrdup(full, (*h.lines()).allocation());
        let mut p = copy;
        while *p != 0 {
            if super::native::vim_ispathsep(i32::from(*p)) {
                *p = b'%';
            }
            p = p.add(crate::utf8::reovim_utf_ptr2len(p) as usize);
        }
        *end.sub(1) = 0;
        let result = super::native::concat_fnames(directory, copy, true);
        reovim_xfree(copy.cast(), (*h.lines()).allocation());
        reovim_xfree(full.cast(), (*h.lines()).allocation());
        result
    }
}
/// # Safety
/// Filename and directory are writable terminated strings; temporary tail mutation is restored before callbacks reuse it.
pub unsafe extern "C" fn reovim_storage_file_in_directory(
    name: *mut u8,
    directory: *mut u8,
    host: *const LifecycleHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let tail = super::native::path_tail(name);
        if *directory == b'.' && *directory.add(1) == 0 {
            return reovim_xstrdup(name, (*h.lines()).allocation());
        }
        if *directory == b'.' && super::native::vim_ispathsep(i32::from(*directory.add(1))) {
            if tail == name {
                return super::native::concat_fnames(directory.add(2), tail, true);
            }
            let saved = *tail;
            *tail = 0;
            let temporary = super::native::concat_fnames(name, directory.add(2), true);
            *tail = saved;
            let result = super::native::concat_fnames(temporary, tail, true);
            reovim_xfree(temporary.cast(), (*h.lines()).allocation());
            result
        } else {
            super::native::concat_fnames(directory, tail, true)
        }
    }
}
/// # Safety
/// Names are terminated; full-path callback writes at most the Native MAXPATHL buffer capacity.
pub unsafe extern "C" fn reovim_storage_compare_inode(
    current: *mut u8,
    swap: *mut u8,
    inode: i64,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let _h = &*host;
        let mut st = FileStat::default();
        let ic = if super::native::storage_stat(current, &mut st) {
            st.inode
        } else {
            0
        };
        let is = if super::native::storage_stat(swap, &mut st) {
            st.inode
        } else {
            inode as u64
        };
        if ic != 0 && is != 0 {
            return ic != is;
        }
        let mut c = [0u8; PATH_CAPACITY];
        let mut s = [0u8; PATH_CAPACITY];
        let cp = c.as_mut_ptr();
        let sp = s.as_mut_ptr();
        let rc = super::native::vim_FullName(current, cp, PATH_CAPACITY, true);
        let rs = super::native::vim_FullName(swap, sp, PATH_CAPACITY, true);
        if rc == 1 && rs == 1 {
            core::ffi::CStr::from_ptr(cp.cast()) != core::ffi::CStr::from_ptr(sp.cast())
        } else if is == 0 && ic == 0 && rc == 0 && rs == 0 {
            core::ffi::CStr::from_ptr(current.cast()) != core::ffi::CStr::from_ptr(swap.cast())
        } else {
            true
        }
    }
}
/// # Safety
/// Header PID bytes and swap filename are readable; the stat/time callbacks preserve Native timestamp units.
pub unsafe extern "C" fn reovim_storage_process_running(
    z: *const ZeroBlock,
    name: *const u8,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let _h = &*host;
        let mut st = FileStat::default();
        if super::native::storage_stat(name, &mut st)
            && let Ok(uptime) = crate::runtime_rs::uv::os::uptime_seconds()
            && (st.seconds as u64) < super::native::os_time().wrapping_sub(uptime as u64)
        {
            return 0;
        }
        let pid = reovim_ml_bytes_to_long((*z).pid.as_ptr()) as i32;
        if super::native::os_proc_running(pid) {
            pid
        } else {
            0
        }
    }
}
/// # Safety
/// Path is terminated; file callbacks read exactly the fixed header and close every successful open.
pub unsafe extern "C" fn reovim_storage_swap_unchanged(
    name: *mut u8,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        if !crate::filesystem::reovim_os_path_exists(name) {
            return false;
        }
        let fd = crate::filesystem::descriptors::reovim_os_open(name, READONLY_FLAG, 0);
        if fd < 0 {
            return false;
        }
        let mut zero = mem::MaybeUninit::<ZeroBlock>::uninit();
        if crate::fileio::retired::c_read_eintr(
            fd,
            zero.as_mut_ptr().cast(),
            mem::size_of::<ZeroBlock>(),
        ) != mem::size_of::<ZeroBlock>() as isize
        {
            crate::ffi::libc_ext::close(fd);
            return false;
        }
        let mut z = zero.assume_init();
        let mut result = reovim_ml_check_id(&z) && reovim_ml_magic_wrong(&z) == 0;
        if z.filename[899] != 0 {
            result = false;
        }
        if z.hostname[0] == 0 {
            result = false;
        } else {
            let mut hostname = [0u8; 40];
            super::native::os_get_hostname(hostname.as_mut_ptr(), 40);
            hostname[39] = 0;
            z.hostname[39] = 0;
            if super::native::strcasecmp(z.hostname.as_ptr(), hostname.as_ptr()) != 0 {
                result = false;
            }
        }
        if reovim_ml_bytes_to_long(z.pid.as_ptr()) == 0
            || reovim_storage_process_running(&z, name, h) != 0
        {
            result = false;
        }
        crate::ffi::libc_ext::close(fd);
        result
    }
}
