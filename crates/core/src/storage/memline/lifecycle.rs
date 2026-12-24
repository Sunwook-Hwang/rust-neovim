//! Swap-file lifecycle and portable header fields compose the Rust block tree.
use super::*;
use crate::allocation::reovim_xstrdup;
use core::ffi::CStr;
use reovim_base::text::option_parts;
use reovim_base::typed_refs::{
    FieldOffset, LiveBuffer, LiveBufferMut, LiveMemfile, MemfileTag, buf,
    memfile as memfile_fields, win,
};
use std::os::unix::ffi::OsStrExt;
#[repr(C)]
#[derive(Default)]
pub struct FileStat {
    pub seconds: i64,
    pub nanos: i64,
    pub size: u64,
    pub inode: u64,
    pub mode: i32,
}
/// `MAXPATHL`.
pub(crate) const PATH_CAPACITY: usize = 4096;

#[inline(always)]
pub(crate) fn version() -> *const *mut u8 {
    crate::value::abi_types::Versions.get().cast_const().cast()
}
use lines as line_state;

#[inline]
fn nul_terminated_prefix(bytes: &[u8]) -> &[u8] {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..len]
}

#[inline]
fn copy_cstr_truncated(dst: &mut [u8], src: &[u8]) {
    let Some(max_copy) = dst.len().checked_sub(1) else {
        return;
    };
    let copy_len = src.len().min(max_copy);
    dst[..copy_len].copy_from_slice(&src[..copy_len]);
    dst[copy_len] = 0;
}

#[inline]
fn replace_pathseps_with_percent(bytes: &mut [u8]) {
    let len = nul_terminated_prefix(bytes).len();
    let mut i = 0;
    while i < len {
        let step = reovim_base::utf8::byte_length_slice(&bytes[i..len]).max(1);
        if crate::paths::native::is_pathsep(i32::from(bytes[i])) {
            bytes[i] = b'%';
        }
        i += step;
    }
}

#[inline]
fn set_encoding_trailer(filename: &mut [u8; 900], encoding: &[u8]) {
    let name_len = nul_terminated_prefix(filename).len();
    let len = encoding.len();
    if name_len + len + 1 > 898 {
        filename[898] &= !8;
    } else {
        let start = 898 - len;
        filename[start..898].copy_from_slice(encoding);
        filename[start - 1] = 0;
        filename[898] |= 8;
    }
}

#[inline]
fn set_directory_flag(filename: &mut [u8; 900], same_dir: bool) {
    if same_dir {
        filename[898] |= 4;
    } else {
        filename[898] &= !4;
    }
}

#[inline]
fn insert_tilde_username(filename: &mut [u8; 900], user: &[u8]) -> bool {
    let name_len = nul_terminated_prefix(filename).len();
    let user_len = user.len();
    if user_len + name_len > 889 {
        return false;
    }
    filename.copy_within(1..1 + name_len, user_len + 1);
    filename[1..1 + user_len].copy_from_slice(user);
    true
}

#[inline]
fn init_zero_block_magic(z: &mut ZeroBlock) {
    z.id = *b"b0";
    z.magic_long = 0x30313233;
    z.magic_int = 0x20212223;
    z.magic_short = 0x1213;
    z.magic_char = 0x55;
    z.version[..4].copy_from_slice(b"VIM ");
}

#[inline]
fn set_dirty_and_fileformat(
    filename: &mut [u8; 900],
    changed: bool,
    fileformat: i32,
    preserve_upper_flags: bool,
) {
    filename[899] = if changed { 0x55 } else { 0 };
    let ff_bits = (fileformat + 1) as u8;
    filename[898] = if preserve_upper_flags {
        (filename[898] & !3) | ff_bits
    } else {
        ff_bits
    };
}

#[inline]
fn preserve_sync_flags(before_write: bool, fsync: bool, has_negative: bool) -> (i32, i32) {
    let barrier = if before_write {
        memfile::MFS_BARRIER
    } else {
        0
    };
    let flush_first_pass = fsync && (!before_write || !has_negative);
    let pass1_flags = 1 | barrier | if flush_first_pass { 4 } else { 0 };
    let pass2_flags = 1 | barrier | if fsync { 4 } else { 0 };
    (pass1_flags, pass2_flags)
}

#[inline]
fn sync_all_flags(check_char: bool, fsync: bool, changed: bool) -> i32 {
    (if check_char { 2 } else { 0 }) | if fsync && changed { 4 } else { 0 }
}

#[inline]
fn stat_matches_recorded(
    st: &FileStat,
    mtime_read: i64,
    mtime_read_ns: i64,
    orig_size: u64,
) -> bool {
    st.seconds == mtime_read && st.nanos == mtime_read_ns && st.size == orig_size
}

pub(super) fn reovim_storage_add_encoding(zero: &mut ZeroBlock, buf_ref: LiveBuffer<'_>) {
    set_encoding_trailer(
        &mut zero.filename,
        buf_ref.read_cstr_bytes(buf::FILEENCODING),
    );
}
pub(super) fn reovim_storage_directory_flag(zero: &mut ZeroBlock, buf_ref: LiveBuffer<'_>) {
    let mf_name = buf_ref
        .read_linked::<MemfileTag>(buf::MEMFILE)
        .map_or(ptr::null_mut(), |mf| mf.read(memfile_fields::FNAME));
    let full_name = buf_ref.read(buf::FULL_NAME);
    // SAFETY: `mf_name` and `full_name` are null or valid NUL-terminated paths from live buffer/memfile fields.
    let same_dir = unsafe { super::native::same_directory(mf_name, full_name) };
    set_directory_flag(&mut zero.filename, same_dir);
}
pub(super) fn reovim_storage_header_name(zero: &mut ZeroBlock, buf_mut: &mut LiveBufferMut<'_>) {
    let full = buf_mut.read(buf::FULL_NAME);
    if full.is_null() {
        zero.filename[0] = 0;
    } else {
        let mut user = [0u8; 40];
        let st_opt = std::ffi::CString::new(buf_mut.read_cstr_bytes(buf::FULL_NAME))
            .ok()
            .as_deref()
            .and_then(super::native::storage_stat);
        // SAFETY: `full` is non-null and NUL-terminated; `zero.filename` and `user` provide writable byte buffers.
        let get_user_res = unsafe {
            super::native::home_replace(
                ptr::null_mut(),
                full,
                zero.filename.as_mut_ptr(),
                890,
                true,
            );
            if zero.filename[0] == b'~' {
                super::native::os_get_username(user.as_mut_ptr(), 40)
            } else {
                1
            }
        };
        if zero.filename[0] == b'~'
            && (get_user_res == 0
                || !insert_tilde_username(&mut zero.filename, nul_terminated_prefix(&user)))
        {
            copy_cstr_truncated(
                &mut zero.filename[..890],
                buf_mut.read_cstr_bytes(buf::FULL_NAME),
            );
        }
        let st = st_opt.unwrap_or_default();
        zero.mtime = long_to_le4(st.seconds);
        zero.inode = long_to_le4(st.inode as i64);
        buf_mut.write(buf::MTIME, st.seconds);
        buf_mut.write(buf::MTIME_NS, st.nanos);
        buf_mut.write(buf::MTIME_READ, st.seconds);
        buf_mut.write(buf::MTIME_READ_NS, st.nanos);
        buf_mut.write(buf::ORIG_SIZE, st.size);
        buf_mut.write(buf::ORIG_MODE, st.mode);
    }
    // Native deliberately uses curbuf here, even when updating another buffer.
    let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
    reovim_storage_add_encoding(zero, cur_buf);
}
/// Typed header update selector for block 0 (`ml_upd_block0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderUpdateKind {
    HeaderName,
    DirectoryFlag,
}

impl HeaderUpdateKind {
    #[inline]
    pub(super) const fn from_raw(what: i32) -> Self {
        if what == 0 {
            Self::HeaderName
        } else {
            Self::DirectoryFlag
        }
    }
}

/// Typed buffer-list sweep action (`ml_open_files` / `ml_close_all` / `ml_close_notmod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BufferSweepMode {
    OpenFiles,
    CloseAll { delete: bool },
    CloseUnmodified,
}

impl BufferSweepMode {
    #[inline]
    pub(super) const fn from_raw(mode: i32, delete: bool) -> Self {
        match mode {
            0 => Self::OpenFiles,
            1 => Self::CloseAll { delete },
            _ => Self::CloseUnmodified,
        }
    }
}

/// # Safety
/// Buffer memfile is initialized; updates retain block lock and dirty ordering.
pub unsafe extern "C-unwind" fn reovim_storage_update_header(b: *mut c_void, what: i32) {
    // SAFETY: Caller passes a live `buf_T` with an initialized memline.
    unsafe {
        let Some(mut buf_mut) = LiveBufferMut::from_raw(b) else {
            return;
        };
        let m = buf_mut.read(buf::MEMFILE).cast::<memfile::MemFile>();
        if m.is_null() {
            return;
        }
        let block = memfile::reovim_mf_get(m, 0, 1);
        if block.is_null() {
            return;
        }
        let zero = &mut *(*block).data.cast::<ZeroBlock>();
        if zero.id != *b"b0" {
            super::native::storage_error(super::native::StorageError::Block0Missing);
        } else {
            match HeaderUpdateKind::from_raw(what) {
                HeaderUpdateKind::HeaderName => reovim_storage_header_name(zero, &mut buf_mut),
                HeaderUpdateKind::DirectoryFlag => {
                    reovim_storage_directory_flag(zero, buf_mut.as_ref());
                }
            }
        }
        memfile::reovim_mf_put(m, block, true, false);
    }
}
/// # Safety
/// Live buffer can receive a new memline; allocated blocks have at least one Native page.
pub unsafe extern "C-unwind" fn reovim_storage_open(b: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live writable `buf_T` on the main thread.
    unsafe {
        let mut buf_mut = LiveBufferMut::from_raw(b).expect("live buffer");
        let l = &mut *line_state(b);
        l.capacity = 0;
        l.stack = ptr::null_mut();
        l.top = 0;
        l.locked = ptr::null_mut();
        l.number = 0;
        l.byte_offset = 0;
        l.chunks = None;
        l.chunk_count = 0;
        if crate::value::window::host::command_flags_val() & 0x2000 != 0 {
            buf_mut.write(buf::SWAPFILE, 0);
        }
        let may_swap = buf_mut.read(buf::TERMINAL).is_null()
            && reovim_base::option_values::UPDATECOUNT.get() != 0
            && buf_mut.read(buf::SWAPFILE) != 0;
        buf_mut.write(buf::MAY_SWAP, may_swap);
        let m = memfile::reovim_mf_open(ptr::null_mut(), 0);
        if m.is_null() {
            l.file = ptr::null_mut();
            return 0;
        }
        l.file = m;
        l.open_without_lines();
        let mut block = memfile::reovim_mf_new(m, false, 1);
        let mut missing_block: u8 = 0;
        let mut failed = (*block).number != 0;
        if !failed {
            let z = &mut *(*block).data.cast::<ZeroBlock>();
            init_zero_block_magic(z);
            let ver = CStr::from_ptr((*version()).cast()).to_bytes();
            copy_cstr_truncated(&mut z.version[4..], ver);
            z.page_size = long_to_le4(i64::from((*m).page_size));
            let is_spell = buf_mut.read(buf::SPELL);
            if !is_spell {
                set_dirty_and_fileformat(
                    &mut z.filename,
                    buf_mut.read(buf::CHANGED) != 0,
                    crate::options::option_retired::c_get_fileformat(b),
                    false,
                );
                reovim_storage_header_name(z, &mut buf_mut);
                super::native::os_get_username(z.user.as_mut_ptr(), 40);
                z.user[39] = 0;
                reovim_base::environment_identity::write_hostname(&mut z.hostname);
                z.hostname[39] = 0;
                z.pid = long_to_le4(reovim_base::environment_identity::os_get_pid());
            }
            memfile::reovim_mf_put(m, block, true, false);
            if !buf_mut.read(buf::HELP) && !is_spell {
                memfile::reovim_mf_sync(m, 0);
            }
            missing_block = 1;
            block = reovim_ml_new_pointer(m);
            assert!(!block.is_null());
            failed = (*block).number != 1;
            if !failed {
                let p = &mut *(*block).data.cast::<PointerBlock>();
                p.count = 1;
                entries(p).write(Entry {
                    number: 2,
                    count: 1,
                    old_line: 1,
                    pages: 1,
                });
                memfile::reovim_mf_put(m, block, true, false);
                missing_block = 2;
                block = reovim_ml_new_data(m, false, 1);
                failed = (*block).number != 2;
                if !failed {
                    let d_ptr = (*block).data.cast::<DataBlock>();
                    let d = &mut *d_ptr;
                    d.start -= 1;
                    *indices(d_ptr) = d.start;
                    d.free -= 5;
                    d.count = 1;
                    *d_ptr.cast::<u8>().add(d.start as usize) = 0;
                    return 1;
                }
            }
        }
        if failed {
            super::native::storage_error(super::native::StorageError::BlockMissing(missing_block));
        }
        memfile::reovim_mf_put(m, block, false, false);
        memfile::reovim_mf_close(m, true);
        (*line_state(b)).file = ptr::null_mut();
        0
    }
}
/// How many names another editor may take from under one buffer before the next directory is tried.
const SWAP_RACES: u32 = 100;

fn open_file(buf_mut: &mut LiveBufferMut<'_>) {
    let b = buf_mut.as_ptr();
    // SAFETY: `buf_mut` guarantees a live writable `buf_T` owning a memfile on the main thread.
    unsafe {
        let m = buf_mut.read(buf::MEMFILE).cast::<memfile::MemFile>();
        if m.is_null()
            || (*m).fd >= 0
            || buf_mut.read(buf::SWAPFILE) == 0
            || crate::value::window::host::command_flags_val() & 0x2000 != 0
            || !buf_mut.read(buf::TERMINAL).is_null()
        {
            return;
        }
        if buf_mut.read(buf::SPELL) {
            let name = super::native::vim_tempname();
            if !name.is_null() {
                memfile::reovim_mf_open_file(m, name);
            }
            buf_mut.write(buf::MAY_SWAP, false);
            return;
        }
        let directory = reovim_base::option_values::DIRECTORY.read();
        let mut directories = option_parts(directory.to_bytes());
        let mut found = false;
        let mut lost_races = 0;
        while !directories.rest().is_empty() {
            let same_directory = directories.clone();
            let name = super::native::find_swap_name(buf_mut, &mut directories, None, &mut found);
            if name.is_null() {
                continue;
            }
            let created = memfile::reovim_mf_open_file(m, name) == 1;
            if !created && memfile::swap_name_taken(&*m) && lost_races < SWAP_RACES {
                // Another editor was quicker with this name. nvim goes on to the next directory and
                // stays without a swap file when there is none; the next name here is as good.
                lost_races += 1;
                directories = same_directory;
                continue;
            }
            if created {
                reovim_storage::large_file::reset_swap(buf_mut.as_ref());
                (*m).dirty = 2;
                reovim_storage_update_header(b, 1);
                if memfile::reovim_mf_sync(m, 8) == 1 {
                    memfile::reovim_mf_set_dirty(m);
                    break;
                }
                memfile::reovim_mf_close_file(b, false);
            }
        }
        if reovim_base::option_values::DIRECTORY.first_byte() != 0 && (*m).name.is_null() {
            reovim_base::editor_globals::set_need_wait_return(true);
            reovim_base::editor_globals::adjust_no_wait_return(1);
            super::native::storage_error(super::native::StorageError::UnableToOpen(
                buf_mut.as_ref(),
            ));
            reovim_base::editor_globals::adjust_no_wait_return(-1);
        }
        buf_mut.write(buf::MAY_SWAP, false);
    }
}
/// # Safety
/// The named buffer owns a memfile; directory discovery may call Native UI/autocommands.
pub unsafe extern "C-unwind" fn reovim_storage_open_file(b: *mut c_void) {
    // SAFETY: Caller passes a live writable `buf_T` on the main thread.
    if let Some(mut buf_mut) = unsafe { LiveBufferMut::from_raw(b) } {
        open_file(&mut buf_mut);
    }
}
/// # Safety
/// Named buffer memfile and filename allocations remain live through rename/discovery callbacks.
pub unsafe extern "C-unwind" fn reovim_storage_set_name(b: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T` owning its memfile on the main thread.
    unsafe {
        let mut buf_mut = LiveBufferMut::from_raw(b).expect("live buffer");
        let m = buf_mut.read(buf::MEMFILE).cast::<memfile::MemFile>();
        if (*m).fd < 0 {
            if reovim_base::option_values::UPDATECOUNT.get() != 0
                && crate::value::window::host::command_flags_val() & 0x2000 == 0
            {
                open_file(&mut buf_mut);
            }
            return;
        }
        let mut success = false;
        let directory = reovim_base::option_values::DIRECTORY.read();
        let mut directories = option_parts(directory.to_bytes());
        let mut found = false;
        while !directories.rest().is_empty() {
            let old_cstr =
                (!(*m).name.is_null()).then(|| core::ffi::CStr::from_ptr((*m).name.cast()));
            let name =
                super::native::find_swap_name(&mut buf_mut, &mut directories, old_cstr, &mut found);
            if name.is_null() {
                continue;
            }
            if super::native::path_fnamecmp(name, (*m).name) == 0 {
                reovim_xfree(name.cast());
                success = true;
                break;
            }
            if (*m).fd >= 0 {
                crate::ffi::libc_ext::close((*m).fd);
                (*m).fd = -1;
            }
            if super::native::vim_rename((*m).name, name) == 0 {
                success = true;
                memfile::reovim_mf_free_names(m);
                memfile::reovim_mf_set_names(m, name);
                reovim_storage_update_header(b, 1);
                break;
            }
            reovim_xfree(name.cast());
        }
        if (*m).fd == -1 {
            (*m).fd =
                crate::filesystem::descriptors::reovim_os_open((*m).name, memfile::flags()[2], 0);
            if (*m).fd < 0 {
                super::native::storage_error(super::native::StorageError::LostSwapFile);
                return;
            }
            crate::filesystem::descriptors::os_set_cloexec((*m).fd);
        }
        if !success {
            super::native::storage_error(super::native::StorageError::RenameFailed);
        }
    }
}
/// # Safety
/// Live buffer owns its memline allocations and does not retain borrowed text after closure.
pub unsafe extern "C-unwind" fn reovim_storage_close(b: *mut c_void, delete: i32) {
    // SAFETY: Caller passes a live writable `buf_T` owning its memline.
    unsafe {
        let mut buf_mut = LiveBufferMut::from_raw(b).expect("live buffer");
        let l = &mut *line_state(b);
        if l.file.is_null() {
            return;
        }
        reovim_storage::large_file::detach(b);
        memfile::reovim_mf_close(l.file, delete != 0);
        if l.number != 0 && l.cache_is(CacheFlags::OWNED) {
            reovim_xfree(l.text.cast());
        }
        reovim_xfree(l.stack.cast());
        l.chunks = None;
        l.file = ptr::null_mut();
        let flags = buf_mut.read(buf::FLAGS);
        buf_mut.write(buf::FLAGS, flags & !1);
    }
}
pub fn reovim_storage_all(mode: i32, delete: bool) {
    let sweep = BufferSweepMode::from_raw(mode, delete);
    // SAFETY: Called on the main thread while traversing the live buffer list.
    unsafe {
        for buf_ref in crate::value::window::host::buffers_live_iter() {
            let b = buf_ref.as_ptr();
            match sweep {
                BufferSweepMode::OpenFiles => {
                    if buf_ref.read(buf::READONLY) == 0 || buf_ref.read(buf::CHANGED) != 0 {
                        reovim_storage_open_file(b);
                    }
                }
                BufferSweepMode::CloseAll { delete } => reovim_storage_close(b, i32::from(delete)),
                BufferSweepMode::CloseUnmodified => {
                    if !crate::value::window::host::is_buffer_changed(buf_ref) {
                        reovim_storage_close(b, 1);
                    }
                }
            };
        }
        if matches!(sweep, BufferSweepMode::CloseAll { .. }) {
            super::native::spell_delete_wordlist();
        }
    }
    if matches!(sweep, BufferSweepMode::CloseAll { .. }) {
        super::native::vim_deltempdir();
    }
}
pub fn reovim_storage_check_swap(newfile: bool) {
    let saved = reovim_base::editor_globals::msg_silent();
    reovim_base::editor_globals::set_msg_silent(0);
    let mut buf_mut = crate::value::window::host::curbuf_live_mut().expect("live curbuf");
    if buf_mut.read(buf::MAY_SWAP) && (buf_mut.read(buf::READONLY) == 0 || !newfile) {
        open_file(&mut buf_mut);
    }
    reovim_base::editor_globals::set_msg_silent(saved);
}
/// # Safety
/// Buffer memfile and translation maps obey preservation contracts; interrupt state is restored with OR.
pub unsafe extern "C-unwind" fn reovim_storage_preserve(
    b: *mut c_void,
    message: bool,
    fsync: bool,
) {
    // SAFETY: Caller passes a live `buf_T` (or null) on the editor main thread.
    if let Some(live) = unsafe { LiveBuffer::from_raw(b) } {
        preserve(live, message, fsync, false);
    }
}

pub(crate) fn preserve_before_write(b: LiveBuffer<'_>, fsync: bool) {
    preserve(b, false, fsync, true);
}

const MEMFILE_PAGE_SIZE: FieldOffset<MemfileTag, u32> =
    FieldOffset::new(core::mem::offset_of!(memfile::MemFile, page_size));

/// Writes the text of a buffer with a `LargeFileStore` to its swap file and returns the number of
/// blocks in it. Returns `None` if that failed or `stop` interrupted it: the swap file then still
/// holds the previous complete text, and the next call continues the work.
///
/// With `embed` recovery no longer needs the original file.
fn sync_large_file(
    buf: LiveBuffer<'_>,
    mf: LiveMemfile<'_>,
    embed: bool,
    mut stop: impl FnMut() -> bool,
) -> Option<i64> {
    use reovim_storage::large_file::{SwapStep, sync_swap_step};
    let page = mf.read(MEMFILE_PAGE_SIZE) as usize;
    let interrupted = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    let step = loop {
        let name = std::ffi::OsStr::from_bytes(mf.read_cstr_bytes(memfile_fields::FNAME));
        let step = sync_swap_step(buf, name.as_ref(), page, embed);
        if step != SwapStep::More || stop() || reovim_base::editor_globals::got_int() {
            break step;
        }
    };
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | interrupted);
    match step {
        SwapStep::Done(blocks) => {
            memfile::report_write_result(true);
            Some(blocks)
        }
        SwapStep::Failed => {
            memfile::report_write_result(false);
            None
        }
        SwapStep::More => None,
    }
}

fn preserve(live_b: LiveBuffer<'_>, message: bool, fsync: bool, before_write: bool) {
    let b = live_b.as_ptr();
    // SAFETY: `live_b` is a live `buf_T` with an initialized memline on the main thread.
    unsafe {
        let m = live_b.read(buf::MEMFILE).cast::<memfile::MemFile>();
        let saved = reovim_base::editor_globals::got_int();
        if m.is_null() || (*m).name.is_null() {
            if message {
                super::native::storage_error(super::native::StorageError::CannotPreserve);
            }
            return;
        }
        reovim_base::editor_globals::set_got_int(false);
        reovim_ml_flush(b, false);
        if reovim_storage::large_file::is_active(live_b) {
            let (_, flags) = preserve_sync_flags(before_write, fsync, false);
            let blocks = live_b
                .read_linked::<MemfileTag>(buf::MEMFILE)
                .and_then(|mf| {
                    sync_large_file(live_b, mf, true, || {
                        super::native::line_breakcheck();
                        false
                    })
                });
            let done = blocks.is_some_and(|blocks| {
                (*m).infile = (*m).infile.max(blocks);
                memfile::reovim_mf_sync(m, flags) == 1
            });
            reovim_base::editor_globals::set_got_int(
                reovim_base::editor_globals::got_int() | saved,
            );
            if message {
                super::native::storage_error(if done {
                    super::native::StorageError::FilePreserved
                } else {
                    super::native::StorageError::PreserveFailed
                });
            }
            return;
        }
        reovim_ml_find(b, 0, 2);
        // The target file flush can cover a swap barrier only along the write path.
        let (pass1_flags, pass2_flags) =
            preserve_sync_flags(before_write, fsync, (*m).negative != 0);
        let mut status = memfile::reovim_mf_sync(m, pass1_flags);
        (*line_state(b)).top = 0;
        if memfile::reovim_mf_need_translation(m) && !reovim_base::editor_globals::got_int() {
            let mut n = 1;
            let mut failed = false;
            while memfile::reovim_mf_need_translation(m) && n <= live_b.line_count() {
                if reovim_ml_find(b, n, 0x13).is_null() {
                    status = 0;
                    failed = true;
                    break;
                }
                n = (*line_state(b)).high + 1;
            }
            if !failed {
                reovim_ml_find(b, 0, 2);
                if memfile::reovim_mf_sync(m, pass2_flags) == 0 {
                    status = 0;
                }
                (*line_state(b)).top = 0;
            }
        }
        reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | saved);
        if message {
            super::native::storage_error(if status == 1 {
                super::native::StorageError::FilePreserved
            } else {
                super::native::StorageError::PreserveFailed
            });
        }
    }
}
pub(crate) fn close_all(delete_files: bool) {
    reovim_storage_all(1, delete_files);
}

pub(crate) fn close_notmod() {
    reovim_storage_all(2, true);
}

pub(crate) use reovim_storage_sync_all as sync_all;

/// # Safety
/// Native buffers, file metadata and polling callbacks remain live throughout the ordered traversal.
pub unsafe extern "C-unwind" fn reovim_storage_sync_all(
    check_file: i32,
    check_char: i32,
    fsync: bool,
) {
    // SAFETY: Called on the main thread while traversing the live buffer list.
    unsafe {
        for buf_ref in crate::value::window::host::buffers_live_iter() {
            let b = buf_ref.as_ptr();
            let Some(mf) = buf_ref.read_linked::<MemfileTag>(buf::MEMFILE) else {
                continue;
            };
            if mf.read(memfile_fields::FNAME).is_null() {
                continue;
            }
            let m = mf.as_ptr().cast::<memfile::MemFile>();
            reovim_ml_flush(b, false);
            reovim_ml_find(b, 0, 2);
            let has_full_name = !buf_ref.read(buf::FULL_NAME).is_null();
            if crate::value::window::host::is_buffer_changed(buf_ref)
                && check_file != 0
                && (memfile::reovim_mf_need_translation(m)
                    || reovim_storage::large_file::swap_needs_original(buf_ref))
                && has_full_name
                && std::ffi::CString::new(buf_ref.read_cstr_bytes(buf::FULL_NAME))
                    .ok()
                    .as_deref()
                    .and_then(super::native::storage_stat)
                    .is_none_or(|st| {
                        !stat_matches_recorded(
                            &st,
                            buf_ref.read(buf::MTIME_READ),
                            buf_ref.read(buf::MTIME_READ_NS),
                            buf_ref.read(buf::ORIG_SIZE),
                        )
                    })
            {
                preserve(buf_ref, false, fsync, false);
                reovim_base::editor_globals::set_did_check_timestamps(false);
                reovim_base::editor_globals::set_need_check_timestamps(true);
            }
            if let Some(mf_now) = buf_ref.read_linked::<MemfileTag>(buf::MEMFILE)
                && mf_now.read(memfile_fields::DIRTY) == 1
            {
                let flags = sync_all_flags(
                    check_char != 0,
                    fsync,
                    crate::value::window::host::is_buffer_changed(buf_ref),
                );
                let m = mf_now.as_ptr().cast::<memfile::MemFile>();
                let blocks = if reovim_storage::large_file::is_active(buf_ref) {
                    sync_large_file(buf_ref, mf_now, false, || {
                        let typed = check_char != 0
                            && crate::upcalls_l5_input::reovim_upcall_l5i_os_char_avail();
                        if !typed {
                            super::native::line_breakcheck();
                        }
                        typed
                    })
                } else {
                    Some(0)
                };
                if let Some(blocks) = blocks {
                    (*m).infile = (*m).infile.max(blocks);
                    memfile::reovim_mf_sync(m, flags);
                }
                if check_char != 0 && crate::upcalls_l5_input::reovim_upcall_l5i_os_char_avail() {
                    break;
                }
            }
        }
    }
}
/// # Safety
/// Header's map block is looked up without changing its lock state or hash order.
pub unsafe extern "C-unwind" fn reovim_storage_set_flags(b: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T` on the main thread.
    unsafe {
        let buf_ref = LiveBuffer::from_raw(b).expect("live buffer");
        let m = buf_ref.read(buf::MEMFILE).cast::<memfile::MemFile>();
        if m.is_null() {
            return;
        }
        let block = memfile::lookup(&raw mut (*m).blocks, 0);
        if block.is_null() {
            return;
        }
        let z = &mut *(*block).data.cast::<ZeroBlock>();
        set_dirty_and_fileformat(
            &mut z.filename,
            buf_ref.read(buf::CHANGED) != 0,
            crate::options::option_retired::c_get_fileformat(b),
            true,
        );
        reovim_storage_add_encoding(z, buf_ref);
        (*block).flags |= 1;
        memfile::reovim_mf_sync(m, 8);
    }
}
pub fn reovim_storage_goto_byte(count: i32) {
    let cur_buf = crate::value::window::host::curbuf_live().expect("live curbuf");
    let mut win_mut = crate::value::window::host::curwin_live_mut().expect("live curwin");
    // SAFETY: Called on the main thread with live current buffer and window.
    unsafe {
        let mut offset = count;
        reovim_ml_flush(cur_buf.as_ptr(), false);
        super::native::setpcmark();
        if offset != 0 {
            offset -= 1;
        }
        let n = reovim_ml_find_offset(cur_buf.as_ptr(), 0, &mut offset, false);
        if n < 1 {
            let mut pos = win_mut.read(win::CURSOR);
            pos.line = cur_buf.line_count();
            win_mut.write(win::CURSOR, pos);
            win_mut.write(win::CURSWANT, i32::MAX);
            super::native::coladvance(win_mut.as_ptr(), i32::MAX);
        } else {
            win_mut.write(
                win::CURSOR,
                reovim_base::Position {
                    line: n,
                    col: offset,
                    extra: 0,
                },
            );
            win_mut.write(win::SET_CURSWANT, 1);
        }
        crate::value::window::host::check_cursor_live(win_mut.as_ref());
        super::native::mb_adjust_cursor();
    }
}
/// # Safety
/// Directory end is a writable trailing separator; path callbacks allocate owned terminated names.
pub unsafe extern "C" fn reovim_storage_percent_name(
    directory: *mut u8,
    end: *mut u8,
    name: *const u8,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated path pointers and writable `end` within `directory`.
    unsafe {
        let full = super::native::fix_fname(if name.is_null() {
            c"".as_ptr().cast()
        } else {
            name
        });
        if full.is_null() {
            return ptr::null_mut();
        }
        let mut copy = CStr::from_ptr(full.cast()).to_bytes_with_nul().to_vec();
        reovim_xfree(full.cast());
        replace_pathseps_with_percent(&mut copy);
        *end.sub(1) = 0;
        super::native::concat_fnames(directory, copy.as_mut_ptr(), true)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileInDirectoryPlan<'a> {
    SamePath,
    TwoComponents {
        dir: &'a [u8],
        tail: &'a [u8],
    },
    ThreeComponents {
        prefix: &'a [u8],
        sub: &'a [u8],
        tail: &'a [u8],
    },
}

fn plan_file_in_directory<'a>(
    name: &'a [u8],
    directory: &'a [u8],
    flags: u32,
) -> FileInDirectoryPlan<'a> {
    let tail_off = reovim_base::paths::tail_start_offset(name, flags, |b| b.is_ascii_alphabetic());
    let tail = &name[tail_off..];
    if directory == b"." {
        return FileInDirectoryPlan::SamePath;
    }
    if directory.len() >= 2
        && directory[0] == b'.'
        && reovim_base::paths::separator(i32::from(directory[1]), flags, false)
    {
        let sub = &directory[2..];
        if tail_off == 0 {
            FileInDirectoryPlan::TwoComponents { dir: sub, tail }
        } else {
            FileInDirectoryPlan::ThreeComponents {
                prefix: &name[..tail_off],
                sub,
                tail,
            }
        }
    } else {
        FileInDirectoryPlan::TwoComponents {
            dir: directory,
            tail,
        }
    }
}

#[inline]
fn to_nul_terminated(bytes: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(bytes.len() + 1);
    buf.extend_from_slice(bytes);
    buf.push(0);
    buf
}

/// # Safety
/// Filename and directory are valid NUL-terminated path strings.
pub unsafe extern "C" fn reovim_storage_file_in_directory(
    name: *mut u8,
    directory: *mut u8,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated path strings on the main thread.
    unsafe {
        let name_bytes = CStr::from_ptr(name.cast()).to_bytes();
        let dir_bytes = CStr::from_ptr(directory.cast()).to_bytes();
        match plan_file_in_directory(name_bytes, dir_bytes, reovim_base::paths::HOST_PATH_FLAGS) {
            FileInDirectoryPlan::SamePath => reovim_xstrdup(name),
            FileInDirectoryPlan::TwoComponents { dir, tail } => {
                let dir_z = to_nul_terminated(dir);
                let tail_z = to_nul_terminated(tail);
                super::native::concat_fnames(dir_z.as_ptr(), tail_z.as_ptr(), true)
            }
            FileInDirectoryPlan::ThreeComponents { prefix, sub, tail } => {
                let prefix_z = to_nul_terminated(prefix);
                let sub_z = to_nul_terminated(sub);
                let tail_z = to_nul_terminated(tail);
                let temporary =
                    super::native::concat_fnames(prefix_z.as_ptr(), sub_z.as_ptr(), true);
                let result = super::native::concat_fnames(temporary, tail_z.as_ptr(), true);
                reovim_xfree(temporary.cast());
                result
            }
        }
    }
}
/// Compares two paths by inode when available, falling back to canonical path comparison.
pub(super) fn reovim_storage_compare_inode(
    current: Option<&CStr>,
    swap: Option<&CStr>,
    inode: i64,
) -> bool {
    let ic = current
        .and_then(super::native::storage_stat)
        .map_or(0, |st| st.inode);
    let is = swap
        .and_then(super::native::storage_stat)
        .map_or(inode as u64, |st| st.inode);
    if ic != 0 && is != 0 {
        return ic != is;
    }
    let current_ptr = current.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let swap_ptr = swap.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let mut c = [0u8; PATH_CAPACITY];
    let mut s = [0u8; PATH_CAPACITY];
    // SAFETY: `current_ptr`/`swap_ptr` are null or NUL-terminated; `c`/`s` hold `PATH_CAPACITY` writable bytes.
    let (rc, rs) = unsafe {
        (
            super::native::vim_FullName(current_ptr, c.as_mut_ptr(), PATH_CAPACITY, true),
            super::native::vim_FullName(swap_ptr, s.as_mut_ptr(), PATH_CAPACITY, true),
        )
    };
    if rc == 1 && rs == 1 {
        nul_terminated_prefix(&c) != nul_terminated_prefix(&s)
    } else if is == 0 && ic == 0 && rc == 0 && rs == 0 {
        current != swap
    } else {
        true
    }
}
/// Checks whether the swap file's owning process is still running.
pub(super) fn reovim_storage_process_running(z: &ZeroBlock, name: Option<&CStr>) -> i32 {
    const UV_ESRCH: i32 = if cfg!(windows) { -4040 } else { -3 };
    if let Some(st) = name.and_then(super::native::storage_stat)
        && let Ok(uptime) = crate::runtime_rs::uv::os::uptime_seconds()
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if (st.seconds as u64) < now.wrapping_sub(uptime as u64) {
            return 0;
        }
    }
    let pid = le4_to_long(z.pid) as i32;
    if crate::runtime_rs::uv::os::kill(pid, 0)
        != Err(crate::runtime_rs::uv::error::UvError(UV_ESRCH))
    {
        pid
    } else {
        0
    }
}
#[inline]
fn zero_block_header_matches(z: &ZeroBlock) -> bool {
    z.id == *b"b0"
        && z.magic_long == 0x3031_3233
        && z.magic_int == 0x2021_2223
        && z.magic_short == 0x1213
        && z.magic_char == 0x55
        && z.filename[899] == 0
}

/// Returns whether the swap file at `name` is valid, clean, from this host, and not owned by a running process.
pub(super) fn reovim_storage_swap_unchanged(name: &CStr) -> bool {
    if super::native::storage_stat(name).is_none() {
        return false;
    }
    let Ok(mut z) = super::native::read_zero_block(name) else {
        return false;
    };
    if !zero_block_header_matches(&z) || z.hostname[0] == 0 {
        return false;
    }
    let mut hostname = [0u8; 40];
    reovim_base::environment_identity::write_hostname(&mut hostname);
    hostname[39] = 0;
    z.hostname[39] = 0;
    if !nul_terminated_prefix(&z.hostname).eq_ignore_ascii_case(nul_terminated_prefix(&hostname)) {
        return false;
    }
    u32::from_le_bytes(z.pid) != 0 && reovim_storage_process_running(&z, Some(name)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_trailer_and_directory_flag_update_filename_metadata_bytes() {
        let mut name = [0u8; 900];
        name[..7].copy_from_slice(b"/a/b.rs");

        set_encoding_trailer(&mut name, b"utf-8");
        assert_eq!(name[898] & 8, 8);
        assert_eq!(name[898 - 5 - 1], 0);
        assert_eq!(&name[898 - 5..898], b"utf-8");

        set_directory_flag(&mut name, true);
        assert_eq!(name[898] & 4, 4);
        set_directory_flag(&mut name, false);
        assert_eq!(name[898] & 4, 0);

        // Overflow clears the encoding bit without panicking.
        name[..895].fill(b'x');
        name[895] = 0;
        set_encoding_trailer(&mut name, b"utf-8");
        assert_eq!(name[898] & 8, 0);
    }

    #[test]
    fn insert_tilde_username_shifts_path_and_guards_capacity() {
        let mut name = [0u8; 900];
        name[..6].copy_from_slice(b"~/foo\0");
        assert!(insert_tilde_username(&mut name, b"alice"));
        assert_eq!(&name[..11], b"~alice/foo\0");

        let mut long_name = [0u8; 900];
        long_name[0] = b'~';
        long_name[1..888].fill(b'a');
        long_name[888] = 0;
        assert!(!insert_tilde_username(&mut long_name, b"toolong"));
    }

    #[test]
    fn dirty_fileformat_and_sync_flag_helpers_match_swap_contract() {
        let mut name = [0u8; 900];
        name[898] = 0b1100;
        set_dirty_and_fileformat(&mut name, true, 1, false);
        assert_eq!(name[899], 0x55);
        assert_eq!(name[898], 2);

        name[898] = 0b1100 | 1;
        set_dirty_and_fileformat(&mut name, false, 2, true);
        assert_eq!(name[899], 0);
        assert_eq!(name[898], 0b1100 | 3);

        assert_eq!(preserve_sync_flags(false, true, true), (5, 5));
        assert_eq!(
            preserve_sync_flags(true, true, true),
            (1 | memfile::MFS_BARRIER, 5 | memfile::MFS_BARRIER)
        );
        assert_eq!(
            preserve_sync_flags(true, true, false),
            (5 | memfile::MFS_BARRIER, 5 | memfile::MFS_BARRIER)
        );
        assert_eq!(sync_all_flags(true, true, true), 6);
        assert_eq!(sync_all_flags(false, true, false), 0);

        let st = FileStat {
            seconds: 100,
            nanos: 200,
            size: 300,
            inode: 1,
            mode: 0o644,
        };
        assert!(stat_matches_recorded(&st, 100, 200, 300));
        assert!(!stat_matches_recorded(&st, 101, 200, 300));
    }

    #[test]
    fn typed_header_update_sweep_mode_and_empty_zero_block_invariants() {
        assert_eq!(HeaderUpdateKind::from_raw(0), HeaderUpdateKind::HeaderName);
        assert_eq!(
            HeaderUpdateKind::from_raw(1),
            HeaderUpdateKind::DirectoryFlag
        );
        assert_eq!(
            BufferSweepMode::from_raw(0, false),
            BufferSweepMode::OpenFiles
        );
        assert_eq!(
            BufferSweepMode::from_raw(1, true),
            BufferSweepMode::CloseAll { delete: true }
        );
        assert_eq!(
            BufferSweepMode::from_raw(2, false),
            BufferSweepMode::CloseUnmodified
        );

        let z = super::super::empty_zero_block();
        assert_eq!(z.id, [0, 0]);
        assert_eq!(z.magic_long, 0);
        assert_eq!(z.filename[899], 0);
        assert!(!zero_block_header_matches(&z));

        let mut valid = super::super::empty_zero_block();
        init_zero_block_magic(&mut valid);
        assert!(zero_block_header_matches(&valid));
        valid.filename[899] = 0x55;
        assert!(!zero_block_header_matches(&valid));

        assert_eq!(nul_terminated_prefix(b"host\0junk"), b"host");
        assert_eq!(nul_terminated_prefix(b"abc"), b"abc");

        assert_eq!(long_to_le4(0x1234_5678), [0x78, 0x56, 0x34, 0x12]);
        assert_eq!(le4_to_long([0x78, 0x56, 0x34, 0x12]), 0x1234_5678);

        let mut dst = [b'z'; 6];
        copy_cstr_truncated(&mut dst, b"abcdef");
        assert_eq!(&dst, b"abcde\0");
        copy_cstr_truncated(&mut dst, b"xy");
        assert_eq!(&dst[..3], b"xy\0");

        let mut path = "/tmp/é/a.rs\0".as_bytes().to_vec();
        replace_pathseps_with_percent(&mut path);
        assert_eq!(&path, "%tmp%é%a.rs\0".as_bytes());
    }

    #[test]
    fn plan_file_in_directory_splits_relative_and_absolute_swap_dirs() {
        let unix = reovim_base::paths::UNIX;
        assert_eq!(
            plan_file_in_directory(b"/a/b.rs", b".", unix),
            FileInDirectoryPlan::SamePath
        );
        assert_eq!(
            plan_file_in_directory(b"b.rs", b"./.swpdir", unix),
            FileInDirectoryPlan::TwoComponents {
                dir: b".swpdir",
                tail: b"b.rs",
            }
        );
        assert_eq!(
            plan_file_in_directory(b"/a/b.rs", b"./.swpdir", unix),
            FileInDirectoryPlan::ThreeComponents {
                prefix: b"/a/",
                sub: b".swpdir",
                tail: b"b.rs",
            }
        );
        assert_eq!(
            plan_file_in_directory(b"/a/b.rs", b"/var/tmp", unix),
            FileInDirectoryPlan::TwoComponents {
                dir: b"/var/tmp",
                tail: b"b.rs",
            }
        );
    }
}
