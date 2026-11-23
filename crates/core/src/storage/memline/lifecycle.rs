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
#[repr(C)]
pub struct LifecycleHost {
    pub lines: *const Host,
    pub window: *const WindowHost,
    pub undo: *const crate::storage::undo::UndoHost,
    pub command_flags: *const i32,
    pub update_count: *const i64,
    pub directory: *mut *mut u8,
    pub spell: usize,
    pub swapfile: usize,
    pub may_swap: usize,
    pub readonly: usize,
    pub changed: usize,
    pub flags: usize,
    pub full_name: usize,
    pub encoding: usize,
    pub mtime: usize,
    pub mtime_ns: usize,
    pub read_time: usize,
    pub read_ns: usize,
    pub original_size: usize,
    pub original_mode: usize,
    pub silent: *mut i32,
    pub no_wait: *mut i32,
    pub need_wait: *mut bool,
    pub did_check: *mut bool,
    pub need_check: *mut bool,
    pub version: *const *mut u8,
    pub readonly_flag: i32,
    pub path_capacity: usize,
    pub find_swap:
        unsafe extern "C-unwind" fn(*mut c_void, *mut *mut u8, *mut u8, *mut bool) -> *mut u8,
    pub same_directory: unsafe extern "C" fn(*mut u8, *mut u8) -> bool,
    pub stat: unsafe extern "C" fn(*const u8, *mut FileStat) -> bool,
    pub username: unsafe extern "C" fn(*mut u8, usize) -> i32,
    pub hostname: unsafe extern "C" fn(*mut u8, usize),
    pub pid: unsafe extern "C" fn() -> i64,
    pub home_replace: unsafe extern "C" fn(*const c_void, *const u8, *mut u8, usize, bool) -> usize,
    pub temporary_name: unsafe extern "C" fn() -> *mut u8,
    pub name_compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub rename: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub error: unsafe extern "C-unwind" fn(i32, *mut c_void),
    pub delete_wordlist: unsafe extern "C" fn(),
    pub delete_tempdir: unsafe extern "C" fn(),
    pub set_mark: unsafe extern "C" fn(),
    pub advance: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub adjust_cursor: unsafe extern "C" fn(),
    pub fix_name: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub path_separator: unsafe extern "C" fn(i32) -> bool,
    pub path_tail: unsafe extern "C" fn(*const u8) -> *mut u8,
    pub concat: unsafe extern "C" fn(*const u8, *const u8, bool) -> *mut u8,
    pub full_path: unsafe extern "C" fn(*const u8, *mut u8, usize, bool) -> i32,
    pub uptime: unsafe extern "C" fn(*mut f64) -> i32,
    pub time: unsafe extern "C" fn() -> u64,
    pub process_running: unsafe extern "C" fn(i32) -> bool,
    pub exists: unsafe extern "C" fn(*const u8) -> bool,
    pub compare_case: unsafe extern "C" fn(*const u8, *const u8) -> i32,
}
unsafe fn mf(h: &LifecycleHost) -> &MemfileHost {
    unsafe { &*(*h.lines).memfile }
}
unsafe fn line_state(b: *mut c_void, h: &LifecycleHost) -> *mut Lines {
    unsafe { lines(b, &*h.lines) }
}
unsafe fn boolean(b: *mut c_void, o: usize) -> bool {
    unsafe { *field::<bool>(b, o) }
}
unsafe fn integer(b: *mut c_void, o: usize) -> i32 {
    unsafe { *field::<i32>(b, o) }
}
unsafe fn filename(b: *mut c_void, h: &LifecycleHost) -> *mut u8 {
    unsafe { *field(b, h.full_name) }
}
/// # Safety
/// ZeroBlock is writable and buffer encoding is terminated; the metadata trailer remains intact.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_add_encoding(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let encoding = *field::<*const u8>(b, h.encoding);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_directory_flag(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if (h.same_directory)((*m).name, filename(b, h)) {
            (*z).filename[898] |= 4;
        } else {
            (*z).filename[898] &= !4;
        }
    }
}
/// # Safety
/// Header and buffer fields are writable; Native path/stat callbacks do not retain borrowed arrays.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_header_name(
    z: *mut ZeroBlock,
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let full = filename(b, h);
        let name = (*z).filename.as_mut_ptr();
        if full.is_null() {
            *name = 0;
        } else {
            let mut user = [0u8; 40];
            (h.home_replace)(ptr::null_mut(), full, name, 890, true);
            if *name == b'~' {
                let result = (h.username)(user.as_mut_ptr(), 40);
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
            let found = (h.stat)(full, &mut st);
            if found {
                reovim_ml_long_to_bytes(st.seconds, (*z).mtime.as_mut_ptr());
                reovim_ml_long_to_bytes(st.inode as i64, (*z).inode.as_mut_ptr());
            } else {
                reovim_ml_long_to_bytes(0, (*z).mtime.as_mut_ptr());
                reovim_ml_long_to_bytes(0, (*z).inode.as_mut_ptr());
            }
            *field::<i64>(b, h.mtime) = st.seconds;
            *field::<i64>(b, h.mtime_ns) = st.nanos;
            *field::<i64>(b, h.read_time) = st.seconds;
            *field::<i64>(b, h.read_ns) = st.nanos;
            *field::<u64>(b, h.original_size) = st.size;
            *field::<i32>(b, h.original_mode) = st.mode;
        }
        // Native deliberately uses curbuf here, even when updating another buffer.
        reovim_storage_add_encoding(z, *(*h.lines).current, h);
    }
}
/// # Safety
/// Buffer memfile is initialized; updates retain block lock and dirty ordering.
#[unsafe(no_mangle)]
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
            (h.error)(3, b);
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
#[unsafe(no_mangle)]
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
        if *h.command_flags & 0x2000 != 0 {
            *field::<i32>(b, h.swapfile) = 0;
        }
        *field::<bool>(b, h.may_swap) = (*field::<*mut c_void>(b, (*h.window).buf_terminal))
            .is_null()
            && *h.update_count != 0
            && integer(b, h.swapfile) != 0;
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
            reovim_text_strlcpy((*z).version.as_mut_ptr().add(4), *h.version, 6);
            reovim_ml_long_to_bytes(i64::from((*m).page_size), (*z).page_size.as_mut_ptr());
            if !boolean(b, h.spell) {
                (*z).filename[899] = if integer(b, h.changed) != 0 { 0x55 } else { 0 };
                (*z).filename[898] = ((*h.lines).file_format)(b) as u8 + 1;
                reovim_storage_header_name(z, b, h);
                (h.username)((*z).user.as_mut_ptr(), 40);
                (*z).user[39] = 0;
                (h.hostname)((*z).hostname.as_mut_ptr(), 40);
                (*z).hostname[39] = 0;
                reovim_ml_long_to_bytes((h.pid)(), (*z).pid.as_mut_ptr());
            }
            memfile::reovim_mf_put(m, block, true, false, mf(h));
            if !boolean(b, (*h.window).buffer_help) && !boolean(b, h.spell) {
                memfile::reovim_mf_sync(m, 0, mf(h));
            }
            error = 11;
            block = reovim_ml_new_pointer(m, h.lines);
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
                block = reovim_ml_new_data(m, false, 1, h.lines);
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
            (h.error)(error, b);
        }
        memfile::reovim_mf_put(m, block, false, false, mf(h));
        memfile::reovim_mf_close(m, true, mf(h));
        (*l).file = ptr::null_mut();
        0
    }
}
/// # Safety
/// The named buffer owns a memfile; directory discovery may call Native UI/autocommands.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_open_file(
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if m.is_null()
            || (*m).fd >= 0
            || integer(b, h.swapfile) == 0
            || *h.command_flags & 0x2000 != 0
            || !(*field::<*mut c_void>(b, (*h.window).buf_terminal)).is_null()
        {
            return;
        }
        if boolean(b, h.spell) {
            let name = (h.temporary_name)();
            if !name.is_null() {
                memfile::reovim_mf_open_file(m, name, mf(h));
            }
            *field::<bool>(b, h.may_swap) = false;
            return;
        }
        let mut directory = *h.directory;
        let mut found = false;
        while *directory != 0 {
            let name = (h.find_swap)(b, &mut directory, ptr::null_mut(), &mut found);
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
        if **h.directory != 0 && (*m).name.is_null() {
            *h.need_wait = true;
            *h.no_wait += 1;
            (h.error)(4, b);
            *h.no_wait -= 1;
        }
        *field::<bool>(b, h.may_swap) = false;
    }
}
/// # Safety
/// Named buffer memfile and filename allocations remain live through rename/discovery callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_set_name(
    b: *mut c_void,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        if (*m).fd < 0 {
            if *h.update_count != 0 && *h.command_flags & 0x2000 == 0 {
                reovim_storage_open_file(b, h);
            }
            return;
        }
        let mut success = false;
        let mut directory = *h.directory;
        let mut found = false;
        while *directory != 0 {
            let name = (h.find_swap)(b, &mut directory, (*m).name, &mut found);
            if directory.is_null() {
                break;
            }
            if name.is_null() {
                continue;
            }
            if (h.name_compare)(name, (*m).name) == 0 {
                reovim_xfree(name.cast(), (*h.lines).allocation);
                success = true;
                break;
            }
            if (*m).fd >= 0 {
                (mf(h).close)((*m).fd);
                (*m).fd = -1;
            }
            if (h.rename)((*m).name, name) == 0 {
                success = true;
                memfile::reovim_mf_free_names(m, mf(h));
                memfile::reovim_mf_set_names(m, name, mf(h));
                reovim_storage_update_header(b, 1, h);
                break;
            }
            reovim_xfree(name.cast(), (*h.lines).allocation);
        }
        if (*m).fd == -1 {
            (*m).fd = (mf(h).open)((*m).name, mf(h).flags[2], 0);
            if (*m).fd < 0 {
                (h.error)(1, b);
                return;
            }
            (mf(h).cloexec)((*m).fd);
        }
        if !success {
            (h.error)(2, b);
        }
    }
}
/// # Safety
/// Live buffer owns its memline allocations and does not retain borrowed text after closure.
#[unsafe(no_mangle)]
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
        memfile::reovim_mf_close((*l).file, delete != 0, mf(h));
        if (*l).number != 0 && (*l).flags & (2 | 16) != 0 {
            reovim_xfree((*l).text.cast(), (*h.lines).allocation);
        }
        reovim_xfree((*l).stack.cast(), (*h.lines).allocation);
        reovim_xfree((*l).chunks.cast(), (*h.lines).allocation);
        (*l).chunks = ptr::null_mut();
        (*l).file = ptr::null_mut();
        *field::<i32>(b, h.flags) &= !1;
    }
}
/// # Safety
/// Native buffer chain is live; callbacks preserve its traversal contract and next is read after each call.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_all(
    mode: i32,
    delete: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        let mut b = *w.first_buffer;
        while !b.is_null() {
            match mode {
                0 => {
                    if integer(b, h.readonly) == 0 || integer(b, h.changed) != 0 {
                        reovim_storage_open_file(b, h);
                    }
                }
                1 => reovim_storage_close(b, i32::from(delete), h),
                _ => {
                    if !crate::storage::undo::reovim_undo_buffer_changed(b, h.undo) {
                        reovim_storage_close(b, 1, h);
                    }
                }
            };
            b = *field(b, w.buffer_next);
        }
        if mode == 1 {
            (h.delete_wordlist)();
            (h.delete_tempdir)();
        }
    }
}
/// # Safety
/// Current-buffer globals and message-silent state remain live across swap dialog callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_check_swap(
    newfile: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let saved = *h.silent;
        *h.silent = 0;
        let b = *(*h.lines).current;
        if boolean(b, h.may_swap) && (integer(b, h.readonly) == 0 || !newfile) {
            reovim_storage_open_file(b, h);
        }
        *h.silent = saved;
    }
}
/// # Safety
/// Buffer memfile and translation maps obey preservation contracts; interrupt state is restored with OR.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_preserve(
    b: *mut c_void,
    message: bool,
    fsync: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let m = (*line_state(b, h)).file;
        let saved = *mf(h).interrupt;
        if m.is_null() || (*m).name.is_null() {
            if message {
                (h.error)(5, b);
            }
            return;
        }
        *mf(h).interrupt = false;
        reovim_ml_flush(b, false, h.lines);
        reovim_ml_find(b, 0, 2, h.lines);
        let sync_flags = 1 | if fsync { 4 } else { 0 };
        let mut status = memfile::reovim_mf_sync(m, sync_flags, mf(h));
        (*line_state(b, h)).top = 0;
        if memfile::reovim_mf_need_translation(m) && !*mf(h).interrupt {
            let mut n = 1;
            let mut failed = false;
            while memfile::reovim_mf_need_translation(m) && n <= (*line_state(b, h)).count {
                if reovim_ml_find(b, n, 0x13, h.lines).is_null() {
                    status = 0;
                    failed = true;
                    break;
                }
                n = (*line_state(b, h)).high + 1;
            }
            if !failed {
                reovim_ml_find(b, 0, 2, h.lines);
                if memfile::reovim_mf_sync(m, sync_flags, mf(h)) == 0 {
                    status = 0;
                }
                (*line_state(b, h)).top = 0;
            }
        }
        *mf(h).interrupt |= saved;
        if message {
            (h.error)(if status == 1 { 6 } else { 7 }, b);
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_sync_all(
    check_file: i32,
    check_char: i32,
    fsync: bool,
    host: *const LifecycleHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        let mut b = *w.first_buffer;
        while !b.is_null() {
            let m = (*line_state(b, h)).file;
            if !m.is_null() && !(*m).name.is_null() {
                reovim_ml_flush(b, false, h.lines);
                reovim_ml_find(b, 0, 2, h.lines);
                if crate::storage::undo::reovim_undo_buffer_changed(b, h.undo)
                    && check_file != 0
                    && memfile::reovim_mf_need_translation((*line_state(b, h)).file)
                    && !filename(b, h).is_null()
                {
                    let mut st = FileStat::default();
                    if !(h.stat)(filename(b, h), &mut st)
                        || st.seconds != *field::<i64>(b, h.read_time)
                        || st.nanos != *field::<i64>(b, h.read_ns)
                        || st.size != *field::<u64>(b, h.original_size)
                    {
                        reovim_storage_preserve(b, false, fsync, h);
                        *h.did_check = false;
                        *h.need_check = true;
                    }
                }
                if (*(*line_state(b, h)).file).dirty == 1 {
                    let flags = if check_char != 0 { 2 } else { 0 }
                        | if fsync && crate::storage::undo::reovim_undo_buffer_changed(b, h.undo) {
                            4
                        } else {
                            0
                        };
                    memfile::reovim_mf_sync((*line_state(b, h)).file, flags, mf(h));
                    if check_char != 0 && (mf(h).char_available)() {
                        break;
                    }
                }
            }
            b = *field(b, w.buffer_next);
        }
    }
}
/// # Safety
/// Header's map block is looked up without changing its lock state or hash order.
#[unsafe(no_mangle)]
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
        (*z).filename[899] = if integer(b, h.changed) != 0 { 0x55 } else { 0 };
        (*z).filename[898] = ((*z).filename[898] & !3) | (((*h.lines).file_format)(b) + 1) as u8;
        reovim_storage_add_encoding(z, b, h);
        (*block).flags |= 1;
        memfile::reovim_mf_sync(m, 8, mf(h));
    }
}
/// # Safety
/// Current window/buffer cursor contracts hold; cursor callbacks may access the current Native state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_storage_goto_byte(count: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        let mut offset = count;
        reovim_ml_flush(*(*h.lines).current, false, h.lines);
        (h.set_mark)();
        if offset != 0 {
            offset -= 1;
        }
        let n = reovim_ml_find_offset(*(*h.lines).current, 0, &mut offset, false, h.lines);
        let win = *w.current_win;
        if n < 1 {
            (*field::<Position>(win, w.win_cursor)).line =
                (*line_state(*(*h.lines).current, h)).count;
            *field::<i32>(win, w.win_curswant) = i32::MAX;
            (h.advance)(win, i32::MAX);
        } else {
            field::<Position>(win, w.win_cursor).write(Position {
                line: n,
                col: offset,
                extra: 0,
            });
            *field::<i32>(win, w.win_set_curswant) = 1;
        }
        crate::cursor::reovim_check_cursor(*w.current_win, (*(*w.mouse).viewport).cursor);
        (h.adjust_cursor)();
    }
}
/// # Safety
/// Directory end is a writable trailing separator; path callbacks allocate owned terminated names.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_percent_name(
    directory: *mut u8,
    end: *mut u8,
    name: *const u8,
    host: *const LifecycleHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let full = (h.fix_name)(if name.is_null() {
            c"".as_ptr().cast()
        } else {
            name
        });
        if full.is_null() {
            return ptr::null_mut();
        }
        let copy = reovim_xstrdup(full, (*h.lines).allocation);
        let mut p = copy;
        while *p != 0 {
            if (h.path_separator)(i32::from(*p)) {
                *p = b'%';
            }
            p = p.add(crate::utf8::reovim_utf_ptr2len(p) as usize);
        }
        *end.sub(1) = 0;
        let result = (h.concat)(directory, copy, true);
        reovim_xfree(copy.cast(), (*h.lines).allocation);
        reovim_xfree(full.cast(), (*h.lines).allocation);
        result
    }
}
/// # Safety
/// Filename and directory are writable terminated strings; temporary tail mutation is restored before callbacks reuse it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_file_in_directory(
    name: *mut u8,
    directory: *mut u8,
    host: *const LifecycleHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let tail = (h.path_tail)(name);
        if *directory == b'.' && *directory.add(1) == 0 {
            return reovim_xstrdup(name, (*h.lines).allocation);
        }
        if *directory == b'.' && (h.path_separator)(i32::from(*directory.add(1))) {
            if tail == name {
                return (h.concat)(directory.add(2), tail, true);
            }
            let saved = *tail;
            *tail = 0;
            let temporary = (h.concat)(name, directory.add(2), true);
            *tail = saved;
            let result = (h.concat)(temporary, tail, true);
            reovim_xfree(temporary.cast(), (*h.lines).allocation);
            result
        } else {
            (h.concat)(directory, tail, true)
        }
    }
}
/// # Safety
/// Names are terminated; full-path callback writes at most the Native MAXPATHL buffer capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_compare_inode(
    current: *mut u8,
    swap: *mut u8,
    inode: i64,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        let mut st = FileStat::default();
        let ic = if (h.stat)(current, &mut st) {
            st.inode
        } else {
            0
        };
        let is = if (h.stat)(swap, &mut st) {
            st.inode
        } else {
            inode as u64
        };
        if ic != 0 && is != 0 {
            return ic != is;
        }
        let mut c = [0u8; 4096];
        let mut s = [0u8; 4096];
        let mut c_heap = ptr::null_mut::<u8>();
        let mut s_heap = ptr::null_mut::<u8>();
        if h.path_capacity > 4096 {
            c_heap =
                crate::allocation::reovim_xmalloc(h.path_capacity, (*h.lines).allocation).cast();
            s_heap =
                crate::allocation::reovim_xmalloc(h.path_capacity, (*h.lines).allocation).cast();
        }
        let cp = if c_heap.is_null() {
            c.as_mut_ptr()
        } else {
            c_heap
        };
        let sp = if s_heap.is_null() {
            s.as_mut_ptr()
        } else {
            s_heap
        };
        let rc = (h.full_path)(current, cp, h.path_capacity, true);
        let rs = (h.full_path)(swap, sp, h.path_capacity, true);
        let result = if rc == 1 && rs == 1 {
            core::ffi::CStr::from_ptr(cp.cast()) != core::ffi::CStr::from_ptr(sp.cast())
        } else if is == 0 && ic == 0 && rc == 0 && rs == 0 {
            core::ffi::CStr::from_ptr(current.cast()) != core::ffi::CStr::from_ptr(swap.cast())
        } else {
            true
        };
        reovim_xfree(c_heap.cast(), (*h.lines).allocation);
        reovim_xfree(s_heap.cast(), (*h.lines).allocation);
        result
    }
}
/// # Safety
/// Header PID bytes and swap filename are readable; the stat/time callbacks preserve Native timestamp units.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_process_running(
    z: *const ZeroBlock,
    name: *const u8,
    host: *const LifecycleHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut st = FileStat::default();
        let mut uptime = 0f64;
        if (h.stat)(name, &mut st)
            && (h.uptime)(&mut uptime) == 0
            && (st.seconds as u64) < (h.time)().wrapping_sub(uptime as u64)
        {
            return 0;
        }
        let pid = reovim_ml_bytes_to_long((*z).pid.as_ptr()) as i32;
        if (h.process_running)(pid) { pid } else { 0 }
    }
}
/// # Safety
/// Path is terminated; file callbacks read exactly the fixed header and close every successful open.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_storage_swap_unchanged(
    name: *mut u8,
    host: *const LifecycleHost,
) -> bool {
    unsafe {
        let h = &*host;
        if !(h.exists)(name) {
            return false;
        }
        let fd = (mf(h).open)(name, h.readonly_flag, 0);
        if fd < 0 {
            return false;
        }
        let mut zero = mem::MaybeUninit::<ZeroBlock>::uninit();
        if (mf(h).read)(fd, zero.as_mut_ptr().cast(), mem::size_of::<ZeroBlock>())
            != mem::size_of::<ZeroBlock>() as isize
        {
            (mf(h).close)(fd);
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
            (h.hostname)(hostname.as_mut_ptr(), 40);
            hostname[39] = 0;
            z.hostname[39] = 0;
            if (h.compare_case)(z.hostname.as_ptr(), hostname.as_ptr()) != 0 {
                result = false;
            }
        }
        if reovim_ml_bytes_to_long(z.pid.as_ptr()) == 0
            || reovim_storage_process_running(&z, name, h) != 0
        {
            result = false;
        }
        (mf(h).close)(fd);
        result
    }
}
