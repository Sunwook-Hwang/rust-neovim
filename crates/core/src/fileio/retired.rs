//! Direct C entry points and globals (`vim_tempdir_dp`) for retired `fileio.c`.
use super::{encoding, names, patterns, read, reload, stdio};
use crate::{
    allocation::reovim_xmemdupz,
    filesystem::{
        Stat,
        operations::{
            reovim_os_copy, reovim_os_remove, reovim_os_rename as os_rename,
            reovim_os_rmdir as os_rmdir,
        },
        reovim_fileio_read_eintr, reovim_os_fileinfo, reovim_os_fileinfo_id_equal,
        reovim_os_fileinfo_link,
    },
    garray::{GArray, reovim_ga_grow, reovim_ga_init},
    message::{FormatArg, emsg, semsg_fmt, smsg_fmt},
    startup::globals_retired,
    value::abi_types::Exarg,
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};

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
pub static vim_tempdir_dp: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

#[inline]
pub(super) fn msg_listdo_overwrite() -> i32 {
    reovim_base::editor_globals::msg_listdo_overwrite()
}
#[inline]
pub(super) fn stdin_fd() -> i32 {
    reovim_base::editor_globals::stdin_fd()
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

use crate::runtime_rs::uv::error::UvError;

#[cfg(unix)]
use crate::ffi::libc_ext::{closedir, dirfd, dup, flock, readlink, symlink, umask};

use reovim_storage::filesystem_buffered::errno_ptr;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConversionError {
    MissingTempFile,
    ConvertFailed,
    ReadOutputFailed,
}

impl ConversionError {
    pub(super) const fn from_code(code: i32) -> Self {
        match code {
            0 => Self::MissingTempFile,
            1 => Self::ConvertFailed,
            _ => Self::ReadOutputFailed,
        }
    }

    pub(super) const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::MissingTempFile => c"Can't find temp file for conversion",
            Self::ConvertFailed => c"Conversion with 'charconvert' failed",
            Self::ReadOutputFailed => c"can't read output of 'charconvert'",
        }
    }
}

pub(super) fn read_conversion_error(code: i32) -> &'static CStr {
    ConversionError::from_code(code).as_cstr()
}

/// Typed classification of the file mode passed to `readfile`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileInputKind {
    Regular,
    Fifo,
    Socket,
    CharSpecial,
    Directory,
    Other,
}

impl FileInputKind {
    pub(super) const fn from_perm(perm: i32) -> Self {
        let mode = (perm as u64) & S_IFMT;
        if mode == S_IFREG {
            Self::Regular
        } else if mode == S_IFIFO {
            Self::Fifo
        } else if mode == S_IFSOCK {
            Self::Socket
        } else if cfg!(unix) && mode == S_IFCHR {
            Self::CharSpecial
        } else if mode == S_IFDIR {
            Self::Directory
        } else {
            Self::Other
        }
    }

    pub(super) const fn is_readable_directly(self) -> bool {
        matches!(self, Self::Regular | Self::Fifo | Self::Socket)
    }

    pub(super) const fn special_tag(self) -> Option<FileInputMsg> {
        match self {
            Self::Fifo => Some(FileInputMsg::Fifo),
            Self::Socket => Some(FileInputMsg::Socket),
            Self::CharSpecial => Some(FileInputMsg::CharSpecial),
            Self::Regular | Self::Directory | Self::Other => None,
        }
    }
}

pub(super) unsafe extern "C" fn file_restore_stdin() {
    #[cfg(unix)]
    // SAFETY: Duplicates stderr (fd 2) to restore a closed stdin descriptor after reading stdin.
    unsafe {
        let _ = dup(2);
    }
}

/// Typed status/error messages emitted during `readfile` (replacing magic integer IDs `0..=23`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileInputMsg {
    Empty,
    IllegalFileName,
    IsDirectory,
    IsNotFile,
    New,
    NewDirectory,
    FileTooBig,
    PermissionDenied,
    ReadPreUnreadable,
    ReadPreChangedBuf,
    Fifo,
    Socket,
    CharSpecial,
    Ro,
    ReadOnly,
    NoEol,
    CrMissing,
    LongLinesSplit,
    NotConverted,
    Converted,
    ReadErrors,
    Interrupted,
}

impl FileInputMsg {
    pub(super) const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::Empty => c"",
            Self::IllegalFileName => c"Illegal file name",
            Self::IsDirectory => c"is a directory",
            Self::IsNotFile => c"is not a file",
            Self::New => c"[New]",
            Self::NewDirectory => c"[New DIRECTORY]",
            Self::FileTooBig => c"[File too big]",
            Self::PermissionDenied => c"[Permission Denied]",
            Self::ReadPreUnreadable => c"E200: *ReadPre autocommands made the file unreadable",
            Self::ReadPreChangedBuf => {
                c"E201: *ReadPre autocommands must not change current buffer"
            }
            Self::Fifo => c"[fifo]",
            Self::Socket => c"[socket]",
            Self::CharSpecial => c"[character special]",
            Self::Ro => c"[RO]",
            Self::ReadOnly => c"[readonly]",
            Self::NoEol => c"[noeol]",
            Self::CrMissing => c"[CR missing]",
            Self::LongLinesSplit => c"[long lines split]",
            Self::NotConverted => c"[NOT converted]",
            Self::Converted => c"[converted]",
            Self::ReadErrors => c"[READ ERRORS]",
            Self::Interrupted => c"Interrupted",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimestampMsg {
    NoLongerAvailable,
    ChangedBoth,
    ChangedFile,
    ChangedMode,
    HelpW12,
    HelpW11,
    HelpW16,
    CreatedAfter,
    DialogTitle,
    DialogButtons,
    BufferDeleted,
}

impl TimestampMsg {
    pub(super) const fn as_cstr(self) -> &'static CStr {
        match self {
            Self::NoLongerAvailable => c"E211: File \"%s\" no longer available",
            Self::ChangedBoth => {
                c"W12: Warning: File \"%s\" has changed and the buffer was changed in Vim as well"
            }
            Self::ChangedFile => c"W11: Warning: File \"%s\" has changed since editing started",
            Self::ChangedMode => {
                c"W16: Warning: Mode of file \"%s\" has changed since editing started"
            }
            Self::HelpW12 => c"See \":help W12\" for more info.",
            Self::HelpW11 => c"See \":help W11\" for more info.",
            Self::HelpW16 => c"See \":help W16\" for more info.",
            Self::CreatedAfter => {
                c"W13: Warning: File \"%s\" has been created after editing started"
            }
            Self::DialogTitle => c"Warning",
            Self::DialogButtons => c"&OK\n&Load File\nLoad File &and Options",
            Self::BufferDeleted => c"E246: FileChangedShell autocommand deleted buffer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReloadError {
    PrepareFailed,
    ReloadFailed,
}

impl ReloadError {
    const fn format_cstr(self) -> &'static CStr {
        match self {
            Self::PrepareFailed => c"E462: Could not prepare for reloading \"%s\"",
            Self::ReloadFailed => c"E321: Could not reload \"%s\"",
        }
    }
}

pub(super) unsafe fn reload_error(kind: ReloadError, name: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated `name` on the main thread.
    unsafe {
        semsg_fmt(kind.format_cstr().as_ptr().cast(), &[FormatArg::Str(name)]);
    }
}

pub unsafe extern "C-unwind" fn directory_error(path: *const u8) {
    // SAFETY: Caller passes a valid NUL-terminated `path` on the main thread.
    unsafe {
        smsg_fmt(
            0,
            c"E484: Can't open file %s".as_ptr().cast(),
            &[FormatArg::Str(path)],
        );
    }
}

pub(crate) fn temp_mask(mask: u32) -> u32 {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TempLogEvent {
    TmpdirUnset,
    TmpdirNotDir,
    RootNotOwned,
    RootNotDir,
    RootBadPerms(i32),
    CreateFailed(i32),
    Disappeared,
    DisappearedNotice(i32),
}

pub(crate) unsafe fn temp_log(event: TempLogEvent, path: *const u8, user: *const u8) {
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
        match event {
            TempLogEvent::TmpdirUnset => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_DBG,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR is unset"),
                );
            }
            TempLogEvent::TmpdirNotDir => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_WRN,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR tempdir not a directory (or does not exist): \"{p}\""),
                );
            }
            TempLogEvent::RootNotOwned => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not owned by current user ({u}): {p}"),
                );
            }
            TempLogEvent::RootNotDir => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not a directory: {p}"),
                );
            }
            TempLogEvent::RootBadPerms(perm) => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root has invalid permissions ({perm:o}): {p}"),
                );
            }
            TempLogEvent::CreateFailed(code) => {
                let err = CStr::from_ptr(UvError(code).message_ptr().cast())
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
            TempLogEvent::Disappeared => {
                let _ = crate::logging::log_fmt(
                    LOGLVL_ERR,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir disappeared (antivirus or broken cleanup job?): {p}"),
                );
            }
            TempLogEvent::DisappearedNotice(count) => {
                let mut buf = [0u8; 96];
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("E5431: tempdir disappeared ({count} times)"),
                );
                crate::message::msg_schedule_semsg_bytes(&buf[..n]);
            }
        }
    }
}

pub(super) unsafe fn undo_limit() -> i64 {
    // SAFETY: Accessed on the editor main thread where global option `p_ur` is initialized.
    unsafe { *globals_retired::p_ur.get().cast_const().cast::<i64>() }
}

pub(super) fn did_check_timestamps_ptr() -> *mut bool {
    globals_retired::did_check_timestamps.get().cast()
}

pub(super) fn autoread_ptr() -> *const i32 {
    globals_retired::p_ar.get().cast_const().cast()
}

/// Typed autocmd events fired across `readfile` (replacing magic `INPUT_EVENTS[0..=10]` indices).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileReadEvent {
    BufReadCmd,
    FileReadCmd,
    BufNewFile,
    FilterReadPre,
    StdinReadPre,
    BufReadPre,
    FileReadPre,
    FilterReadPost,
    BufReadPost,
    FileReadPost,
    FileType,
}

impl FileReadEvent {
    pub(super) const fn event_id(self) -> i32 {
        match self {
            Self::BufReadCmd => EVENT_BUFREADCMD,
            Self::FileReadCmd => EVENT_FILEREADCMD,
            Self::BufNewFile => EVENT_BUFNEWFILE,
            Self::FilterReadPre => EVENT_FILTERREADPRE,
            Self::StdinReadPre => EVENT_STDINREADPRE,
            Self::BufReadPre => EVENT_BUFREADPRE,
            Self::FileReadPre => EVENT_FILEREADPRE,
            Self::FilterReadPost => EVENT_FILTERREADPOST,
            Self::BufReadPost => EVENT_BUFREADPOST,
            Self::FileReadPost => EVENT_FILEREADPOST,
            Self::FileType => EVENT_FILETYPE,
        }
    }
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

#[cfg(unix)]
fn bytes_to_path(path_bytes: &[u8]) -> Option<&std::path::Path> {
    use std::os::unix::ffi::OsStrExt;
    Some(std::path::Path::new(std::ffi::OsStr::from_bytes(
        path_bytes,
    )))
}

#[cfg(not(unix))]
fn bytes_to_path(path_bytes: &[u8]) -> Option<&std::path::Path> {
    std::str::from_utf8(path_bytes)
        .ok()
        .map(std::path::Path::new)
}

/// Pure Safe Rust directory scanner replacing `MaybeUninit<Request>` + `os_scandir` +
/// `GArray`/`reovim_sort_strings`. Returns lexicographically sorted entry basenames.
/// `filter` receives each NUL-terminated entry name: `< 0` stops scanning, `0` skips, `> 0` keeps.
pub fn read_dir_entries_filtered(
    path_bytes: &[u8],
    mut filter: impl FnMut(&[u8]) -> i32,
) -> std::io::Result<Vec<Vec<u8>>> {
    let path = bytes_to_path(path_bytes).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid UTF-8 path")
    })?;
    let iter = std::fs::read_dir(path)?;
    let mut entries = Vec::with_capacity(20);
    let mut scratch = Vec::new();
    for item in iter {
        let Ok(entry) = item else {
            continue;
        };
        let file_name = entry.file_name();
        let bytes = file_name.as_encoded_bytes();
        if is_dot_or_dotdot(bytes) {
            continue;
        }
        scratch.clear();
        scratch.extend_from_slice(bytes);
        scratch.push(0);
        let verdict = filter(&scratch);
        if verdict < 0 {
            break;
        }
        if verdict == 0 {
            continue;
        }
        entries.push(bytes.to_vec());
    }
    entries.sort();
    Ok(entries)
}

fn stat_path(path: *const u8) -> Option<Stat> {
    let mut st = Stat::default();
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    unsafe { reovim_os_fileinfo(path, &mut st) }.then_some(st)
}

fn stat_link(path: *const u8) -> Option<Stat> {
    let mut st = Stat::default();
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    unsafe { reovim_os_fileinfo_link(path, &mut st) }.then_some(st)
}

pub unsafe extern "C-unwind" fn remove_recursive(name: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path pointer.
    unsafe {
        if !stat_link(name).is_some_and(|st| is_mode_dir(st.mode)) {
            return if reovim_os_remove(name) == 0 { 0 } else { -1 };
        }
        let base = CStr::from_ptr(name.cast()).to_bytes();
        let Ok(entries) = read_dir_entries_filtered(base, |_| 1) else {
            directory_error(name);
            return -1;
        };
        let mut ret = 0;
        for entry in &entries {
            let full = join_child_path_nul(base, entry);
            if remove_recursive(full.as_ptr()) != 0 {
                ret = -1;
            }
        }
        if os_rmdir(name) != 0 {
            ret = -1;
        }
        ret
    }
}

pub use super::timestamps::buffer as c_buf_check_timestamp;
pub(crate) use reload::reload as c_buf_reload;
fn is_dot_or_dotdot(name: &[u8]) -> bool {
    matches!(name, b"." | b"..")
}

#[cfg(unix)]
fn valid_symlink_len(n: isize, buf_len: usize) -> Option<usize> {
    let n = usize::try_from(n).ok()?;
    (n > 0 && n < buf_len).then_some(n)
}

fn buf_store_file_info_live(buf: &mut LiveBufferMut<'_>, file_info: &Stat) {
    let (sec, nsec) = file_info.modified_time();
    super::store_buffer_metadata(buf, sec, nsec, file_info.size, file_info.mode);
}

pub unsafe extern "C" fn c_buf_store_file_info(buf: *mut c_void, file_info: *const Stat) {
    // SAFETY: Caller passes valid non-null `buf` and `file_info` pointers on the main thread.
    unsafe {
        if let Some(mut live_buf) = LiveBufferMut::from_raw(buf) {
            buf_store_file_info_live(&mut live_buf, &*file_info);
        }
    }
}
pub use super::timestamps::check as c_check_timestamps;
pub use patterns::translate as c_file_pat_to_reg_pat;
pub use remove_recursive as c_delete_recursive;

pub use super::names::modname as c_modname;
pub unsafe extern "C" fn c_prep_exarg(eap: *mut Exarg, buf: *const c_void) {
    // SAFETY: Caller passes valid `Exarg` and non-null `buf_T` pointers on the main thread.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buf.cast_mut()) else {
            return;
        };
        let fenc = live_buf.read(buf::ENCODING).cast_const();
        let ff_ptr = live_buf.read(buf::FORMAT).cast_const();
        let ff = if ff_ptr.is_null() { 0 } else { *ff_ptr };
        let bad_char = live_buf.read(buf::BAD_CHAR);
        let bin = live_buf.read(buf::BINARY) != 0;
        encoding::reovim_fileio_prep_exarg(eap, fenc, ff, bad_char, bin);
    }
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
        let path_bytes = CStr::from_ptr(path.cast()).to_bytes();
        let Ok(entries) = read_dir_entries_filtered(path_bytes, |nul_name| {
            checkitem.map_or(1, |check| check(context, nul_name.as_ptr()))
        }) else {
            directory_error(path);
            return 0;
        };
        if !entries.is_empty() {
            reovim_ga_grow(gap, entries.len() as i32);
            let out = (*gap).data.cast::<*mut u8>();
            for (i, entry) in entries.iter().enumerate() {
                out.add(i)
                    .write(reovim_xmemdupz(entry.as_ptr().cast(), entry.len()).cast());
            }
            (*gap).len = entries.len() as i32;
        }
        1
    }
}
pub use encoding::reovim_fileio_set_options as c_set_file_options;
pub use read::reovim_fileio_read as c_readfile;
pub unsafe extern "C-unwind" fn c_set_forced_fenc(eap: *mut Exarg) {
    // SAFETY: Caller passes a valid `Exarg` pointer.
    unsafe { encoding::reovim_fileio_set_encoding(eap, K_OPT_FILEENCODING) }
}
pub use names::shorten as c_shorten_buf_fname;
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
            if stat_link(from).is_some_and(|st| is_mode_symlink(st.mode)) {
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
    let Some(dir) = crate::filesystem::tempdir::take_dir_for_delete() else {
        return;
    };
    // SAFETY: `vim_tempdir_dp` is owned by this module and `dir` is NUL-terminated.
    unsafe {
        #[cfg(unix)]
        {
            let dp = vim_tempdir_dp.swap(ptr::null_mut(), Ordering::Relaxed);
            if !dp.is_null() {
                closedir(dp);
            }
        }
        remove_recursive(dir.as_ptr());
    }
}
pub unsafe extern "C" fn c_vim_fgets(buf: *mut u8, size: i32, fp: *mut c_void) -> bool {
    // SAFETY: Caller passes valid output buffer and `FILE*` pointer.
    unsafe { stdio::reovim_fileio_fgets(buf, size, fp, errno_ptr(), EINTR) }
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
        let Some(src) = stat_path(from) else {
            return -1;
        };
        if let Some(dst) = stat_path(to)
            && reovim_os_fileinfo_id_equal(&raw const src, &raw const dst)
        {
            use_tmp = true;
        }
        if use_tmp {
            let from_bytes = CStr::from_ptr(from.cast()).to_bytes();
            for n in 0u8..10 {
                let tmp = rename_temp_candidate(from_bytes, n);
                if stat_path(tmp.as_ptr()).is_none() && os_rename(from, tmp.as_ptr()) != 0 {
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
        if stat_path(from).is_some() {
            reovim_os_remove(from);
        }
        0
    }
}
pub use crate::filesystem::tempdir::tempname as c_vim_tempname;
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
pub extern "C" fn c_write_lnum_adjust(offset: i32) {
    if let Some(mut curbuf) = crate::value::window::host::curbuf_live_mut() {
        let line = curbuf.read(buf::NOEOL_LINE);
        if line != 0 {
            curbuf.write(buf::NOEOL_LINE, line + offset);
        }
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

    #[test]
    fn read_dir_entries_filtered_sorts_and_filters_entries() {
        let dir =
            std::env::temp_dir().join(format!("rvim_b113_readdir_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("zebra.txt"), b"z").unwrap();
        std::fs::write(dir.join("alpha.txt"), b"a").unwrap();
        std::fs::write(dir.join("skip.tmp"), b"s").unwrap();

        let dir_bytes = dir.as_os_str().as_encoded_bytes();
        let all = read_dir_entries_filtered(dir_bytes, |_| 1).unwrap();
        assert_eq!(
            all,
            vec![
                b"alpha.txt".to_vec(),
                b"skip.tmp".to_vec(),
                b"zebra.txt".to_vec(),
            ]
        );

        let filtered = read_dir_entries_filtered(dir_bytes, |nul_name| {
            assert_eq!(nul_name.last(), Some(&0));
            i32::from(nul_name.ends_with(b".txt\0"))
        })
        .unwrap();
        assert_eq!(filtered, vec![b"alpha.txt".to_vec(), b"zebra.txt".to_vec()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typed_fileio_messages_preserve_exact_vim_strings() {
        assert_eq!(
            ConversionError::from_code(0).as_cstr(),
            c"Can't find temp file for conversion"
        );
        assert_eq!(
            ConversionError::from_code(1).as_cstr(),
            c"Conversion with 'charconvert' failed"
        );
        assert_eq!(
            ConversionError::from_code(99).as_cstr(),
            c"can't read output of 'charconvert'"
        );
        assert_eq!(
            TimestampMsg::NoLongerAvailable.as_cstr(),
            c"E211: File \"%s\" no longer available"
        );
        assert_eq!(TimestampMsg::DialogTitle.as_cstr(), c"Warning");
        assert_eq!(
            TimestampMsg::BufferDeleted.as_cstr(),
            c"E246: FileChangedShell autocommand deleted buffer"
        );
        assert_eq!(
            ReloadError::PrepareFailed.format_cstr(),
            c"E462: Could not prepare for reloading \"%s\""
        );
        assert_eq!(
            ReloadError::ReloadFailed.format_cstr(),
            c"E321: Could not reload \"%s\""
        );
    }

    #[test]
    fn file_input_kind_msg_and_read_events_preserve_exact_contracts() {
        assert_eq!(
            FileInputKind::from_perm(S_IFREG as i32 | 0o644),
            FileInputKind::Regular
        );
        assert!(FileInputKind::Regular.is_readable_directly());
        assert_eq!(FileInputKind::Regular.special_tag(), None);

        assert_eq!(
            FileInputKind::from_perm(S_IFIFO as i32),
            FileInputKind::Fifo
        );
        assert!(FileInputKind::Fifo.is_readable_directly());
        assert_eq!(FileInputKind::Fifo.special_tag(), Some(FileInputMsg::Fifo));

        assert_eq!(
            FileInputKind::from_perm(S_IFSOCK as i32),
            FileInputKind::Socket
        );
        assert_eq!(
            FileInputKind::Socket.special_tag(),
            Some(FileInputMsg::Socket)
        );

        assert_eq!(
            FileInputKind::from_perm(S_IFDIR as i32),
            FileInputKind::Directory
        );
        assert!(!FileInputKind::Directory.is_readable_directly());
        assert_eq!(FileInputKind::Directory.special_tag(), None);

        assert_eq!(FileInputMsg::Empty.as_cstr(), c"");
        assert_eq!(FileInputMsg::IsDirectory.as_cstr(), c"is a directory");
        assert_eq!(FileInputMsg::New.as_cstr(), c"[New]");
        assert_eq!(FileInputMsg::NewDirectory.as_cstr(), c"[New DIRECTORY]");
        assert_eq!(FileInputMsg::FileTooBig.as_cstr(), c"[File too big]");
        assert_eq!(
            FileInputMsg::ReadPreUnreadable.as_cstr(),
            c"E200: *ReadPre autocommands made the file unreadable"
        );
        assert_eq!(FileInputMsg::Ro.as_cstr(), c"[RO]");
        assert_eq!(FileInputMsg::ReadOnly.as_cstr(), c"[readonly]");
        assert_eq!(FileInputMsg::NoEol.as_cstr(), c"[noeol]");
        assert_eq!(FileInputMsg::ReadErrors.as_cstr(), c"[READ ERRORS]");
        assert_eq!(FileInputMsg::Interrupted.as_cstr(), c"Interrupted");

        assert_eq!(FileReadEvent::BufReadCmd.event_id(), EVENT_BUFREADCMD);
        assert_eq!(FileReadEvent::FileReadCmd.event_id(), EVENT_FILEREADCMD);
        assert_eq!(FileReadEvent::BufNewFile.event_id(), EVENT_BUFNEWFILE);
        assert_eq!(FileReadEvent::FilterReadPre.event_id(), EVENT_FILTERREADPRE);
        assert_eq!(FileReadEvent::StdinReadPre.event_id(), EVENT_STDINREADPRE);
        assert_eq!(FileReadEvent::BufReadPre.event_id(), EVENT_BUFREADPRE);
        assert_eq!(FileReadEvent::FileReadPre.event_id(), EVENT_FILEREADPRE);
        assert_eq!(
            FileReadEvent::FilterReadPost.event_id(),
            EVENT_FILTERREADPOST
        );
        assert_eq!(FileReadEvent::BufReadPost.event_id(), EVENT_BUFREADPOST);
        assert_eq!(FileReadEvent::FileReadPost.event_id(), EVENT_FILEREADPOST);
        assert_eq!(FileReadEvent::FileType.event_id(), EVENT_FILETYPE);
    }
}
