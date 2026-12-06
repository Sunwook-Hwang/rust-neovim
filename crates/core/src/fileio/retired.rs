//! Direct C entry points and globals (`vim_tempdir_dp`) for retired `fileio.c`.
use super::{encoding, names, patterns, read, reload, stdio, timestamps};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    filesystem::{
        Stat,
        operations::{
            reovim_os_closedir as os_closedir, reovim_os_copy, reovim_os_remove,
            reovim_os_rename as os_rename, reovim_os_rmdir as os_rmdir,
            reovim_os_scandir as os_scandir,
        },
        reovim_fileio_read_eintr, reovim_os_fileinfo, reovim_os_fileinfo_id_equal,
        reovim_os_fileinfo_link,
    },
    garray::{GArray, reovim_ga_grow, reovim_ga_init},
    message::{FormatArg, emsg, semsg_fmt, smsg_fmt},
    startup::globals_retired,
    value::abi_types::Exarg,
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
use reovim_base::SyncCell;
use reovim_base::typed_refs::BufferRef;

#[cfg(target_os = "macos")]
pub(crate) const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) const MAXPATHL: usize = 4096;
#[cfg(windows)]
pub(crate) const MAXPATHL: usize = 1024;

pub(super) const BASENAMELEN: usize = 250;
pub(crate) const TEMP_FILE_PATH_MAXLEN: usize = 256;
pub(super) const BF_NOTEDITED: i32 = 8;
pub(super) const UPD_NOT_VALID: i32 = 40;
pub(super) use crate::options::ids::K_OPT_FILEENCODING;
pub(super) const VV_FCS_REASON: i32 = 38;
pub(super) const VV_FCS_CHOICE: i32 = 39;
pub(super) const MODE_NORMAL_BUSY: i32 = 4097;
pub(super) const K_UI_MESSAGES: i32 = 4;
pub(super) const VIM_WARNING: i32 = 2;
const UV_FS_COPYFILE_EXCL: i32 = 1;

#[cfg(unix)]
pub(super) const O_RDONLY: i32 = 0;
#[cfg(windows)]
pub(super) const O_RDONLY: i32 = 0;

#[cfg(unix)]
pub(super) const EINTR: i32 = 4;
#[cfg(windows)]
pub(super) const EINTR: i32 = 4;

#[cfg(unix)]
pub(super) const UV_ENOENT: i32 = -2;
#[cfg(windows)]
pub(super) const UV_ENOENT: i32 = -4058;

#[cfg(unix)]
pub(super) const UV_EFBIG: i32 = -27;
#[cfg(windows)]
pub(super) const UV_EFBIG: i32 = -4037;

#[cfg(target_os = "macos")]
pub(super) const UV_EOVERFLOW: i32 = -84;
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) const UV_EOVERFLOW: i32 = -75;
#[cfg(windows)]
pub(super) const UV_EOVERFLOW: i32 = UV_EFBIG;

const S_IFMT: u64 = 0o170000;
const S_IFREG: u64 = 0o100000;
const S_IFIFO: u64 = 0o010000;
const S_IFSOCK: u64 = 0o140000;
const S_IFCHR: u64 = 0o020000;
const S_IFDIR: u64 = 0o040000;
const S_IFLNK: u64 = 0o120000;

pub(super) const EVENT_BUFADD: i32 = 0;
pub(super) const EVENT_BUFDELETE: i32 = 2;
pub(super) const EVENT_BUFNEW: i32 = 9;
const EVENT_BUFNEWFILE: i32 = 10;
const EVENT_BUFREADCMD: i32 = 12;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFREADPRE: i32 = 14;
pub(super) const EVENT_BUFWIPEOUT: i32 = 18;
pub(super) const EVENT_FILECHANGEDSHELL: i32 = 52;
pub(super) const EVENT_FILECHANGEDSHELLPOST: i32 = 53;
const EVENT_FILEREADCMD: i32 = 55;
const EVENT_FILEREADPOST: i32 = 56;
const EVENT_FILEREADPRE: i32 = 57;
const EVENT_FILETYPE: i32 = 58;
const EVENT_FILTERREADPOST: i32 = 62;
const EVENT_FILTERREADPRE: i32 = 63;
const EVENT_STDINREADPRE: i32 = 108;

#[cfg(unix)]
pub(crate) const TEMP_CANDIDATES: [*const u8; 4] = [
    c"$TMPDIR".as_ptr().cast(),
    c"/tmp".as_ptr().cast(),
    c".".as_ptr().cast(),
    c"~".as_ptr().cast(),
];
#[cfg(windows)]
pub(crate) const TEMP_CANDIDATES: [*const u8; 5] = [
    c"$TMPDIR".as_ptr().cast(),
    c"$TMP".as_ptr().cast(),
    c"$TEMP".as_ptr().cast(),
    c"$USERPROFILE".as_ptr().cast(),
    c"".as_ptr().cast(),
];

#[allow(non_upper_case_globals)]
pub static vim_tempdir_dp: SyncCell<*mut c_void> = SyncCell::new(ptr::null_mut());

pub(crate) static VIM_TEMPDIR: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static ALREADY_WARNED: SyncCell<bool> = SyncCell::new(false);

// The scan writes an inline uv_fs_t and uv_dirent_t into this storage.
#[repr(C, align(16))]
struct Request {
    data: [u8; 512],
}

#[inline]
pub(crate) unsafe fn p_fencs() -> *mut u8 {
    // SAFETY: Accessed on the editor main thread where global option storage is initialized.
    unsafe {
        *globals_retired::p_fencs
            .get()
            .cast_const()
            .cast::<*mut u8>()
    }
}
#[inline]
pub(crate) unsafe fn p_ccv() -> *mut u8 {
    // SAFETY: Accessed on the editor main thread where global option storage is initialized.
    unsafe { *globals_retired::p_ccv.get().cast_const().cast::<*mut u8>() }
}
#[inline]
pub(super) unsafe fn msg_listdo_overwrite() -> i32 {
    // SAFETY: Accessed on the editor main thread where global message state is initialized.
    unsafe {
        *globals_retired::msg_listdo_overwrite
            .get()
            .cast_const()
            .cast::<i32>()
    }
}
#[inline]
pub(super) unsafe fn stdin_fd() -> i32 {
    // SAFETY: Accessed on the editor main thread where global stdio state is initialized.
    unsafe { *globals_retired::stdin_fd.get().cast_const().cast::<i32>() }
}
#[inline]
pub(super) unsafe fn recoverymode() -> bool {
    // SAFETY: Accessed on the editor main thread where global recovery state is initialized.
    unsafe {
        *globals_retired::recoverymode
            .get()
            .cast_const()
            .cast::<bool>()
    }
}
#[inline]
pub(super) unsafe fn cmdmod() -> i32 {
    // SAFETY: Accessed on the editor main thread where global command modifier state is initialized.
    unsafe { *globals_retired::cmdmod.get().cast_const().cast::<i32>() }
}

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::__errno_location;
#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::__error;
#[cfg(windows)]
use crate::ffi::libc_ext::_errno;
use crate::runtime_rs::uv::error::UvError;

#[cfg(unix)]
use crate::ffi::libc_ext::{closedir, dirfd, dup, flock, readlink, symlink, umask};

unsafe fn errno_ptr() -> *const i32 {
    #[cfg(target_os = "macos")]
    // SAFETY: `__error` returns a valid thread-local `errno` pointer on macOS.
    unsafe {
        __error()
    }
    #[cfg(target_os = "linux")]
    // SAFETY: `__errno_location` returns a valid thread-local `errno` pointer on Linux.
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    // SAFETY: `_errno` returns a valid thread-local `errno` pointer on Windows.
    unsafe {
        _errno()
    }
}

pub(super) unsafe extern "C-unwind" fn read_changed_error() {
    // SAFETY: Called on the main thread with a static NUL-terminated error message.
    unsafe {
        emsg(
            c"E812: Autocommands changed buffer or buffer name"
                .as_ptr()
                .cast(),
        );
    }
}

pub(super) unsafe extern "C" fn read_conversion_error(id: i32) -> *const u8 {
    match id {
        0 => c"Can't find temp file for conversion".as_ptr().cast(),
        1 => c"Conversion with 'charconvert' failed".as_ptr().cast(),
        _ => c"can't read output of 'charconvert'".as_ptr().cast(),
    }
}

pub(super) unsafe extern "C" fn file_message_translation(id: i32, count: i64) -> *const u8 {
    match id {
        0 => c"[unix]".as_ptr().cast(),
        1 => c"[dos]".as_ptr().cast(),
        2 => c"[mac]".as_ptr().cast(),
        3 => c"%s%lldL, %lldB".as_ptr().cast(),
        4 => {
            if count == 1 {
                c"%s%lld line, ".as_ptr().cast()
            } else {
                c"%s%lld lines, ".as_ptr().cast()
            }
        }
        _ => {
            if count == 1 {
                c"%lld byte".as_ptr().cast()
            } else {
                c"%lld bytes".as_ptr().cast()
            }
        }
    }
}

pub(super) unsafe extern "C" fn file_input_kind(perm: i32) -> i32 {
    let mode = (perm as u64) & S_IFMT;
    if mode == S_IFREG {
        0
    } else if mode == S_IFIFO {
        1
    } else if mode == S_IFSOCK {
        2
    } else if cfg!(unix) && mode == S_IFCHR {
        3
    } else if mode == S_IFDIR {
        4
    } else {
        5
    }
}

pub(super) unsafe extern "C" fn file_restore_stdin() {
    #[cfg(unix)]
    // SAFETY: Duplicates stderr (fd 2) to restore a closed stdin descriptor after reading stdin.
    unsafe {
        let _ = dup(2);
    }
}

pub(super) unsafe extern "C" fn file_input_translation(id: i32) -> *const u8 {
    const MESSAGES: &[&CStr] = &[
        c"",
        c"Illegal file name",
        c"is a directory",
        c"is not a file",
        c"[New]",
        c"[New DIRECTORY]",
        c"[File too big]",
        c"[Permission Denied]",
        c"E200: *ReadPre autocommands made the file unreadable",
        c"E201: *ReadPre autocommands must not change current buffer",
        c"[fifo]",
        c"[socket]",
        c"[character special]",
        c"[RO]",
        c"[readonly]",
        c"[noeol]",
        c"[CR missing]",
        c"[long lines split]",
        c"[NOT converted]",
        c"[converted]",
        c"[CONVERSION ERROR in line %lld]",
        c"[ILLEGAL BYTE in line %lld]",
        c"[READ ERRORS]",
    ];
    usize::try_from(id)
        .ok()
        .and_then(|idx| MESSAGES.get(idx).copied())
        .unwrap_or(c"Interrupted")
        .as_ptr()
        .cast()
}

pub(super) unsafe extern "C" fn file_timestamp_translation(id: i32) -> *const u8 {
    const MESSAGES: &[&CStr] = &[
        c"E211: File \"%s\" no longer available",
        c"W12: Warning: File \"%s\" has changed and the buffer was changed in Vim as well",
        c"W11: Warning: File \"%s\" has changed since editing started",
        c"W16: Warning: Mode of file \"%s\" has changed since editing started",
        c"See \":help W12\" for more info.",
        c"See \":help W11\" for more info.",
        c"See \":help W16\" for more info.",
        c"W13: Warning: File \"%s\" has been created after editing started",
        c"Warning",
        c"&OK\n&Load File\nLoad File &and Options",
    ];
    usize::try_from(id)
        .ok()
        .and_then(|idx| MESSAGES.get(idx).copied())
        .unwrap_or(c"E246: FileChangedShell autocommand deleted buffer")
        .as_ptr()
        .cast()
}

pub(super) unsafe extern "C-unwind" fn reload_error(id: i32, name: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated `name` on the main thread.
    unsafe {
        if id == 0 {
            semsg_fmt(
                c"E462: Could not prepare for reloading \"%s\""
                    .as_ptr()
                    .cast(),
                &[FormatArg::Str(name)],
            );
        } else {
            semsg_fmt(
                c"E321: Could not reload \"%s\"".as_ptr().cast(),
                &[FormatArg::Str(name)],
            );
        }
    }
}

unsafe extern "C-unwind" fn directory_error(path: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated `path` on the main thread.
    unsafe {
        smsg_fmt(
            0,
            c"E484: Can't open file %s".as_ptr().cast(),
            &[FormatArg::Str(path)],
        );
    }
}

pub(crate) unsafe fn temp_mask(mask: u32) -> u32 {
    #[cfg(unix)]
    // SAFETY: `umask` is always safe to call and returns the previous process creation mask.
    unsafe {
        u32::from(umask(mask as u16))
    }
    #[cfg(not(unix))]
    {
        let _ = mask;
        0
    }
}

#[cfg(unix)]
pub(crate) unsafe fn temp_lock(stream: *mut c_void) {
    // SAFETY: Caller passes a valid open `DIR*` stream from `opendir`.
    unsafe {
        const LOCK_SH: i32 = 1;
        flock(dirfd(stream), LOCK_SH);
    }
}

const LOGLVL_DBG: i32 = 1;
const LOGLVL_WRN: i32 = 3;
const LOGLVL_ERR: i32 = 4;

pub(crate) unsafe fn temp_log(message: i32, path: *const u8, user: *const u8, number: i32) {
    // SAFETY: `path` and `user` are null or valid NUL-terminated C strings.
    unsafe {
        let p = if path.is_null() {
            ""
        } else {
            CStr::from_ptr(path.cast()).to_str().unwrap_or("")
        };
        let u = if user.is_null() {
            ""
        } else {
            CStr::from_ptr(user.cast()).to_str().unwrap_or("")
        };
        match message {
            0 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_DBG,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR is unset"),
                );
            }
            1 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR tempdir not a directory (or does not exist): \"{p}\""),
                );
            }
            2 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not owned by current user ({u}): {p}"),
                );
            }
            3 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not a directory: {p}"),
                );
            }
            4 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root has invalid permissions ({number:o}): {p}"),
                );
            }
            5 => {
                let err = CStr::from_ptr(UvError(number).message_ptr().cast())
                    .to_str()
                    .unwrap_or("");
                let _ = crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir create failed: {err}: {p}"),
                );
            }
            6 => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir disappeared (antivirus or broken cleanup job?): {p}"),
                );
            }
            7 => {
                let mut buf = [0u8; 96];
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E5431: tempdir disappeared ({number} times)"),
                );
                crate::message::msg_schedule_semsg_bytes(&buf[..n]);
            }
            _ => {}
        }
    }
}

pub(super) unsafe fn undo_limit() -> i64 {
    // SAFETY: Accessed on the editor main thread where global option `p_ur` is initialized.
    unsafe { *globals_retired::p_ur.get().cast_const().cast::<i64>() }
}

pub(super) fn bad_char_offset() -> usize {
    crate::value::window::BUFFER_START_ENCODING + size_of::<*mut c_void>()
}

pub(super) fn keep_filetype_offset() -> usize {
    crate::value::window::BUFFER_OPERATION_END + size_of::<Position>() + 3
}

pub(super) fn orig_mode_offset() -> usize {
    crate::value::window::READ_MTIME_NS + 16
}

pub(super) fn ro_locked_offset() -> usize {
    crate::options::BUFFER_READ_LOCK
}

pub(super) fn no_check_timestamps_ptr() -> *const i32 {
    globals_retired::no_check_timestamps
        .get()
        .cast_const()
        .cast()
}

pub(super) fn did_check_timestamps_ptr() -> *mut bool {
    globals_retired::did_check_timestamps.get().cast()
}

pub(super) fn need_check_timestamps_ptr() -> *mut bool {
    globals_retired::need_check_timestamps.get().cast()
}

pub(super) fn already_warned_ptr() -> *mut bool {
    ALREADY_WARNED.get()
}

pub(super) fn allbuf_lock_ptr() -> *mut i32 {
    globals_retired::allbuf_lock.get().cast()
}

pub(super) fn autoread_ptr() -> *const i32 {
    globals_retired::p_ar.get().cast_const().cast()
}

pub(super) const INPUT_EVENTS: [i32; 11] = [
    EVENT_BUFREADCMD,
    EVENT_FILEREADCMD,
    EVENT_BUFNEWFILE,
    EVENT_FILTERREADPRE,
    EVENT_STDINREADPRE,
    EVENT_BUFREADPRE,
    EVENT_FILEREADPRE,
    EVENT_FILTERREADPOST,
    EVENT_BUFREADPOST,
    EVENT_FILEREADPOST,
    EVENT_FILETYPE,
];

pub(super) fn deleted_offsets() -> [usize; 4] {
    let del0 = crate::storage::memline::DELETED_BYTES;
    let del1 = crate::storage::memline::DELETED_BYTES2;
    [
        del0,
        del1,
        del1 + size_of::<usize>(),
        del1 + 2 * size_of::<usize>(),
    ]
}

fn is_mode_dir(mode: u64) -> bool {
    mode & S_IFMT == S_IFDIR
}

#[cfg(unix)]
fn is_mode_symlink(mode: u64) -> bool {
    mode & S_IFMT == S_IFLNK
}

fn join_child_path_nul(base: &[u8], child: &[u8]) -> Vec<u8> {
    let mut full = Vec::with_capacity(base.len() + 1 + child.len() + 1);
    full.extend_from_slice(base);
    full.push(b'/');
    full.extend_from_slice(child);
    full.push(0);
    full
}

fn rename_temp_candidate(from: &[u8], suffix_idx: u8) -> Vec<u8> {
    let mut tmp = Vec::with_capacity(from.len() + 4);
    tmp.extend_from_slice(from);
    tmp.push(b'.');
    tmp.push(b'0' + suffix_idx);
    tmp.push(0);
    tmp
}

unsafe fn remove_recursive(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    unsafe {
        let mut st = MaybeUninit::<Stat>::zeroed();
        if !(reovim_os_fileinfo_link(name, st.as_mut_ptr()) && is_mode_dir(st.assume_init().mode)) {
            return if reovim_os_remove(name) == 0 { 0 } else { -1 };
        }
        let mut gap = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 0,
            growsize: 0,
            data: ptr::null_mut(),
        };
        if c_readdir_core(&raw mut gap, name, ptr::null_mut(), None) == 0 {
            return -1;
        }
        let mut ret = 0;
        let base = CStr::from_ptr(name.cast()).to_bytes();
        let count = usize::try_from(gap.len).unwrap_or(0);
        for i in 0..count {
            let entry = *gap.data.cast::<*mut u8>().add(i);
            let ebytes = CStr::from_ptr(entry.cast()).to_bytes();
            let full = join_child_path_nul(base, ebytes);
            if remove_recursive(full.as_ptr()) != 0 {
                ret = -1;
            }
            reovim_xfree(entry.cast());
        }
        reovim_xfree(gap.data.cast());
        if os_rmdir(name) != 0 {
            ret = -1;
        }
        ret
    }
}

pub unsafe extern "C-unwind" fn c_buf_check_timestamp(buf: *mut c_void) -> i32 {
    // SAFETY: Caller passes a valid buffer pointer.
    unsafe { timestamps::buffer(buf) }
}
pub unsafe extern "C-unwind" fn c_buf_reload(
    buf: *mut c_void,
    orig_mode: i32,
    reload_options: bool,
) {
    // SAFETY: Caller passes a valid buffer pointer.
    unsafe { reload::reload(buf, orig_mode, reload_options) }
}
fn is_dot_or_dotdot(name: &[u8]) -> bool {
    matches!(name, b"." | b"..")
}

#[cfg(unix)]
fn valid_symlink_len(n: isize, buf_len: usize) -> Option<usize> {
    let n = usize::try_from(n).ok()?;
    (n > 0 && n < buf_len).then_some(n)
}

unsafe fn buf_store_file_info_ref(buf: BufferRef, file_info: &Stat) {
    let (sec, nsec) = file_info.modified_time();
    let ptr = buf.as_ptr();
    // SAFETY: `buf` is a live `buf_T` with pinned metadata field offsets.
    unsafe {
        super::reovim_fileio_store_metadata(
            ptr.byte_add(crate::value::window::BUFFER_MODIFIED_SECONDS)
                .cast(),
            ptr.byte_add(crate::value::window::BUFFER_MODIFIED_NANOSECONDS)
                .cast(),
            ptr.byte_add(crate::value::window::READ_MTIME_NS + 8).cast(),
            ptr.byte_add(crate::value::window::READ_MTIME_NS + 16)
                .cast(),
            sec,
            nsec,
            file_info.size,
            file_info.mode,
        );
    }
}

pub unsafe extern "C" fn c_buf_store_file_info(buf: *mut c_void, file_info: *const Stat) {
    // SAFETY: Caller passes valid non-null `buf` and `file_info` pointers.
    unsafe { buf_store_file_info_ref(BufferRef::from_raw_unchecked(buf), &*file_info) }
}
pub unsafe extern "C-unwind" fn c_check_timestamps(focus: i32) -> i32 {
    // SAFETY: Global editor state is initialized.
    unsafe { timestamps::check(focus) }
}
pub unsafe extern "C-unwind" fn c_delete_recursive(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    unsafe { remove_recursive(name) }
}
pub unsafe extern "C-unwind" fn c_file_pat_to_reg_pat(
    pat: *const u8,
    pat_end: *const u8,
    allow_dirs: *mut u8,
    no_bslash: i32,
) -> *mut u8 {
    // SAFETY: Caller passes valid pattern pointers per `patterns::translate` contract.
    unsafe { patterns::translate(pat, pat_end, allow_dirs, no_bslash) }
}

pub unsafe extern "C" fn c_modname(fname: *const u8, ext: *const u8, prepend_dot: bool) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated extension and nullable filename pointer.
    unsafe { names::modname(fname, ext, prepend_dot) }
}
unsafe fn prep_exarg_ref(eap: *mut Exarg, buf: BufferRef) {
    let ptr = buf.as_ptr().cast_const();
    // SAFETY: `buf` is a live `buf_T` and `eap` is a valid writable `Exarg`.
    unsafe {
        let fenc = *ptr
            .byte_add(crate::options::BUFFER_ENCODING)
            .cast::<*const u8>();
        let ff_ptr = *ptr
            .byte_add(crate::options::BUFFER_FORMAT)
            .cast::<*const u8>();
        let ff = if ff_ptr.is_null() { 0 } else { *ff_ptr };
        let bad_char = *ptr.byte_add(bad_char_offset()).cast::<i32>();
        let bin = *ptr
            .byte_add(crate::value::window::BUFFER_BINARY)
            .cast::<i32>()
            != 0;
        encoding::reovim_fileio_prep_exarg(eap, fenc, ff, bad_char, bin);
    }
}

pub unsafe extern "C" fn c_prep_exarg(eap: *mut Exarg, buf: *const c_void) {
    // SAFETY: Caller passes valid `Exarg` and non-null `buf_T` pointers.
    unsafe { prep_exarg_ref(eap, BufferRef::from_raw_unchecked(buf.cast_mut())) }
}
pub unsafe extern "C" fn c_read_eintr(fd: i32, buf: *mut c_void, bufsize: usize) -> isize {
    // SAFETY: Caller passes valid writable buffer of at least `bufsize` bytes.
    unsafe { reovim_fileio_read_eintr(fd, buf.cast(), bufsize, errno_ptr(), EINTR) }
}
pub unsafe extern "C-unwind" fn c_readdir_core(
    gap: *mut GArray,
    path: *const u8,
    context: *mut c_void,
    checkitem: Option<unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> i32>,
) -> i32 {
    // SAFETY: Caller passes valid `gap`, NUL-terminated `path`, and optional `checkitem` callback.
    unsafe {
        reovim_ga_init(gap, size_of::<*mut u8>() as i32, 20);
        let mut request = MaybeUninit::<Request>::uninit();
        let dir = request.as_mut_ptr().cast();
        if !os_scandir(dir, path) {
            directory_error(path);
            return 0;
        }
        loop {
            let name = crate::filesystem::operations::os_scandir_next(dir);
            if name.is_null() {
                break;
            }
            if is_dot_or_dotdot(CStr::from_ptr(name.cast()).to_bytes()) {
                continue;
            }
            if let Some(check) = checkitem {
                let result = check(context, name);
                if result < 0 {
                    break;
                }
                if result == 0 {
                    continue;
                }
            }
            reovim_ga_grow(gap, 1);
            (*gap)
                .data
                .cast::<*mut u8>()
                .add((*gap).len as usize)
                .write(reovim_xstrdup(name));
            (*gap).len += 1;
        }
        os_closedir(dir);
        if (*gap).len > 0 {
            crate::text::reovim_sort_strings((*gap).data.cast(), (*gap).len);
        }
        1
    }
}
pub unsafe extern "C-unwind" fn c_readfile(
    fname: *mut u8,
    sfname: *mut u8,
    from: i32,
    lines_to_skip: i32,
    lines_to_read: i32,
    eap: *mut Exarg,
    flags: i32,
    silent: bool,
) -> i32 {
    // SAFETY: Caller passes valid file path pointers and optional `Exarg` on the main thread.
    unsafe {
        read::reovim_fileio_read(
            fname,
            sfname,
            from,
            lines_to_skip,
            lines_to_read,
            eap,
            flags,
            silent,
        )
    }
}
pub unsafe extern "C-unwind" fn c_set_file_options(set_options: bool, eap: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer on the main thread.
    unsafe { encoding::reovim_fileio_set_options(set_options, eap) }
}
pub unsafe extern "C-unwind" fn c_set_forced_fenc(eap: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer.
    unsafe { encoding::reovim_fileio_set_encoding(eap, K_OPT_FILEENCODING) }
}
pub unsafe extern "C-unwind" fn c_shorten_buf_fname(
    buf: *mut c_void,
    dirname: *mut u8,
    force: i32,
) {
    // SAFETY: Caller passes valid buffer and directory path pointers.
    unsafe { names::shorten(buf, dirname, force) }
}
pub unsafe extern "C-unwind" fn c_shorten_fnames(force: i32) {
    // SAFETY: Global buffer list is initialized.
    unsafe {
        let mut dirname = vec![0u8; MAXPATHL];
        names::shorten_all(force, dirname.as_mut_ptr());
    }
}
pub unsafe extern "C" fn c_time_differs(file_info: *const Stat, mtime: i64, mtime_ns: i64) -> bool {
    // SAFETY: Caller passes a valid `Stat` pointer.
    let (sec, nsec) = unsafe { (*file_info).modified_time() };
    #[cfg(target_os = "linux")]
    const SLOP: u64 = 1;
    #[cfg(not(target_os = "linux"))]
    const SLOP: u64 = 0;
    super::reovim_fileio_time_differs(sec, nsec, mtime, mtime_ns, SLOP)
}
pub unsafe extern "C" fn c_vim_copyfile(from: *const u8, to: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated source and destination path pointers.
    unsafe {
        #[cfg(unix)]
        {
            let mut st = MaybeUninit::<Stat>::zeroed();
            if reovim_os_fileinfo_link(from, st.as_mut_ptr())
                && is_mode_symlink(st.assume_init().mode)
            {
                let mut link = vec![0u8; MAXPATHL + 1];
                let n = readlink(from, link.as_mut_ptr(), MAXPATHL);
                let Some(n) = valid_symlink_len(n, link.len()) else {
                    return 0;
                };
                link[n] = 0;
                return i32::from(symlink(link.as_ptr(), to) == 0);
            }
        }
        let acl = crate::filesystem::attributes::reovim_os_get_acl(from);
        let copied = reovim_os_copy(from, to, UV_FS_COPYFILE_EXCL) == 0;
        if copied {
            crate::filesystem::attributes::reovim_os_set_acl(to, acl);
        }
        crate::filesystem::attributes::reovim_os_free_acl(acl);
        i32::from(copied)
    }
}
pub unsafe extern "C-unwind" fn c_vim_deltempdir() {
    // SAFETY: Global `VIM_TEMPDIR` and `vim_tempdir_dp` are owned by this module.
    unsafe {
        let dir = *VIM_TEMPDIR.get();
        if dir.is_null() {
            return;
        }
        #[cfg(unix)]
        if !(*vim_tempdir_dp.get()).is_null() {
            closedir(*vim_tempdir_dp.get());
            *vim_tempdir_dp.get() = ptr::null_mut();
        }
        *crate::paths::native::tail(dir).sub(1) = 0;
        remove_recursive(dir);
        reovim_xfree(dir.cast());
        *VIM_TEMPDIR.get() = ptr::null_mut();
    }
}
pub unsafe extern "C" fn c_vim_fgets(buf: *mut u8, size: i32, fp: *mut c_void) -> bool {
    // SAFETY: Caller passes valid output buffer and `FILE*` pointer.
    unsafe { stdio::reovim_fileio_fgets(buf, size, fp, errno_ptr().cast_mut(), EINTR) }
}
pub unsafe extern "C" fn c_vim_rename(from: *const u8, to: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated source and destination path pointers.
    unsafe {
        let mut use_tmp = false;
        if crate::paths::native::fnamecmp(from, to) == 0 {
            if *globals_retired::p_fic.get().cast_const().cast::<i32>() == 0
                || CStr::from_ptr(crate::paths::native::tail(from).cast())
                    == CStr::from_ptr(crate::paths::native::tail(to).cast())
            {
                return 0;
            }
            use_tmp = true;
        }
        let mut src = MaybeUninit::<Stat>::zeroed();
        if !reovim_os_fileinfo(from, src.as_mut_ptr()) {
            return -1;
        }
        let src = src.assume_init();
        let mut dst = MaybeUninit::<Stat>::zeroed();
        if reovim_os_fileinfo(to, dst.as_mut_ptr())
            && reovim_os_fileinfo_id_equal(&raw const src, dst.as_ptr())
        {
            use_tmp = true;
        }
        if use_tmp {
            let from_bytes = CStr::from_ptr(from.cast()).to_bytes();
            for n in 0u8..10 {
                let tmp = rename_temp_candidate(from_bytes, n);
                let mut probe = MaybeUninit::<Stat>::zeroed();
                if !reovim_os_fileinfo(tmp.as_ptr(), probe.as_mut_ptr())
                    && os_rename(from, tmp.as_ptr()) != 0
                {
                    if os_rename(tmp.as_ptr(), to) != 0 {
                        return 0;
                    }
                    os_rename(tmp.as_ptr(), from);
                    return -1;
                }
            }
            return -1;
        }
        reovim_os_remove(to);
        if os_rename(from, to) != 0 {
            return 0;
        }
        if c_vim_copyfile(from, to) == 0 {
            return -1;
        }
        let mut again = MaybeUninit::<Stat>::zeroed();
        if reovim_os_fileinfo(from, again.as_mut_ptr()) {
            reovim_os_remove(from);
        }
        0
    }
}
pub unsafe extern "C-unwind" fn c_vim_tempname() -> *mut u8 {
    // SAFETY: Called on the editor main thread with initialized temp directory state.
    unsafe { crate::filesystem::tempdir::tempname() }
}
pub unsafe extern "C" fn c_write_eintr(fd: i32, buf: *const c_void, bufsize: usize) -> isize {
    // SAFETY: Caller passes a readable `buf` of at least `bufsize` bytes.
    unsafe {
        crate::filesystem::descriptors::reovim_fileio_write_eintr(
            fd,
            buf.cast(),
            bufsize,
            errno_ptr(),
            EINTR,
        )
    }
}
pub unsafe extern "C" fn c_write_lnum_adjust(offset: i32) {
    // SAFETY: Called on the main thread with a valid current buffer pointer.
    unsafe {
        let curbuf = *crate::value::window::host::current_buf();
        super::reovim_fileio_adjust_write_line(
            curbuf
                .byte_add(crate::value::window::BUFFER_NOEOL_LINE)
                .cast(),
            offset,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_predicates_classify_dir_and_symlink() {
        assert!(is_mode_dir(S_IFDIR | 0o755));
        assert!(!is_mode_dir(S_IFREG | 0o644));
        #[cfg(unix)]
        {
            assert!(is_mode_symlink(S_IFLNK | 0o777));
            assert!(!is_mode_symlink(S_IFDIR | 0o755));
        }
    }

    #[test]
    fn path_builders_append_nul_and_suffix() {
        assert_eq!(join_child_path_nul(b"/tmp/a", b"b.txt"), b"/tmp/a/b.txt\0");
        assert_eq!(rename_temp_candidate(b"Foo.txt", 3), b"Foo.txt.3\0");
        assert!(is_dot_or_dotdot(b"."));
        assert!(is_dot_or_dotdot(b".."));
        assert!(!is_dot_or_dotdot(b"..."));
        assert!(!is_dot_or_dotdot(b"a"));
        #[cfg(unix)]
        {
            assert_eq!(valid_symlink_len(-1, 16), None);
            assert_eq!(valid_symlink_len(0, 16), None);
            assert_eq!(valid_symlink_len(16, 16), None);
            assert_eq!(valid_symlink_len(5, 16), Some(5));
        }
    }
}
