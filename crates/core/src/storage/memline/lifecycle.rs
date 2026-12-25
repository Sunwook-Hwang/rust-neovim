//! Swap-file lifecycle and portable header fields compose the Rust block tree.
use super::{selection::select_swap, *};
use crate::value::abi_types::VIM_VERSION;
use crate::{allocation::reovim_xstrdup, upcalls_l5_input::reovim_upcall_l5i_os_char_avail};
use core::ffi::CStr;
use memfile::{BlockNr, Dirty, MemFile, MemFileId, OpenMode, SwapError, SwapNames};
use reovim_base::buffer_store::BufferNumber;
use reovim_base::text::option_parts;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf, win};
use std::{ffi::CString, os::unix::ffi::OsStrExt};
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
    let swap = buffer_file(&buf_ref).and_then(MemFile::name);
    let same_dir = swap
        .zip(buf_ref.read_cstr(buf::FULL_NAME))
        .is_some_and(|(swap, file)| super::native::same_directory(swap, file));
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
                super::native::current_username(&mut user)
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

/// A copy of the name of the swap file, for calls that can change or close the swap file.
pub(super) fn swap_file_name(buf_ref: LiveBuffer<'_>) -> Option<CString> {
    Some(buffer_file(&buf_ref)?.name()?.to_owned())
}

fn has_open_swap_file(buf_mut: &LiveBufferMut<'_>) -> bool {
    buffer_file(&buf_mut.as_ref()).is_some_and(MemFile::is_open)
}

/// `:noswapfile` is in effect.
fn is_swap_forbidden() -> bool {
    crate::value::window::host::command_flags_val() & 0x2000 != 0
}

fn update_header(buf_mut: &mut LiveBufferMut<'_>, what: HeaderUpdateKind) {
    let Some(id) = get_block(buf_mut, 0, 1) else {
        return;
    };
    // The updates run editor code, so they work on a copy; block 0 stays locked meanwhile.
    let zero = buffer_file(&buf_mut.as_ref())
        .and_then(|file| ZeroBlock::read(file.block(id).data()))
        .filter(zero_block_has_valid_id);
    if let Some(mut zero) = zero {
        match what {
            HeaderUpdateKind::HeaderName => reovim_storage_header_name(&mut zero, buf_mut),
            HeaderUpdateKind::DirectoryFlag => {
                reovim_storage_directory_flag(&mut zero, buf_mut.as_ref());
            }
        }
        if let Some(file) = &mut lines_mut(buf_mut).file {
            zero.write(file.block_mut(id).data_mut());
        }
    } else {
        super::native::storage_error(super::native::StorageError::Block0Missing);
    }
    put_block(buf_mut, id, true, false);
}

/// # Safety
/// `b` is null or a live buffer that is not borrowed, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_update_header(b: *mut c_void, what: i32) {
    // SAFETY: Caller passes a live `buf_T` or null.
    if let Some(mut buf_mut) = unsafe { LiveBufferMut::from_raw(b) } {
        update_header(&mut buf_mut, HeaderUpdateKind::from_raw(what));
    }
}

fn fileformat(buf_ref: LiveBuffer<'_>) -> i32 {
    // SAFETY: `buf_ref` is a live buffer.
    unsafe { crate::options::option_retired::c_get_fileformat(buf_ref.as_ptr()) }
}

/// Block 0 of a buffer that is being opened.
fn new_zero_block(buf_mut: &mut LiveBufferMut<'_>, page_size: u32) -> ZeroBlock {
    let mut z = ZeroBlock::empty();
    init_zero_block_magic(&mut z);
    copy_cstr_truncated(&mut z.version[4..], VIM_VERSION.to_bytes());
    z.page_size = long_to_le4(i64::from(page_size));
    if !buf_mut.read(buf::SPELL) {
        let fileformat = fileformat(buf_mut.as_ref());
        let changed = buf_mut.read(buf::CHANGED) != 0;
        set_dirty_and_fileformat(&mut z.filename, changed, fileformat, false);
        reovim_storage_header_name(&mut z, buf_mut);
        super::native::current_username(&mut z.user);
        z.user[39] = 0;
        reovim_base::environment_identity::write_hostname(&mut z.hostname);
        z.hostname[39] = 0;
        z.pid = long_to_le4(reovim_base::environment_identity::os_get_pid());
    }
    z
}

/// Adds the first blocks to the empty memfile of `buf_mut`. The error is the block that is missing.
fn add_blocks(buf_mut: &mut LiveBufferMut<'_>) -> Result<(), FirstBlock> {
    let file = lines_mut(buf_mut)
        .file
        .as_deref_mut()
        .ok_or(FirstBlock::Header)?;
    let page_size = file.page_size();
    let header = file.new_block(false, 1);
    if file.block(header).number() != BlockNr(0) {
        return Err(FirstBlock::Header);
    }
    let zero = new_zero_block(buf_mut, page_size);
    let file = lines_mut(buf_mut)
        .file
        .as_deref_mut()
        .ok_or(FirstBlock::Header)?;
    zero.write(file.block_mut(header).data_mut());
    put_block(buf_mut, header, true, false);
    if !buf_mut.read(buf::HELP) && !buf_mut.read(buf::SPELL) {
        memfile::sync(buf_mut, 0);
    }
    let file = lines_mut(buf_mut)
        .file
        .as_deref_mut()
        .ok_or(FirstBlock::Pointer)?;
    add_first_blocks(file)
}

pub(super) fn open(buf_mut: &mut LiveBufferMut<'_>) -> bool {
    let l = lines_mut(buf_mut);
    l.stack = None;
    l.top = 0;
    l.locked = None;
    l.number = 0;
    l.byte_offset = 0;
    l.chunks = None;
    l.chunk_count = 0;
    if is_swap_forbidden() {
        buf_mut.write(buf::SWAPFILE, 0);
    }
    let may_swap = buf_mut.read(buf::TERMINAL).is_null()
        && reovim_base::option_values::UPDATECOUNT.get() != 0
        && buf_mut.read(buf::SWAPFILE) != 0;
    buf_mut.write(buf::MAY_SWAP, may_swap);
    let file = MemFile::open(None, OpenMode::Create).ok().map(Box::new);
    let l = lines_mut(buf_mut);
    l.file = file;
    if l.file.is_none() {
        return false;
    }
    l.open_without_lines();
    let added = add_blocks(buf_mut);
    if let Err(missing) = added {
        super::native::storage_error(super::native::StorageError::BlockMissing(missing));
        if let Some(Err(error)) = take_memfile(buf_mut).map(|file| file.close(true)) {
            error.report();
        }
    }
    added.is_ok()
}

/// # Safety
/// `b` is a live buffer without a memline that is not borrowed, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_open(b: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live writable `buf_T` on the main thread.
    let mut buf_mut = unsafe { LiveBufferMut::from_raw(b) }.expect("live buffer");
    i32::from(open(&mut buf_mut))
}

/// Gives the memfile of `buf_mut`, which is in memory only, the new swap file `name`. An error was
/// shown already.
fn create_swap_file(buf_mut: &mut LiveBufferMut<'_>, name: CString) -> Result<(), SwapError> {
    let names = SwapNames::new(name);
    let Some(file) = &mut lines_mut(buf_mut).file else {
        return Err(SwapError::NoFile);
    };
    let created = file.open_file(names);
    if let Err(error) = &created {
        error.report();
    }
    created
}

/// How many names another editor may take from under one buffer before the next directory is tried.
const SWAP_RACES: u32 = 100;

/// The buffer, if its text is in the memfile `memfile` still. Choosing the name of a swap file shows
/// a prompt and runs autocommands, and those can wipe the buffer out, unload it or read it again.
fn with_memfile<'a>(buffer: BufferNumber, memfile: MemFileId) -> Option<LiveBufferMut<'a>> {
    buffer
        .get_mut()
        .filter(|live| buffer_file(&live.as_ref()).is_some_and(|file| file.id() == memfile))
}

/// Gives `buf_mut` a swap file if it can have one and has none yet. Do not use `buf_mut` after this,
/// see [`with_memfile`]; ask for the buffer again.
pub(crate) fn open_file(buf_mut: &mut LiveBufferMut<'_>) {
    let Some(memfile) = buffer_file(&buf_mut.as_ref()).map(MemFile::id) else {
        return;
    };
    if has_open_swap_file(buf_mut)
        || buf_mut.read(buf::SWAPFILE) == 0
        || is_swap_forbidden()
        || !buf_mut.read(buf::TERMINAL).is_null()
    {
        return;
    }
    if buf_mut.read(buf::SPELL) {
        if let Some(name) = crate::filesystem::tempdir::next_name() {
            // An error leaves the blocks in memory, as nvim does.
            let _ = create_swap_file(buf_mut, name);
        }
        buf_mut.write(buf::MAY_SWAP, false);
        return;
    }
    let buffer = BufferNumber::of(buf_mut.as_ref());
    let directory = reovim_base::option_values::DIRECTORY.read();
    let mut directories = option_parts(directory.to_bytes());
    let mut found = false;
    let mut lost_races = 0;
    while !directories.rest().is_empty() {
        let same_directory = directories.clone();
        let name = select_swap(buffer, &mut directories, None, &mut found);
        // A memfile that is gone needs no swap file. nvim makes one through the freed memfile; it
        // stays on the disk without an owner, or becomes the one of a buffer in the same memory.
        let Some(mut buf_mut) = with_memfile(buffer, memfile) else {
            return;
        };
        let Some(name) = name else {
            continue;
        };
        let created = create_swap_file(&mut buf_mut, name);
        if matches!(created, Err(SwapError::Taken)) && lost_races < SWAP_RACES {
            // Another editor was quicker with this name. nvim goes on to the next directory and
            // stays without a swap file when there is none; the next name here is as good.
            lost_races += 1;
            directories = same_directory;
            continue;
        }
        if created.is_ok() {
            reovim_storage::large_file::reset_swap(buf_mut.as_ref());
            if let Some(file) = &mut lines_mut(&mut buf_mut).file {
                file.set_dirty(Dirty::NoSync);
            }
            update_header(&mut buf_mut, HeaderUpdateKind::DirectoryFlag);
            if memfile::sync(&mut buf_mut, 8) {
                if let Some(file) = &mut lines_mut(&mut buf_mut).file {
                    file.set_dirty_all();
                }
                break;
            }
            memfile::close_file(&mut buf_mut, false);
        }
    }
    // An error message can wait for a key.
    let Some(buf_mut) = with_memfile(buffer, memfile) else {
        return;
    };
    if reovim_base::option_values::DIRECTORY.first_byte() != 0
        && swap_file_name(buf_mut.as_ref()).is_none()
    {
        reovim_base::editor_globals::set_need_wait_return(true);
        reovim_base::editor_globals::adjust_no_wait_return(1);
        super::native::storage_error(super::native::StorageError::UnableToOpen(buf_mut.as_ref()));
        reovim_base::editor_globals::adjust_no_wait_return(-1);
    }
    if let Some(mut buf_mut) = with_memfile(buffer, memfile) {
        buf_mut.write(buf::MAY_SWAP, false);
    }
}

/// Renames the swap file after the buffer. What [`open_file`] says about `buf_mut` holds here too.
fn set_name(buf_mut: &mut LiveBufferMut<'_>) {
    if !has_open_swap_file(buf_mut) {
        if reovim_base::option_values::UPDATECOUNT.get() != 0 && !is_swap_forbidden() {
            open_file(buf_mut);
        }
        return;
    }
    let buffer = BufferNumber::of(buf_mut.as_ref());
    let Some(memfile) = buffer_file(&buf_mut.as_ref()).map(MemFile::id) else {
        return;
    };
    let mut success = false;
    let directory = reovim_base::option_values::DIRECTORY.read();
    let mut directories = option_parts(directory.to_bytes());
    let mut found = false;
    while !directories.rest().is_empty() {
        let old = buffer.get().and_then(swap_file_name);
        let name = select_swap(buffer, &mut directories, old.as_deref(), &mut found);
        // The swap file went away with the memfile.
        let Some(mut buf_mut) = with_memfile(buffer, memfile) else {
            return;
        };
        let (Some(name), Some(old)) = (name, old) else {
            continue;
        };
        if super::native::same_name(&name, &old) {
            success = true;
            break;
        }
        if let Some(file) = &mut lines_mut(&mut buf_mut).file {
            // As in nvim an error here is not shown.
            let _ = file.close_descriptor();
        }
        let renamed = crate::fileio::retired::vim_rename_cstr(&old, &name, false, false) == 0;
        // An error message of the rename can wait for a key.
        let Some(mut buf_mut) = with_memfile(buffer, memfile) else {
            return;
        };
        if renamed {
            success = true;
            let names = SwapNames::new(name);
            if let Some(file) = &mut lines_mut(&mut buf_mut).file {
                file.set_names(names);
            }
            update_header(&mut buf_mut, HeaderUpdateKind::DirectoryFlag);
            break;
        }
    }
    let Some(mut buf_mut) = with_memfile(buffer, memfile) else {
        return;
    };
    if let Some(file) = &mut lines_mut(&mut buf_mut).file
        && !file.is_open()
        && !file.reopen_existing()
    {
        super::native::storage_error(super::native::StorageError::LostSwapFile);
        return;
    }
    if !success {
        super::native::storage_error(super::native::StorageError::RenameFailed);
    }
}

/// # Safety
/// `b` is a live buffer that is not borrowed, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_set_name(b: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T` on the main thread.
    set_name(&mut unsafe { LiveBufferMut::from_raw(b) }.expect("live buffer"));
}

pub(super) fn close(buf_mut: &mut LiveBufferMut<'_>, delete: bool) {
    if lines_mut(buf_mut).file.is_none() {
        return;
    }
    reovim_storage::large_file::detach(buf_mut.as_ptr());
    let closed = take_memfile(buf_mut).map(|file| file.close(delete));
    let flags = buf_mut.read(buf::FLAGS);
    buf_mut.write(buf::FLAGS, flags & !1);
    if let Some(Err(error)) = closed {
        error.report();
    }
}

/// # Safety
/// `b` is a live buffer that is not borrowed and whose text nothing uses, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_close(b: *mut c_void, delete: i32) {
    // SAFETY: Caller passes a live writable `buf_T` owning its memline.
    let mut buf_mut = unsafe { LiveBufferMut::from_raw(b) }.expect("live buffer");
    close(&mut buf_mut, delete != 0);
}
pub fn reovim_storage_all(mode: i32, delete: bool) {
    let sweep = BufferSweepMode::from_raw(mode, delete);
    // An error message can wait for a key, and a buffer can be wiped out meanwhile.
    let buffers: Vec<BufferNumber> = crate::value::window::host::buffers_live_iter()
        .map(BufferNumber::of)
        .collect();
    // SAFETY: Called on the main thread; each buffer is looked up when it is its turn.
    unsafe {
        for buf_ref in buffers.into_iter().filter_map(BufferNumber::get) {
            let b = buf_ref.as_ptr();
            match sweep {
                BufferSweepMode::OpenFiles => {
                    if buf_ref.read(buf::READONLY) == 0 || buf_ref.read(buf::CHANGED) != 0 {
                        open_file(&mut buf_ref.raw().as_live_mut());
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
/// `b` is null or a live buffer that is not borrowed, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_preserve(
    b: *mut c_void,
    message: bool,
    fsync: bool,
) {
    // SAFETY: Caller passes a live `buf_T` (or null) on the editor main thread.
    if let Some(mut live) = unsafe { LiveBufferMut::from_raw(b) } {
        preserve(&mut live, message, fsync, false);
    }
}

pub(crate) fn preserve_before_write(b: &mut LiveBufferMut<'_>, fsync: bool) {
    preserve(b, false, fsync, true);
}

/// Writes the text of a buffer with a `LargeFileStore` to its swap file and returns the number of
/// blocks in it. Returns `None` if that failed or `stop` interrupted it: the swap file then still
/// holds the previous complete text, and the next call continues the work.
///
/// With `embed` recovery no longer needs the original file.
fn sync_large_file(
    buf_mut: &LiveBufferMut<'_>,
    embed: bool,
    mut stop: impl FnMut() -> bool,
) -> Option<i64> {
    use reovim_storage::large_file::{SwapStep, sync_swap_step};
    let page = buffer_file(&buf_mut.as_ref())?.page_size() as usize;
    let interrupted = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    let step = loop {
        // `stop` runs editor code that can rename or close the swap file.
        let Some(name) = swap_file_name(buf_mut.as_ref()) else {
            break SwapStep::More;
        };
        let name = std::ffi::OsStr::from_bytes(name.to_bytes());
        let step = sync_swap_step(buf_mut.as_ref(), name.as_ref(), page, embed);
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

/// Writes the blocks of the memline after a `LargeFileStore` wrote the first `pages` pages.
fn sync_behind(buf_mut: &mut LiveBufferMut<'_>, pages: i64, flags: i32) -> bool {
    if let Some(file) = &mut lines_mut(buf_mut).file {
        file.raise_infile(pages);
    }
    memfile::sync(buf_mut, flags)
}

fn needs_translation(buf_mut: &LiveBufferMut<'_>) -> bool {
    buffer_file(&buf_mut.as_ref()).is_some_and(MemFile::need_translation)
}

fn preserve(buf_mut: &mut LiveBufferMut<'_>, message: bool, fsync: bool, before_write: bool) {
    let saved = reovim_base::editor_globals::got_int();
    if swap_file_name(buf_mut.as_ref()).is_none() {
        if message {
            super::native::storage_error(super::native::StorageError::CannotPreserve);
        }
        return;
    }
    reovim_base::editor_globals::set_got_int(false);
    ml_flush_live(buf_mut, false);
    let done = if reovim_storage::large_file::is_active(buf_mut.as_ref()) {
        let (_, flags) = preserve_sync_flags(before_write, fsync, false);
        let blocks = sync_large_file(buf_mut, true, || {
            super::native::line_breakcheck();
            false
        });
        blocks.is_some_and(|blocks| sync_behind(buf_mut, blocks, flags))
    } else {
        preserve_blocks(buf_mut, fsync, before_write)
    };
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | saved);
    if message {
        super::native::storage_error(if done {
            super::native::StorageError::FilePreserved
        } else {
            super::native::StorageError::PreserveFailed
        });
    }
}

/// Writes all blocks, the negative ones after giving them their pages.
fn preserve_blocks(buf_mut: &mut LiveBufferMut<'_>, fsync: bool, before_write: bool) -> bool {
    ml_find_live(buf_mut, 0, 2);
    // The target file flush can cover a swap barrier only along the write path.
    let has_negative =
        buffer_file(&buf_mut.as_ref()).is_some_and(|file| file.negative_count() != 0);
    let (pass1_flags, pass2_flags) = preserve_sync_flags(before_write, fsync, has_negative);
    let done = memfile::sync(buf_mut, pass1_flags);
    lines_mut(buf_mut).top = 0;
    if !needs_translation(buf_mut) || reovim_base::editor_globals::got_int() {
        return done;
    }
    let mut n = 1;
    while needs_translation(buf_mut) && n <= buf_mut.read(buf::LINES) {
        if ml_find_live(buf_mut, n, 0x13).is_none() {
            return false;
        }
        n = lines_mut(buf_mut).high + 1;
    }
    ml_find_live(buf_mut, 0, 2);
    let translated = memfile::sync(buf_mut, pass2_flags);
    lines_mut(buf_mut).top = 0;
    done && translated
}
pub(crate) fn close_all(delete_files: bool) {
    reovim_storage_all(1, delete_files);
}

pub(crate) fn close_notmod() {
    reovim_storage_all(2, true);
}

pub(crate) use reovim_storage_sync_all as sync_all;

/// Whether the file of a buffer is no longer the one that was read.
fn is_original_changed(buf_ref: LiveBuffer<'_>) -> bool {
    CString::new(buf_ref.read_cstr_bytes(buf::FULL_NAME))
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
}

/// Writes the swap files of all buffers. `check_file` preserves a buffer whose file changed,
/// `check_char` stops when a character was typed.
///
/// # Safety
/// Called on the main thread while no buffer is borrowed.
pub unsafe extern "C-unwind" fn reovim_storage_sync_all(
    check_file: i32,
    check_char: i32,
    fsync: bool,
) {
    for buf_ref in crate::value::window::host::buffers_live_iter() {
        // SAFETY: `buf_ref` is a buffer of the buffer list, which nothing borrows.
        let Some(mut buf_mut) = (unsafe { LiveBufferMut::from_raw(buf_ref.as_ptr()) }) else {
            continue;
        };
        if !sync_buffer(&mut buf_mut, check_file != 0, check_char != 0, fsync) {
            break;
        }
    }
}

/// Returns false if a character was typed.
fn sync_buffer(
    buf_mut: &mut LiveBufferMut<'_>,
    check_file: bool,
    check_char: bool,
    fsync: bool,
) -> bool {
    if buffer_file(&buf_mut.as_ref()).is_none_or(|file| file.name().is_none()) {
        return true;
    }
    ml_flush_live(buf_mut, false);
    ml_find_live(buf_mut, 0, 2);
    let buf_ref = buf_mut.as_ref();
    if crate::value::window::host::is_buffer_changed(buf_ref)
        && check_file
        && (needs_translation(buf_mut) || reovim_storage::large_file::swap_needs_original(buf_ref))
        && !buf_ref.read(buf::FULL_NAME).is_null()
        && is_original_changed(buf_ref)
    {
        preserve(buf_mut, false, fsync, false);
        reovim_base::editor_globals::set_did_check_timestamps(false);
        reovim_base::editor_globals::set_need_check_timestamps(true);
    }
    if buffer_file(&buf_mut.as_ref()).is_none_or(|file| file.dirty() != Dirty::Yes) {
        return true;
    }
    let changed = crate::value::window::host::is_buffer_changed(buf_mut.as_ref());
    let flags = sync_all_flags(check_char, fsync, changed);
    let blocks = if reovim_storage::large_file::is_active(buf_mut.as_ref()) {
        sync_large_file(buf_mut, false, || {
            let typed = check_char && reovim_upcall_l5i_os_char_avail();
            if !typed {
                super::native::line_breakcheck();
            }
            typed
        })
    } else {
        Some(0)
    };
    if let Some(blocks) = blocks {
        sync_behind(buf_mut, blocks, flags);
    }
    !(check_char && reovim_upcall_l5i_os_char_avail())
}

/// Writes the "changed" flag, 'fileformat' and 'fileencoding' to block 0, which is not locked for it.
fn set_flags(buf_mut: &mut LiveBufferMut<'_>) {
    let fileformat = fileformat(buf_mut.as_ref());
    let zero = buffer_file(&buf_mut.as_ref()).and_then(|file| {
        let id = file.find(BlockNr(0))?;
        Some((id, ZeroBlock::read(file.block(id).data())?))
    });
    let Some((id, mut zero)) = zero else {
        return;
    };
    let changed = buf_mut.read(buf::CHANGED) != 0;
    set_dirty_and_fileformat(&mut zero.filename, changed, fileformat, true);
    reovim_storage_add_encoding(&mut zero, buf_mut.as_ref());
    if let Some(file) = &mut lines_mut(buf_mut).file {
        let block = file.block_mut(id);
        zero.write(block.data_mut());
        block.mark_dirty();
    }
    memfile::sync(buf_mut, 8);
}

/// # Safety
/// `b` is a live buffer that is not borrowed, used on the main thread.
pub unsafe extern "C-unwind" fn reovim_storage_set_flags(b: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T` on the main thread.
    set_flags(&mut unsafe { LiveBufferMut::from_raw(b) }.expect("live buffer"));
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
            super::native::coladvance(win_mut.as_ref(), i32::MAX);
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

        let z = ZeroBlock::empty();
        assert_eq!(z.id, [0, 0]);
        assert_eq!(z.magic_long, 0);
        assert_eq!(z.filename[899], 0);
        assert!(!zero_block_header_matches(&z));

        let mut valid = ZeroBlock::empty();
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
