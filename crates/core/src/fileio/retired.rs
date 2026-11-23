//! Direct C entry points, globals (`vim_tempdir_dp`, `reovim_file_pattern_host`), and host structs for retired `fileio.c`.
use super::{
    encoding,
    messages::MessageHost,
    names::{self, NameHost},
    patterns::PatternHost,
    read::{self, Host as InputHost},
    read_stream::StreamHost,
    read_support::ReadHost,
    reload::ReloadHost,
    stdio,
    timestamps::TimestampHost,
};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xstrdup},
    autocmd::dispatch::DispatchHost,
    command::ranges::Exarg,
    ex_eval::ExceptionHost,
    filesystem::{
        Stat,
        operations::{reovim_os_copy, reovim_os_remove},
        reovim_fileio_read_eintr, reovim_os_fileinfo, reovim_os_fileinfo_id_equal,
        reovim_os_fileinfo_link,
        tempdir::TempHost,
    },
    garray::{ArrayHost, GArray, reovim_ga_grow, reovim_ga_init},
    message::{FormatArg, Host as MessageCoreHost, emsg, semsg_fmt, smsg_fmt},
    options::OptionHost,
    paths::NativePathHost,
    screen::ScreenHost,
    storage::{memfile::Host as MemfileHost, memline::Host as MemlineHost},
    value::{
        mbyte::{MbyteHost, Position},
        window::reovim_window_host,
    },
};
use core::{
    ffi::{CStr, c_long, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
use std::sync::OnceLock;

#[cfg(target_os = "macos")]
const MAXPATHL: usize = 1024;
#[cfg(all(unix, not(target_os = "macos")))]
const MAXPATHL: usize = 4096;
#[cfg(windows)]
const MAXPATHL: usize = 1024;

const BASENAMELEN: usize = 250;
const TEMP_FILE_PATH_MAXLEN: usize = 256;
const NAMEBUFF_SIZE: usize = 4096;
const BF_NOTEDITED: i32 = 8;
const UPD_NOT_VALID: i32 = 40;
const K_OPT_FILEENCODING: i32 = 92;
const VV_FCS_REASON: i32 = 38;
const VV_FCS_CHOICE: i32 = 39;
const MODE_NORMAL_BUSY: i32 = 4097;
const K_UI_MESSAGES: i32 = 4;
const VIM_WARNING: i32 = 2;
const UV_FS_COPYFILE_EXCL: i32 = 1;
const UV_EOF: i32 = -4095;

#[cfg(unix)]
const O_RDONLY: i32 = 0;
#[cfg(windows)]
const O_RDONLY: i32 = 0;

#[cfg(unix)]
const EINTR: i32 = 4;
#[cfg(windows)]
const EINTR: i32 = 4;

#[cfg(unix)]
const UV_ENOENT: i32 = -2;
#[cfg(windows)]
const UV_ENOENT: i32 = -4058;

#[cfg(unix)]
const UV_EFBIG: i32 = -27;
#[cfg(windows)]
const UV_EFBIG: i32 = -4037;

#[cfg(target_os = "macos")]
const UV_EOVERFLOW: i32 = -84;
#[cfg(all(unix, not(target_os = "macos")))]
const UV_EOVERFLOW: i32 = -75;
#[cfg(windows)]
const UV_EOVERFLOW: i32 = UV_EFBIG;

const S_IFMT: u64 = 0o170000;
const S_IFREG: u64 = 0o100000;
const S_IFIFO: u64 = 0o010000;
const S_IFSOCK: u64 = 0o140000;
const S_IFCHR: u64 = 0o020000;
const S_IFDIR: u64 = 0o040000;
const S_IFLNK: u64 = 0o120000;

const EVENT_BUFADD: i32 = 0;
const EVENT_BUFDELETE: i32 = 2;
const EVENT_BUFNEW: i32 = 9;
const EVENT_BUFNEWFILE: i32 = 10;
const EVENT_BUFREADCMD: i32 = 12;
const EVENT_BUFREADPOST: i32 = 13;
const EVENT_BUFREADPRE: i32 = 14;
const EVENT_BUFWIPEOUT: i32 = 18;
const EVENT_FILECHANGEDSHELL: i32 = 52;
const EVENT_FILECHANGEDSHELLPOST: i32 = 53;
const EVENT_FILEREADCMD: i32 = 55;
const EVENT_FILEREADPOST: i32 = 56;
const EVENT_FILEREADPRE: i32 = 57;
const EVENT_FILETYPE: i32 = 58;
const EVENT_FILTERREADPOST: i32 = 62;
const EVENT_FILTERREADPRE: i32 = 63;
const EVENT_STDINREADPRE: i32 = 108;

#[cfg(unix)]
const TEMP_CANDIDATES: [*const u8; 4] = [
    c"$TMPDIR".as_ptr().cast(),
    c"/tmp".as_ptr().cast(),
    c".".as_ptr().cast(),
    c"~".as_ptr().cast(),
];
#[cfg(windows)]
const TEMP_CANDIDATES: [*const u8; 5] = [
    c"$TMPDIR".as_ptr().cast(),
    c"$TMP".as_ptr().cast(),
    c"$TEMP".as_ptr().cast(),
    c"$USERPROFILE".as_ptr().cast(),
    c"".as_ptr().cast(),
];

#[unsafe(no_mangle)]
pub static mut vim_tempdir_dp: *mut c_void = ptr::null_mut();

static mut VIM_TEMPDIR: *mut u8 = ptr::null_mut();
static mut ALREADY_WARNED: bool = false;

#[repr(C)]
struct DirectoryHostInit {
    arrays: *const ArrayHost,
    allocation: *const AllocationHost,
    name_buffer: *mut u8,
    capacity: usize,
    eof: i32,
    not_open: unsafe extern "C-unwind" fn(*const u8),
}
unsafe impl Sync for DirectoryHostInit {}

#[repr(C)]
struct TempHostInit {
    paths: *const NativePathHost,
    directories: *const DirectoryHostInit,
    allocation: *const AllocationHost,
    value: *mut *mut u8,
    dir_stream: *mut *mut c_void,
    candidates: *const *const u8,
    count: usize,
    maxpath: usize,
    capacity: usize,
    check_permissions: bool,
    open: Option<unsafe extern "C" fn(*const u8) -> *mut c_void>,
    lock: Option<unsafe extern "C" fn(*mut c_void)>,
    close: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    mask: unsafe extern "C" fn(u32) -> u32,
    log: unsafe extern "C-unwind" fn(i32, *const u8, *const u8, i32),
}
unsafe impl Sync for TempHostInit {}

#[repr(C)]
struct Request {
    data: [u8; 512],
}

unsafe extern "C" {
    static reovim_native_path_host: NativePathHost;
    static reovim_option_host: OptionHost;
    static reovim_allocation_host: AllocationHost;
    static reovim_array_host: ArrayHost;
    static reovim_memfile_host: MemfileHost;
    static reovim_memline_host: MemlineHost;
    static reovim_mbyte_host: MbyteHost;
    static reovim_screen_host: ScreenHost;
    static reovim_message_core_host: MessageCoreHost;
    static reovim_autocmd_dispatch_host: DispatchHost;
    static reovim_ex_exception_host: ExceptionHost;
    static mut NameBuff: u8;
    static p_fencs: *mut u8;
    static p_ccv: *mut u8;
    static p_fic: i32;
    static p_ar: i32;
    static p_ur: i64;
    static msg_listdo_overwrite: i32;
    static stdin_fd: i32;
    static recoverymode: bool;
    static cmdmod: i32;
    static no_check_timestamps: i32;
    static mut did_check_timestamps: bool;
    static mut need_check_timestamps: bool;
    static mut allbuf_lock: i32;
    fn lseek(fd: i32, offset: i64, whence: i32) -> i64;
    fn uv_strerror(err: i32) -> *const u8;
    fn msg_schedule_semsg(fmt: *const u8, ...);
    fn os_scandir(dir: *mut c_void, path: *const u8) -> bool;
    fn os_closedir(dir: *mut c_void);
    fn os_rename(from: *const u8, to: *const u8) -> i32;
    fn os_rmdir(name: *const u8) -> i32;
    #[cfg(unix)]
    fn dup(fd: i32) -> i32;
    #[cfg(unix)]
    fn umask(mask: u16) -> u16;
    #[cfg(unix)]
    fn opendir(path: *const u8) -> *mut c_void;
    #[cfg(unix)]
    fn dirfd(dirp: *mut c_void) -> i32;
    #[cfg(unix)]
    fn flock(fd: i32, op: i32) -> i32;
    #[cfg(unix)]
    fn closedir(dirp: *mut c_void) -> i32;
    #[cfg(unix)]
    fn readlink(path: *const u8, buf: *mut u8, bufsiz: usize) -> isize;
    #[cfg(unix)]
    fn symlink(target: *const u8, linkpath: *const u8) -> i32;
    #[cfg(target_os = "macos")]
    fn __error() -> *mut i32;
    #[cfg(target_os = "linux")]
    fn __errno_location() -> *mut i32;
    #[cfg(windows)]
    fn _errno() -> *mut i32;
}

unsafe fn errno_ptr() -> *const i32 {
    #[cfg(target_os = "macos")]
    unsafe {
        __error()
    }
    #[cfg(target_os = "linux")]
    unsafe {
        __errno_location()
    }
    #[cfg(windows)]
    unsafe {
        _errno()
    }
}

unsafe extern "C" fn read_errno_address() -> *const i32 {
    unsafe { errno_ptr() }
}

unsafe extern "C" fn pattern_brace_error(missing_open: bool) {
    unsafe {
        if missing_open {
            emsg(c"E219: Missing {.".as_ptr().cast());
        } else {
            emsg(c"E220: Missing }.".as_ptr().cast());
        }
    }
}

unsafe extern "C-unwind" fn read_changed_error() {
    unsafe {
        emsg(
            c"E812: Autocommands changed buffer or buffer name"
                .as_ptr()
                .cast(),
        );
    }
}

unsafe extern "C" fn read_conversion_error(id: i32) -> *const u8 {
    match id {
        0 => c"Can't find temp file for conversion".as_ptr().cast(),
        1 => c"Conversion with 'charconvert' failed".as_ptr().cast(),
        _ => c"can't read output of 'charconvert'".as_ptr().cast(),
    }
}

unsafe extern "C" fn read_rewind(fd: i32) -> bool {
    unsafe { lseek(fd, 0, 0) == 0 }
}

unsafe extern "C-unwind" fn read_failed_conversion() {
    unsafe {
        emsg(c"E202: Conversion made file unreadable!".as_ptr().cast());
    }
}

unsafe extern "C" fn file_message_translation(id: i32, count: i64) -> *const u8 {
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

unsafe extern "C" fn file_input_kind(perm: i32) -> i32 {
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

unsafe extern "C" fn file_restore_stdin() {
    #[cfg(unix)]
    unsafe {
        let _ = dup(2);
    }
}

unsafe extern "C" fn file_input_translation(id: i32) -> *const u8 {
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
    MESSAGES
        .get(id as usize)
        .copied()
        .unwrap_or(c"Interrupted")
        .as_ptr()
        .cast()
}

unsafe extern "C" fn file_timestamp_translation(id: i32) -> *const u8 {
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
    MESSAGES
        .get(id as usize)
        .copied()
        .unwrap_or(c"E246: FileChangedShell autocommand deleted buffer")
        .as_ptr()
        .cast()
}

unsafe extern "C-unwind" fn reload_error(id: i32, name: *const u8) {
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
    unsafe {
        smsg_fmt(
            0,
            c"E484: Can't open file %s".as_ptr().cast(),
            &[FormatArg::Str(path)],
        );
    }
}

unsafe extern "C" fn temp_mask(mask: u32) -> u32 {
    #[cfg(unix)]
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
unsafe extern "C" fn temp_lock(stream: *mut c_void) {
    unsafe {
        const LOCK_SH: i32 = 1;
        flock(dirfd(stream), LOCK_SH);
    }
}

unsafe extern "C-unwind" fn temp_log(message: i32, path: *const u8, user: *const u8, number: i32) {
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
                    3,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR is unset"),
                );
            }
            1 => {
                let _ = crate::logging::log_fmt(
                    1,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("$TMPDIR tempdir not a directory (or does not exist): \"{p}\""),
                );
            }
            2 => {
                let _ = crate::logging::log_fmt(
                    0,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not owned by current user ({u}): {p}"),
                );
            }
            3 => {
                let _ = crate::logging::log_fmt(
                    0,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root not a directory: {p}"),
                );
            }
            4 => {
                let _ = crate::logging::log_fmt(
                    0,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir root has invalid permissions ({number:o}): {p}"),
                );
            }
            5 => {
                let err = CStr::from_ptr(uv_strerror(number).cast())
                    .to_str()
                    .unwrap_or("");
                let _ = crate::logging::log_fmt(
                    1,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir create failed: {err}: {p}"),
                );
            }
            6 => {
                let _ = crate::logging::log_fmt(
                    0,
                    ptr::null(),
                    c"temp_log",
                    line!(),
                    true,
                    format_args!("tempdir disappeared (antivirus or broken cleanup job?): {p}"),
                );
            }
            7 => {
                msg_schedule_semsg(
                    c"E5431: tempdir disappeared (%d times)".as_ptr().cast(),
                    number,
                );
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
pub static reovim_file_pattern_host: PatternHost = PatternHost {
    paths: &raw const reovim_native_path_host,
    options: &raw const reovim_option_host,
    allocation: &raw const reovim_allocation_host,
    brace_error: pattern_brace_error,
};

unsafe impl Sync for PatternHost {}
unsafe impl Send for NameHost {}
unsafe impl Sync for NameHost {}
unsafe impl Send for ReadHost {}
unsafe impl Sync for ReadHost {}
unsafe impl Send for StreamHost {}
unsafe impl Sync for StreamHost {}
unsafe impl Send for MessageHost {}
unsafe impl Sync for MessageHost {}
unsafe impl Send for InputHost {}
unsafe impl Sync for InputHost {}
unsafe impl Send for ReloadHost {}
unsafe impl Sync for ReloadHost {}
unsafe impl Send for TimestampHost {}
unsafe impl Sync for TimestampHost {}

static DIRECTORY_HOST: DirectoryHostInit = DirectoryHostInit {
    arrays: &raw const reovim_array_host,
    allocation: &raw const reovim_allocation_host,
    name_buffer: &raw mut NameBuff,
    capacity: NAMEBUFF_SIZE,
    eof: UV_EOF,
    not_open: directory_error,
};

static TEMP_HOST: TempHostInit = TempHostInit {
    paths: &raw const reovim_native_path_host,
    directories: (&raw const DIRECTORY_HOST).cast(),
    allocation: &raw const reovim_allocation_host,
    value: &raw mut VIM_TEMPDIR,
    dir_stream: &raw mut vim_tempdir_dp,
    candidates: TEMP_CANDIDATES.as_ptr(),
    count: TEMP_CANDIDATES.len(),
    maxpath: MAXPATHL,
    capacity: TEMP_FILE_PATH_MAXLEN,
    check_permissions: cfg!(unix),
    #[cfg(unix)]
    open: Some(opendir),
    #[cfg(not(unix))]
    open: None,
    #[cfg(unix)]
    lock: Some(temp_lock),
    #[cfg(not(unix))]
    lock: None,
    #[cfg(unix)]
    close: Some(closedir),
    #[cfg(not(unix))]
    close: None,
    mask: temp_mask,
    log: temp_log,
};

static NAME_HOST: NameHost = NameHost {
    paths: &raw const reovim_native_path_host,
    windows: &raw const reovim_window_host,
    memory_files: &raw const reovim_memfile_host,
    mbyte: &raw const reovim_mbyte_host,
    screen: &raw const reovim_screen_host,
    allocation: &raw const reovim_allocation_host,
    maxpath: MAXPATHL,
    basename_len: BASENAMELEN,
};

static READ_HOST: ReadHost = ReadHost {
    messages: &raw const reovim_message_core_host,
    dispatch: &raw const reovim_autocmd_dispatch_host,
    exceptions: &raw const reovim_ex_exception_host,
    lines: &raw const reovim_memline_host,
    temp: (&raw const TEMP_HOST).cast(),
    read_only: O_RDONLY,
    events: [
        EVENT_BUFDELETE,
        EVENT_BUFWIPEOUT,
        EVENT_BUFNEW,
        EVENT_BUFADD,
    ],
    not_edited: BF_NOTEDITED,
    changed_error: read_changed_error,
    conversion_error: read_conversion_error,
};

static MESSAGE_HOST: MessageHost = MessageHost {
    messages: &raw const reovim_message_core_host,
    list_overwrite: &raw const msg_listdo_overwrite,
    crnl: cfg!(windows),
    translate: file_message_translation,
};

static STREAM_HOST: OnceLock<StreamHost> = OnceLock::new();
static INPUT_HOST: OnceLock<InputHost> = OnceLock::new();
static RELOAD_HOST: OnceLock<ReloadHost> = OnceLock::new();
static TIMESTAMP_HOST: OnceLock<TimestampHost> = OnceLock::new();

fn stream_host() -> &'static StreamHost {
    STREAM_HOST.get_or_init(|| unsafe {
        StreamHost {
            read: &READ_HOST,
            encodings: &raw const p_fencs,
            charconvert: &raw const p_ccv,
            bad_char: reovim_window_host.buffer_start_encoding + size_of::<*mut c_void>(),
            rewind: read_rewind,
            errno: read_errno_address,
            interrupted: EINTR,
            failed_convert: read_failed_conversion,
        }
    })
}

pub(super) fn input_host() -> &'static InputHost {
    INPUT_HOST.get_or_init(|| unsafe {
        let orig_size = reovim_window_host.read_mtime_ns + 8;
        let orig_mode = reovim_window_host.read_mtime_ns + 16;
        let del0 = reovim_memline_host.deleted_bytes;
        let del1 = reovim_memline_host.deleted_bytes2;
        InputHost {
            stream: stream_host(),
            messages: &MESSAGE_HOST,
            paths: &raw const reovim_native_path_host,
            stdin_fd: &raw const stdin_fd,
            recovery: &raw const recoverymode,
            cmod: &raw const cmdmod,
            maxpath: MAXPATHL,
            time: reovim_window_host.buffer_modified_seconds,
            nsec: reovim_window_host.buffer_modified_nanoseconds,
            original_size: orig_size,
            mode: orig_mode,
            deleted: [
                del0,
                del1,
                del1 + size_of::<usize>(),
                del1 + 2 * size_of::<usize>(),
            ],
            events: [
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
            ],
            encoding_id: K_OPT_FILEENCODING,
            not_found: UV_ENOENT,
            too_big: UV_EFBIG,
            overflow: UV_EOVERFLOW,
            redraw: UPD_NOT_VALID,
            kind: file_input_kind,
            translate: file_input_translation,
            cloexec: crate::filesystem::descriptors::os_set_cloexec,
            restore_stdin: file_restore_stdin,
        }
    })
}

fn reload_host() -> &'static ReloadHost {
    RELOAD_HOST.get_or_init(|| unsafe {
        ReloadHost {
            read: &READ_HOST,
            undo_limit: &raw const p_ur,
            bad_char: reovim_window_host.buffer_start_encoding + size_of::<*mut c_void>(),
            keep_filetype: reovim_window_host.buffer_operation_end + size_of::<Position>() + 3,
            modified_region: reovim_window_host.buffer_modified_set,
            mode: reovim_window_host.read_mtime_ns + 16,
            error: reload_error,
        }
    })
}

fn timestamp_host() -> &'static TimestampHost {
    TIMESTAMP_HOST.get_or_init(|| unsafe {
        TimestampHost {
            reload: reload_host(),
            disabled: &raw const no_check_timestamps,
            checked: &raw mut did_check_timestamps,
            pending: &raw mut need_check_timestamps,
            warned: &raw mut ALREADY_WARNED,
            allbuf_lock: &raw mut allbuf_lock,
            autoread: &raw const p_ar,
            ro_locked: reovim_option_host.buffer_read_lock,
            saving: reovim_window_host.buffer_saving,
            time: reovim_window_host.buffer_modified_seconds,
            nsec: reovim_window_host.buffer_modified_nanoseconds,
            read_time: reovim_window_host.read_mtime,
            read_nsec: reovim_window_host.read_mtime_ns,
            original_size: reovim_window_host.read_mtime_ns + 8,
            event: EVENT_FILECHANGEDSHELL,
            post_event: EVENT_FILECHANGEDSHELLPOST,
            reason_var: VV_FCS_REASON,
            choice_var: VV_FCS_CHOICE,
            normal_busy: MODE_NORMAL_BUSY,
            ext_messages: K_UI_MESSAGES,
            warning_dialog: VIM_WARNING,
            translate: file_timestamp_translation,
        }
    })
}

unsafe fn remove_recursive(name: *const u8) -> i32 {
    unsafe {
        let mut st = MaybeUninit::<Stat>::zeroed();
        if !(reovim_os_fileinfo_link(name, st.as_mut_ptr())
            && st.assume_init().mode & S_IFMT == S_IFDIR)
        {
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
        for i in 0..gap.len as usize {
            let entry = *gap.data.cast::<*mut u8>().add(i);
            let ebytes = CStr::from_ptr(entry.cast()).to_bytes();
            let mut full = Vec::with_capacity(base.len() + 1 + ebytes.len() + 1);
            full.extend_from_slice(base);
            full.push(b'/');
            full.extend_from_slice(ebytes);
            full.push(0);
            if remove_recursive(full.as_ptr()) != 0 {
                ret = -1;
            }
            reovim_xfree(entry.cast(), &raw const reovim_allocation_host);
        }
        reovim_xfree(gap.data.cast(), &raw const reovim_allocation_host);
        if os_rmdir(name) != 0 {
            ret = -1;
        }
        ret
    }
}

fn temp_host() -> &'static TempHost {
    unsafe { &*(&raw const TEMP_HOST).cast::<TempHost>() }
}

unsafe fn stat_mtime(info: *const Stat) -> (i64, i64) {
    unsafe {
        let base = info
            .cast::<u8>()
            .add(reovim_window_host.file_info_modified_seconds);
        let times = base.cast::<[c_long; 2]>().read();
        #[allow(clippy::unnecessary_cast)]
        (times[0] as i64, times[1] as i64)
    }
}

#[unsafe(export_name = "add_quoted_fname")]
pub unsafe extern "C-unwind" fn c_add_quoted_fname(
    ret_buf: *mut u8,
    buf_len: usize,
    buf: *const c_void,
    fname: *const u8,
) {
    unsafe { MESSAGE_HOST.quoted(ret_buf, buf_len, buf.cast_mut(), fname) }
}
#[unsafe(export_name = "buf_check_timestamp")]
pub unsafe extern "C-unwind" fn c_buf_check_timestamp(buf: *mut c_void) -> i32 {
    unsafe { timestamp_host().buffer(buf) }
}
#[unsafe(export_name = "buf_reload")]
pub unsafe extern "C-unwind" fn c_buf_reload(
    buf: *mut c_void,
    orig_mode: i32,
    reload_options: bool,
) {
    unsafe { reload_host().reload(buf, orig_mode, reload_options) }
}
#[unsafe(export_name = "buf_store_file_info")]
pub unsafe extern "C" fn c_buf_store_file_info(buf: *mut c_void, file_info: *const Stat) {
    unsafe {
        let (sec, nsec) = stat_mtime(file_info);
        let w = &reovim_window_host;
        super::reovim_fileio_store_metadata(
            buf.byte_add(w.buffer_modified_seconds).cast(),
            buf.byte_add(w.buffer_modified_nanoseconds).cast(),
            buf.byte_add(w.read_mtime_ns + 8).cast(),
            buf.byte_add(w.read_mtime_ns + 16).cast(),
            sec,
            nsec,
            (*file_info).size,
            (*file_info).mode,
        );
    }
}
#[unsafe(export_name = "check_timestamps")]
pub unsafe extern "C-unwind" fn c_check_timestamps(focus: i32) -> i32 {
    unsafe { timestamp_host().check(focus) }
}
#[unsafe(export_name = "delete_recursive")]
pub unsafe extern "C-unwind" fn c_delete_recursive(name: *const u8) -> i32 {
    unsafe { remove_recursive(name) }
}
#[unsafe(export_name = "file_pat_to_reg_pat")]
pub unsafe extern "C-unwind" fn c_file_pat_to_reg_pat(
    pat: *const u8,
    pat_end: *const u8,
    allow_dirs: *mut u8,
    no_bslash: i32,
) -> *mut u8 {
    unsafe { reovim_file_pattern_host.translate(pat, pat_end, allow_dirs, no_bslash) }
}
#[unsafe(export_name = "filemess")]
pub unsafe extern "C-unwind" fn c_filemess(buf: *mut c_void, name: *const u8, s: *const u8) {
    unsafe { MESSAGE_HOST.message(buf, name, s) }
}
#[unsafe(export_name = "get2c")]
pub unsafe extern "C" fn c_get2c(fd: *mut c_void) -> i32 {
    unsafe { stdio::reovim_fileio_read_number(fd, 2) as i32 }
}
#[unsafe(export_name = "get3c")]
pub unsafe extern "C" fn c_get3c(fd: *mut c_void) -> i32 {
    unsafe { stdio::reovim_fileio_read_number(fd, 3) as i32 }
}
#[unsafe(export_name = "get4c")]
pub unsafe extern "C" fn c_get4c(fd: *mut c_void) -> i32 {
    unsafe { stdio::reovim_fileio_read_number(fd, 4) as i32 }
}
#[unsafe(export_name = "get8ctime")]
pub unsafe extern "C" fn c_get8ctime(fd: *mut c_void) -> i64 {
    unsafe { stdio::reovim_fileio_read_number(fd, 8) }
}
#[unsafe(export_name = "get_fio_flags")]
pub unsafe extern "C" fn c_get_fio_flags(name: *const u8) -> i32 {
    unsafe { encoding::reovim_fileio_encoding_flags(name, &reovim_mbyte_host) }
}
#[unsafe(export_name = "is_dev_fd_file")]
pub unsafe extern "C" fn c_is_dev_fd_file(fname: *const u8) -> bool {
    unsafe { names::reovim_fileio_is_dev_fd(fname) }
}
#[unsafe(export_name = "match_file_list")]
pub unsafe extern "C-unwind" fn c_match_file_list(
    list: *mut u8,
    sfname: *mut u8,
    ffname: *mut u8,
) -> bool {
    unsafe {
        let mut buf = [0u8; 100];
        reovim_file_pattern_host.matches_list(list, sfname, ffname, buf.as_mut_ptr(), buf.len())
    }
}
#[unsafe(export_name = "match_file_pat")]
pub unsafe extern "C-unwind" fn c_match_file_pat(
    pattern: *mut u8,
    prog: *mut *mut c_void,
    fname: *mut u8,
    sfname: *mut u8,
    tail: *mut u8,
    allow_dirs: i32,
) -> bool {
    unsafe {
        reovim_file_pattern_host.matches(pattern, prog.cast(), fname, sfname, tail, allow_dirs)
    }
}
#[unsafe(export_name = "modname")]
pub unsafe extern "C" fn c_modname(fname: *const u8, ext: *const u8, prepend_dot: bool) -> *mut u8 {
    unsafe { NAME_HOST.modname(fname, ext, prepend_dot) }
}
#[unsafe(export_name = "msg_add_fileformat")]
pub unsafe extern "C-unwind" fn c_msg_add_fileformat(eol_type: i32) -> bool {
    unsafe { MESSAGE_HOST.format(eol_type) }
}
#[unsafe(export_name = "msg_add_lines")]
pub unsafe extern "C-unwind" fn c_msg_add_lines(insert_space: i32, lnum: i32, nchars: i64) {
    unsafe { MESSAGE_HOST.count(insert_space, lnum, nchars) }
}
#[unsafe(export_name = "need_conversion")]
pub unsafe extern "C" fn c_need_conversion(fenc: *const u8) -> bool {
    unsafe { encoding::reovim_fileio_need_conversion(fenc, &reovim_mbyte_host) }
}
#[unsafe(export_name = "prep_exarg")]
pub unsafe extern "C" fn c_prep_exarg(eap: *mut Exarg, buf: *const c_void) {
    unsafe {
        let fenc = *buf
            .byte_add(reovim_option_host.buffer_encoding)
            .cast::<*const u8>();
        let ff_ptr = *buf
            .byte_add(reovim_option_host.buffer_format)
            .cast::<*const u8>();
        let ff = if ff_ptr.is_null() { 0 } else { *ff_ptr };
        let bad_char = *buf
            .byte_add(reovim_window_host.buffer_start_encoding + size_of::<*mut c_void>())
            .cast::<i32>();
        let bin = *buf.byte_add(reovim_window_host.buffer_binary).cast::<i32>() != 0;
        encoding::reovim_fileio_prep_exarg(eap, fenc, ff, bad_char, bin, &reovim_allocation_host);
    }
}
#[unsafe(export_name = "put_bytes")]
pub unsafe extern "C" fn c_put_bytes(fd: *mut c_void, number: u64, len: usize) -> bool {
    unsafe { stdio::reovim_fileio_put_bytes(fd, number, len) }
}
#[unsafe(export_name = "put_time")]
pub unsafe extern "C" fn c_put_time(fd: *mut c_void, time_: i64) -> i32 {
    unsafe { stdio::reovim_fileio_put_time(fd, time_, &reovim_allocation_host) }
}
#[unsafe(export_name = "read_eintr")]
pub unsafe extern "C" fn c_read_eintr(fd: i32, buf: *mut c_void, bufsize: usize) -> isize {
    unsafe { reovim_fileio_read_eintr(fd, buf.cast(), bufsize, errno_ptr(), EINTR) }
}
#[unsafe(export_name = "read_string")]
pub unsafe extern "C" fn c_read_string(fd: *mut c_void, cnt: usize) -> *mut u8 {
    unsafe { stdio::reovim_fileio_read_string(fd, cnt, &reovim_allocation_host) }
}
#[unsafe(export_name = "readdir_core")]
pub unsafe extern "C-unwind" fn c_readdir_core(
    gap: *mut GArray,
    path: *const u8,
    context: *mut c_void,
    checkitem: Option<unsafe extern "C-unwind" fn(*mut c_void, *const u8) -> i32>,
) -> i32 {
    unsafe {
        reovim_ga_init(
            &raw const reovim_array_host,
            gap,
            size_of::<*mut u8>() as i32,
            20,
        );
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
            if matches!(CStr::from_ptr(name.cast()).to_bytes(), b"." | b"..") {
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
            reovim_ga_grow(&raw const reovim_array_host, gap, 1);
            (*gap)
                .data
                .cast::<*mut u8>()
                .add((*gap).len as usize)
                .write(reovim_xstrdup(name, &raw const reovim_allocation_host));
            (*gap).len += 1;
        }
        os_closedir(dir);
        if (*gap).len > 0 {
            crate::text::reovim_sort_strings((*gap).data.cast(), (*gap).len);
        }
        1
    }
}
#[unsafe(export_name = "readfile")]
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
#[unsafe(export_name = "set_file_options")]
pub unsafe extern "C-unwind" fn c_set_file_options(set_options: bool, eap: *mut Exarg) {
    unsafe { encoding::reovim_fileio_set_options(set_options, eap, &reovim_option_host) }
}
#[unsafe(export_name = "set_forced_fenc")]
pub unsafe extern "C-unwind" fn c_set_forced_fenc(eap: *mut Exarg) {
    unsafe {
        encoding::reovim_fileio_set_encoding(
            eap,
            K_OPT_FILEENCODING,
            &reovim_option_host,
            &reovim_allocation_host,
        )
    }
}
#[unsafe(export_name = "set_rw_fname")]
pub unsafe extern "C-unwind" fn c_set_rw_fname(fname: *const u8, sfname: *const u8) -> i32 {
    unsafe { READ_HOST.set_name(fname.cast_mut(), sfname.cast_mut()) }
}
#[unsafe(export_name = "shorten_buf_fname")]
pub unsafe extern "C-unwind" fn c_shorten_buf_fname(
    buf: *mut c_void,
    dirname: *mut u8,
    force: i32,
) {
    unsafe { NAME_HOST.shorten(buf, dirname, force) }
}
#[unsafe(export_name = "shorten_fnames")]
pub unsafe extern "C-unwind" fn c_shorten_fnames(force: i32) {
    unsafe {
        let mut dirname = vec![0u8; MAXPATHL];
        NAME_HOST.shorten_all(force, dirname.as_mut_ptr());
    }
}
#[unsafe(export_name = "time_differs")]
pub unsafe extern "C" fn c_time_differs(file_info: *const Stat, mtime: i64, mtime_ns: i64) -> bool {
    unsafe {
        let (sec, nsec) = stat_mtime(file_info);
        #[cfg(any(target_os = "linux", windows))]
        const SLOP: u64 = 1;
        #[cfg(not(any(target_os = "linux", windows)))]
        const SLOP: u64 = 0;
        super::reovim_fileio_time_differs(sec, nsec, mtime, mtime_ns, SLOP)
    }
}
#[unsafe(export_name = "vim_copyfile")]
pub unsafe extern "C" fn c_vim_copyfile(from: *const u8, to: *const u8) -> i32 {
    unsafe {
        #[cfg(unix)]
        {
            let mut st = MaybeUninit::<Stat>::zeroed();
            if reovim_os_fileinfo_link(from, st.as_mut_ptr())
                && st.assume_init().mode & S_IFMT == S_IFLNK
            {
                let mut link = vec![0u8; MAXPATHL + 1];
                let n = readlink(from, link.as_mut_ptr(), MAXPATHL);
                if n <= 0 {
                    return 0;
                }
                link[n as usize] = 0;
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
#[unsafe(export_name = "vim_deltempdir")]
pub unsafe extern "C-unwind" fn c_vim_deltempdir() {
    unsafe {
        let dir = VIM_TEMPDIR;
        if dir.is_null() {
            return;
        }
        #[cfg(unix)]
        if !vim_tempdir_dp.is_null() {
            closedir(vim_tempdir_dp);
            vim_tempdir_dp = ptr::null_mut();
        }
        *reovim_native_path_host.tail(dir).sub(1) = 0;
        remove_recursive(dir);
        reovim_xfree(dir.cast(), &raw const reovim_allocation_host);
        VIM_TEMPDIR = ptr::null_mut();
    }
}
#[unsafe(export_name = "vim_fgets")]
pub unsafe extern "C" fn c_vim_fgets(buf: *mut u8, size: i32, fp: *mut c_void) -> bool {
    unsafe { stdio::reovim_fileio_fgets(buf, size, fp, errno_ptr().cast_mut(), EINTR) }
}
#[unsafe(export_name = "vim_gettempdir")]
pub unsafe extern "C-unwind" fn c_vim_gettempdir() -> *mut u8 {
    unsafe { temp_host().get() }
}
#[unsafe(export_name = "vim_rename")]
pub unsafe extern "C" fn c_vim_rename(from: *const u8, to: *const u8) -> i32 {
    unsafe {
        let paths = &reovim_native_path_host;
        let mut use_tmp = false;
        if paths.fnamecmp(from, to) == 0 {
            if p_fic == 0
                || CStr::from_ptr(paths.tail(from).cast()) == CStr::from_ptr(paths.tail(to).cast())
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
            let mut tmp = vec![0u8; from_bytes.len() + 10];
            tmp[..from_bytes.len()].copy_from_slice(from_bytes);
            for n in 0..10 {
                let tail = format!(".{n}\0");
                tmp[from_bytes.len()..from_bytes.len() + tail.len()]
                    .copy_from_slice(tail.as_bytes());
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
#[unsafe(export_name = "vim_tempname")]
pub unsafe extern "C-unwind" fn c_vim_tempname() -> *mut u8 {
    unsafe { temp_host().tempname() }
}
#[unsafe(export_name = "write_eintr")]
pub unsafe extern "C" fn c_write_eintr(fd: i32, buf: *const c_void, bufsize: usize) -> isize {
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
#[unsafe(export_name = "write_lnum_adjust")]
pub unsafe extern "C" fn c_write_lnum_adjust(offset: i32) {
    unsafe {
        let curbuf = *reovim_window_host.current_buf;
        super::reovim_fileio_adjust_write_line(
            curbuf.byte_add(reovim_window_host.buffer_noeol_line).cast(),
            offset,
        );
    }
}
