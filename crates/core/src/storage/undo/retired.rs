//! Retired `undo.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, host tables, file-scope state and the static C callbacks the tables named
//! live here. Every scalar host field is the value of the original C initializer on
//! the build target (checked by `tests/storage_retired_undo_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{
    apply::ApplyHost,
    codec::{CodecHost, Extmark},
    file::FileHost,
    io::IoHost,
    metadata::MetadataHost,
    replay::ReplayHost,
    report::ReportHost,
    save::SaveHost,
    time::TimeHost,
    *,
};
use crate::value::Value;
use core::ffi::c_char;

// Declarations mirror the C prototypes; other modules spell the same symbols with
// u8/i8 pointees or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_memline_host: u8;
    static reovim_storage_buffer_host: u8;
    static reovim_storage_change_host: u8;
    static reovim_window_host: u8;
    static reovim_allocation_host: u8;
    static reovim_storage_lifecycle_host: u8;
    static reovim_value_host: u8;
    static reovim_array_host: u8;
    static p_ul: i64;
    static no_u_sync: i32;
    static sandbox: i32;
    static textlock: i32;
    static p_cpo: *mut u8;
    static fdo_flags: u32;
    static KeyTyped: bool;
    static global_busy: i32;
    static mut IObuff: u8;
    static p_udir: *mut u8;
    static p_verbose: i64;
    static p_fs: i32;
    static e_modifiable: c_char;
    static e_sandbox: c_char;
    static e_textlock: c_char;
    fn expr_map_locked() -> bool;
    fn beep_flush();
    fn fwrite(p: *const c_void, size: usize, n: usize, f: *mut c_void) -> usize;
    fn fread(p: *mut c_void, size: usize, n: usize, f: *mut c_void) -> usize;
    fn getc(f: *mut c_void) -> i32;
    fn get2c(f: *mut c_void) -> i32;
    fn get4c(f: *mut c_void) -> i32;
    fn get8ctime(f: *mut c_void) -> i64;
    fn os_time() -> u64;
    fn internal_error(place: *const u8);
    fn time(t: *mut i64) -> i64;
    fn fast_breakcheck();
    fn msg_ext_set_kind(kind: *const u8);
    fn block_autocmds();
    fn unblock_autocmds();
    fn check_cursor_lnum(w: *mut c_void);
    fn redrawWinline(w: *mut c_void, line: i32);
    fn beginline(flags: i32);
    fn text_locked() -> bool;
    fn messaging() -> bool;
    fn check_pos(b: *mut c_void, p: *mut crate::value::mbyte::Position);
    fn msg_start();
    fn msg_end() -> bool;
    fn copy_option_part(option: *mut *mut u8, buf: *mut u8, len: usize, sep: *const u8) -> usize;
    #[allow(clashing_extern_declarations)] // the C `char *` spelled as `u8` like the host field
    fn os_isdir(name: *const u8) -> bool;
    fn FullName_save(name: *const u8, force: bool) -> *mut u8;
    fn os_open(path: *const u8, flags: i32, mode: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn os_remove(path: *const u8) -> i32;
    fn os_getperm(name: *const u8) -> i32;
    fn os_setperm(name: *const u8, perm: i32) -> i32;
    fn fdopen(fd: i32, mode: *const u8) -> *mut c_void;
    fn os_fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fclose(f: *mut c_void) -> i32;
    fn fflush(f: *mut c_void) -> i32;
    fn os_fsync(fd: i32) -> i32;
    fn verbose_enter();
    fn verbose_leave();
    fn read_eintr(fd: i32, buf: *mut c_void, len: usize) -> isize;
    fn os_localtime_r(clock: *const i64, result: *mut c_void) -> *mut c_void;
    fn strftime(out: *mut u8, capacity: usize, format: *const u8, tm: *const c_void) -> usize;
    fn vim_snprintf(out: *mut u8, capacity: usize, format: *const u8, ...) -> i32;
    fn vim_snprintf_add(out: *mut u8, capacity: usize, format: *const u8, ...) -> i32;
    /// `os_strerror` is a macro for `uv_strerror`.
    fn uv_strerror(code: i32) -> *const u8;
    fn xfree(p: *mut c_void);
    fn os_get_acl(name: *const u8) -> *mut c_void;
    fn os_set_acl(name: *const u8, acl: *mut c_void);
    fn os_free_acl(acl: *mut c_void);
    #[cfg(unix)]
    fn os_fileinfo(path: *const u8, info: *mut FileInfo) -> bool;
    #[cfg(unix)]
    fn os_fchown(fd: i32, uid: u32, gid: u32) -> i32;
    #[cfg(unix)]
    fn getuid() -> u32;
    #[cfg(unix)]
    fn resolve_symlink(name: *const u8, out: *mut u8) -> i32;
}
// Declarations mirror the C prototypes; other modules spell the same symbols with
// u8/i8 pointees or a different unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn emsg(text: *const c_char) -> bool;
    fn iemsg(text: *const c_char);
    fn semsg(format: *const c_char, ...) -> bool;
    fn smsg(highlight: i32, format: *const c_char, ...) -> i32;
    fn smsg_keep(highlight: i32, format: *const c_char, ...) -> i32;
    fn msg(text: *const c_char, highlight: i32) -> bool;
    fn verb_msg(text: *const c_char) -> i32;
    fn give_warning(text: *const c_char, highlight: bool, history: bool);
    fn msg_puts_hl(text: *const c_char, highlight: i32, history: bool);
    fn change_warning(b: *mut c_void, col: i32);
    fn extmark_apply_undo(object: Extmark, undo: bool);
    fn changed(b: *mut c_void);
    fn text_locked_msg();
    fn foldOpenCursor();
    fn msg_puts(text: *const u8);
    fn msg_putchar(c: i32);
    #[allow(clashing_extern_declarations)] // the C `char *` spelled as `u8` like the host field
    fn os_mkdir_recurse(
        dir: *const u8,
        mode: i32,
        failed: *mut *mut u8,
        created: *mut *mut u8,
    ) -> i32;
    fn tv_get_string(value: *mut Value) -> *const u8;
    fn get_buf_arg(value: *mut Value) -> *mut c_void;
}

/// `FileInfo` (a libuv `uv_stat_t`): only the owner fields are read.
#[cfg(unix)]
#[repr(C)]
struct FileInfo {
    _device: u64,
    _mode: u64,
    _links: u64,
    uid: u64,
    gid: u64,
    _rest: [u64; 7],
    _times: [[core::ffi::c_long; 2]; 4],
}

// File-scope state of the retired C file.
static mut u_newcount: i32 = 0;
static mut u_oldcount: i32 = 0;
/// 'cpoptions' "u" flag state: whether "u" undoes (vi-compatible undo of undo).
static mut undo_undoes: bool = false;
static mut lastmark: i32 = 0;

/// `NO_LOCAL_UNDOLEVEL` (option_vars.h).
const NO_LOCAL_UNDOLEVEL: i64 = -123456;
/// `HLF_T` (highlight_defs.h).
const HLF_T: i32 = 23;
/// `kOptFdoFlagUndo` (generated option enum).
const FDO_FLAG_UNDO: u32 = 512;
/// `IOSIZE` (globals.h).
const IOSIZE: usize = 1025;
/// `O_RDONLY` and `O_CREAT | O_WRONLY | O_EXCL | O_NOFOLLOW` of the target C library.
const READ_FLAGS: i32 = 0;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const WRITE_FLAGS: i32 = 0x200 | 0x1 | 0x800 | 0x100;
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o100000;
#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "aarch64", target_arch = "arm"))
))]
const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o400000;
#[cfg(windows)]
const WRITE_FLAGS: i32 = 0x100 | 0x1 | 0x400;

// `buf_T` field offsets of the original initializers.
const B_FFNAME: usize = 160;
const B_NAMEDM: usize = 384;
const B_VISUAL: usize = 1424;
const B_NEW_CHANGE: usize = 5588;
const B_OP_START: usize = 7704;
const B_OP_END: usize = 7728;
const B_MODIFIED_WAS_SET: usize = 7741;
const B_U_OLDHEAD: usize = 7752;
const B_U_NEWHEAD: usize = 7760;
const B_U_CURHEAD: usize = 7768;
const B_U_NUMHEAD: usize = 7776;
const B_U_SYNCED: usize = 7780;
const B_U_SEQ_LAST: usize = 7784;
const B_U_SAVE_NR_LAST: usize = 7788;
const B_U_SEQ_CUR: usize = 7792;
const B_U_TIME_CUR: usize = 7800;
const B_U_SAVE_NR_CUR: usize = 7808;
const B_U_LINE_PTR: usize = 7816;
const B_U_LINE_LNUM: usize = 7824;
const B_U_LINE_COLNR: usize = 7828;
const B_P_FS: usize = 10532;
const B_P_MA: usize = 10584;
const B_P_UL: usize = 10928;
const B_DID_WARN: usize = 11169;

const fn s(text: &CStr) -> *const c_char {
    text.as_ptr()
}

// Static C callbacks of the retired file, ported. `reovim_undo_native_callbacks` lists
// them so the retirement test can compare the host fields against them.

unsafe extern "C-unwind" fn reovim_undo_native_error(id: i32) {
    unsafe {
        match id {
            0 => {
                emsg(&raw const e_modifiable);
            }
            1 => {
                emsg(&raw const e_sandbox);
            }
            2 => {
                emsg(&raw const e_textlock);
            }
            3 => iemsg(s(c"E439: Undo list corrupt")),
            4 => iemsg(s(c"E440: Undo line missing")),
            5 => {
                emsg(s(c"E881: Line count changed unexpectedly"));
            }
            _ => {}
        }
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_corruption(tag: *const u8, name: *const u8) {
    unsafe { file::reovim_undo_corruption(tag, name, &raw const reovim_storage_undo_file_host) }
}
unsafe extern "C-unwind" fn reovim_undo_native_check(_may_be_null: bool) {}
unsafe extern "C-unwind" fn reovim_undo_native_replay_message(kind: i32) {
    unsafe {
        match kind {
            0 => {
                msg(s(c"Already at oldest change"), 0);
            }
            1 => {
                msg(s(c"Already at newest change"), 0);
            }
            _ => {
                emsg(s(c"E790: undojoin is not allowed after undo"));
            }
        }
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_extmark(object: *const Extmark, undo: bool) {
    unsafe { extmark_apply_undo(*object, undo) }
}
unsafe extern "C-unwind" fn reovim_undo_native_apply_error() {
    unsafe { iemsg(s(c"E438: u_undo: line numbers wrong")) }
}
unsafe extern "C-unwind" fn reovim_undo_native_time_error(step: i32, internal: bool) {
    unsafe {
        if internal {
            internal_error(c"undo_time()".as_ptr().cast());
        } else {
            semsg(s(c"E830: Undo number %lld not found"), i64::from(step));
        }
    }
}
unsafe extern "C" fn reovim_undo_native_calendar(
    out: *mut u8,
    capacity: usize,
    stamp: i64,
    format: *const u8,
) -> usize {
    // `struct tm` is at most 56 bytes on the supported C libraries.
    let mut local = core::mem::MaybeUninit::<[u64; 8]>::zeroed();
    unsafe {
        os_localtime_r(&stamp, local.as_mut_ptr().cast());
        strftime(out, capacity, format, local.as_ptr().cast())
    }
}
unsafe extern "C" fn reovim_undo_native_seconds(out: *mut u8, capacity: usize, seconds: i64) {
    let format: &CStr = if seconds as u32 == 1 {
        c"%lld second ago"
    } else {
        c"%lld seconds ago"
    };
    unsafe {
        vim_snprintf(out, capacity, format.as_ptr().cast(), seconds);
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_summary(
    kind: i32,
    count: i64,
    undo: bool,
    sequence: i32,
    stamp: *const u8,
) {
    const MESSAGES: [&CStr; 6] = [
        c"more line",
        c"more lines",
        c"line less",
        c"fewer lines",
        c"change",
        c"changes",
    ];
    unsafe {
        smsg_keep(
            0,
            s(c"%lld %s; %s #%lld  %s"),
            count,
            MESSAGES[kind as usize].as_ptr(),
            if undo { s(c"before") } else { s(c"after") },
            i64::from(sequence),
            stamp,
        );
    }
}
unsafe extern "C" fn reovim_undo_native_leaf_prefix(
    out: *mut u8,
    capacity: usize,
    sequence: i32,
    changes: i32,
) {
    unsafe {
        vim_snprintf(
            out,
            capacity,
            c"%6d %7d  ".as_ptr().cast(),
            sequence,
            changes,
        );
    }
}
unsafe extern "C" fn reovim_undo_native_leaf_saved(out: *mut u8, capacity: usize, saved: i32) {
    unsafe {
        vim_snprintf_add(out, capacity, c"  %3d".as_ptr().cast(), saved);
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_list_message(header: bool) {
    unsafe {
        if header {
            msg_puts_hl(s(c"number changes  when               saved"), HLF_T, false);
        } else {
            msg(s(c"Nothing to undo"), 0);
        }
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_make_directory(directory: *const u8) -> bool {
    unsafe {
        let mut failed: *mut u8 = ptr::null_mut();
        let ret = os_mkdir_recurse(directory, 0o755, &mut failed, ptr::null_mut());
        if ret != 0 {
            semsg(
                s(c"E5003: Unable to create directory \"%s\" for undo file: %s"),
                failed,
                uv_strerror(ret),
            );
            xfree(failed.cast());
            return false;
        }
        true
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_metadata_string(value: *mut Value) -> *const u8 {
    unsafe { tv_get_string(value) }
}
unsafe extern "C" fn reovim_undo_native_resolve(name: *const u8, out: *mut u8) -> i32 {
    #[cfg(unix)]
    unsafe {
        resolve_symlink(name, out)
    }
    #[cfg(not(unix))]
    {
        let _ = (name, out);
        0 // FAIL
    }
}
unsafe extern "C" fn reovim_undo_native_descriptor_read(
    fd: i32,
    out: *mut u8,
    length: usize,
) -> isize {
    unsafe { read_eintr(fd, out.cast(), length) }
}
unsafe extern "C" fn reovim_undo_native_file_group(
    original: *const u8,
    filename: *const u8,
    fd: i32,
    perm: i32,
) {
    #[cfg(unix)]
    unsafe {
        let mut old_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        let mut new_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        if !original.is_null()
            && os_fileinfo(original, old_info.as_mut_ptr())
            && os_fileinfo(filename, new_info.as_mut_ptr())
        {
            let gid = old_info.assume_init_ref().gid;
            if gid != new_info.assume_init_ref().gid && os_fchown(fd, u32::MAX, gid as u32) != 0 {
                os_setperm(filename, (perm & 0o707) | ((perm & 0o7) << 3));
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (original, filename, fd, perm);
    }
}
unsafe extern "C" fn reovim_undo_native_file_acl(original: *const u8, filename: *const u8) {
    unsafe {
        let acl = os_get_acl(original);
        os_set_acl(filename, acl);
        os_free_acl(acl);
    }
}
unsafe extern "C" fn reovim_undo_native_owner_matches(
    original: *const u8,
    filename: *const u8,
) -> bool {
    #[cfg(unix)]
    unsafe {
        let mut original_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        let mut undo_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        !(os_fileinfo(original, original_info.as_mut_ptr())
            && os_fileinfo(filename, undo_info.as_mut_ptr())
            && original_info.assume_init_ref().uid != undo_info.assume_init_ref().uid
            && undo_info.assume_init_ref().uid != u64::from(getuid()))
    }
    #[cfg(not(unix))]
    {
        let _ = (original, filename);
        true
    }
}
unsafe extern "C-unwind" fn reovim_undo_native_file_message(
    kind: i32,
    name: *const u8,
    tag: *const u8,
    count: i64,
    heads: i64,
) {
    unsafe {
        match kind {
            0 => {
                smsg(
                    0,
                    s(c"%s"),
                    s(c"Cannot write undo file in any directory in 'undodir'"),
                );
            }
            1 => {
                smsg(
                    0,
                    s(c"Will not overwrite with undo file, cannot read: %s"),
                    name,
                );
            }
            2 => {
                smsg(
                    0,
                    s(c"Will not overwrite, this is not an undo file: %s"),
                    name,
                );
            }
            3 => {
                verb_msg(s(c"Skipping undo file write, nothing to undo"));
            }
            4 => {
                semsg(s(c"E828: Cannot open undo file for writing: %s"), name);
            }
            5 => {
                smsg(0, s(c"Writing undo file: %s"), name);
            }
            6 => {
                semsg(s(c"E829: Write error in undo file: %s"), name);
            }
            7 => {
                smsg(0, s(c"Not reading undo file, owner differs: %s"), name);
            }
            8 => {
                smsg(0, s(c"Reading undo file: %s"), name);
            }
            9 => {
                semsg(s(c"E822: Cannot open undo file for reading: %s"), name);
            }
            10 => {
                semsg(s(c"E823: Not an undo file: %s"), name);
            }
            11 => {
                semsg(s(c"E824: Incompatible undo file: %s"), name);
            }
            12 => give_warning(
                s(c"File contents changed, cannot use undo info"),
                true,
                true,
            ),
            13 => {
                smsg(0, s(c"Finished reading undo file %s"), name);
            }
            14 => {
                semsg(s(c"E825: Corrupted undo file (%s): %s"), tag, name);
            }
            15 => {
                semsg(s(c"Written %lld headers, ..."), count);
                semsg(s(c"... but numhead is %lld"), heads);
            }
            16 => {
                semsg(s(c"uhp_table entry %lld not used, leaking memory"), count);
            }
            _ => {}
        }
    }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/storage_retired_undo_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_undo_native_callbacks: [Callback; 21] = [
    Callback(reovim_undo_native_error as *const ()),
    Callback(reovim_undo_native_corruption as *const ()),
    Callback(reovim_undo_native_check as *const ()),
    Callback(reovim_undo_native_replay_message as *const ()),
    Callback(reovim_undo_native_extmark as *const ()),
    Callback(reovim_undo_native_apply_error as *const ()),
    Callback(reovim_undo_native_time_error as *const ()),
    Callback(reovim_undo_native_calendar as *const ()),
    Callback(reovim_undo_native_seconds as *const ()),
    Callback(reovim_undo_native_summary as *const ()),
    Callback(reovim_undo_native_leaf_prefix as *const ()),
    Callback(reovim_undo_native_leaf_saved as *const ()),
    Callback(reovim_undo_native_list_message as *const ()),
    Callback(reovim_undo_native_make_directory as *const ()),
    Callback(reovim_undo_native_metadata_string as *const ()),
    Callback(reovim_undo_native_resolve as *const ()),
    Callback(reovim_undo_native_descriptor_read as *const ()),
    Callback(reovim_undo_native_file_group as *const ()),
    Callback(reovim_undo_native_file_acl as *const ()),
    Callback(reovim_undo_native_owner_matches as *const ()),
    Callback(reovim_undo_native_file_message as *const ()),
];

// Host tables of the retired file.
// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for UndoHost {}
unsafe impl Sync for IoHost {}
unsafe impl Sync for CodecHost {}
unsafe impl Sync for SaveHost {}
unsafe impl Sync for ReplayHost {}
unsafe impl Sync for ApplyHost {}
unsafe impl Sync for TimeHost {}
unsafe impl Sync for ReportHost {}
unsafe impl Sync for MetadataHost {}
unsafe impl Sync for FileHost {}

#[unsafe(no_mangle)]
pub static reovim_storage_undo_host: UndoHost = UndoHost {
    memline: (&raw const reovim_memline_host).cast(),
    buffer: (&raw const reovim_storage_buffer_host).cast(),
    change: (&raw const reovim_storage_change_host).cast(),
    window: (&raw const reovim_window_host).cast(),
    allocation: (&raw const reovim_allocation_host).cast(),
    oldest: B_U_OLDHEAD,
    newest: B_U_NEWHEAD,
    current: B_U_CURHEAD,
    count: B_U_NUMHEAD,
    synced: B_U_SYNCED,
    saved_line: B_U_LINE_PTR,
    saved_number: B_U_LINE_LNUM,
    saved_column: B_U_LINE_COLNR,
    save_last: B_U_SAVE_NR_LAST,
    save_current: B_U_SAVE_NR_CUR,
    undolevel: B_P_UL,
    modifiable: B_P_MA,
    modified_set: B_MODIFIED_WAS_SET,
    warned: B_DID_WARN,
    // `U_DEBUG` is off: no magic fields.
    entry_magic: usize::MAX,
    header_magic: usize::MAX,
    global_level: &raw const p_ul,
    no_local: NO_LOCAL_UNDOLEVEL,
    no_sync: &raw const no_u_sync,
    sandbox: &raw const sandbox,
    textlock: &raw const textlock,
    locked: expr_map_locked,
    error: reovim_undo_native_error,
    save: &raw const reovim_storage_undo_save_host,
    beep: beep_flush,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_io_host: IoHost = IoHost {
    undo: &raw const reovim_storage_undo_host,
    write: fwrite,
    read: fread,
    byte: getc,
    short: get2c,
    word: get4c,
    time: get8ctime,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_codec_host: CodecHost = CodecHost {
    io: &raw const reovim_storage_undo_io_host,
    sequence_last: B_U_SEQ_LAST,
    sequence_current: B_U_SEQ_CUR,
    time_current: B_U_TIME_CUR,
    timestamp: os_time,
    corruption: reovim_undo_native_corruption,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_save_host: SaveHost = SaveHost {
    undo: &raw const reovim_storage_undo_host,
    new_change: B_NEW_CHANGE,
    marks: B_NAMEDM,
    visual: B_VISUAL,
    sequence_last: B_U_SEQ_LAST,
    sequence_current: B_U_SEQ_CUR,
    time_current: B_U_TIME_CUR,
    undo_undoes: &raw mut undo_undoes,
    warning: change_warning,
    clock: time,
    breakcheck: fast_breakcheck,
    check: reovim_undo_native_check,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_replay_host: ReplayHost = ReplayHost {
    undo: &raw const reovim_storage_undo_host,
    cpo: &raw const p_cpo,
    new_count: &raw mut u_newcount,
    old_count: &raw mut u_oldcount,
    kind: msg_ext_set_kind,
    message: reovim_undo_native_replay_message,
    apply: &raw const reovim_storage_undo_apply_host,
    report: &raw const reovim_storage_undo_report_host,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_apply_host: ApplyHost = ApplyHost {
    replay: &raw const reovim_storage_undo_replay_host,
    op_start: B_OP_START,
    op_end: B_OP_END,
    block: block_autocmds,
    unblock: unblock_autocmds,
    check_line: check_cursor_lnum,
    redraw_line: redrawWinline,
    extmark: reovim_undo_native_extmark,
    changed,
    beginline,
    error: reovim_undo_native_apply_error,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_time_host: TimeHost = TimeHost {
    replay: &raw const reovim_storage_undo_replay_host,
    last_mark: &raw mut lastmark,
    locked: text_locked,
    locked_message: text_locked_msg,
    timestamp: os_time,
    error: reovim_undo_native_time_error,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_report_host: ReportHost = ReportHost {
    time: &raw const reovim_storage_undo_time_host,
    array: (&raw const reovim_array_host).cast(),
    fold_flags: &raw const fdo_flags,
    undo_fold_flag: FDO_FLAG_UNDO,
    typed: &raw const KeyTyped,
    busy: &raw const global_busy,
    io_buffer: &raw mut IObuff,
    io_capacity: IOSIZE,
    messaging,
    open_fold: foldOpenCursor,
    check_position: check_pos,
    calendar: reovim_undo_native_calendar,
    seconds: reovim_undo_native_seconds,
    summary: reovim_undo_native_summary,
    leaf_prefix: reovim_undo_native_leaf_prefix,
    leaf_saved: reovim_undo_native_leaf_saved,
    start: msg_start,
    put: msg_puts,
    character: msg_putchar,
    end: msg_end,
    list_message: reovim_undo_native_list_message,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_metadata_host: MetadataHost = MetadataHost {
    undo: &raw const reovim_storage_undo_host,
    lifecycle: (&raw const reovim_storage_lifecycle_host).cast(),
    value: (&raw const reovim_value_host).cast(),
    sequence_last: B_U_SEQ_LAST,
    sequence_current: B_U_SEQ_CUR,
    time_current: B_U_TIME_CUR,
    directory: &raw const p_udir,
    resolve: reovim_undo_native_resolve,
    option_part: copy_option_part,
    is_directory: os_isdir,
    make_directory: reovim_undo_native_make_directory,
    string: reovim_undo_native_metadata_string,
    full_name: FullName_save,
    buffer_argument: get_buf_arg,
};
#[unsafe(no_mangle)]
pub static reovim_storage_undo_file_host: FileHost = FileHost {
    metadata: &raw const reovim_storage_undo_metadata_host,
    codec: &raw const reovim_storage_undo_codec_host,
    // `U_DEBUG` is off: no debug host.
    debug: ptr::null(),
    verbose: &raw const p_verbose,
    last_mark: &raw mut lastmark,
    full_name: B_FFNAME,
    fsync_option: B_P_FS,
    global_fsync: &raw const p_fs,
    read_flags: READ_FLAGS,
    write_flags: WRITE_FLAGS,
    open: os_open,
    descriptor_read: reovim_undo_native_descriptor_read,
    descriptor_close: close,
    remove: os_remove,
    permission: os_getperm,
    set_permission: os_setperm,
    group: reovim_undo_native_file_group,
    acl: reovim_undo_native_file_acl,
    owner_matches: reovim_undo_native_owner_matches,
    fdopen,
    fopen: os_fopen,
    fclose,
    flush: fflush,
    fsync: os_fsync,
    verbose_enter,
    verbose_leave,
    message: reovim_undo_native_file_message,
};

// C entry points of the retired file.
const UNDO: *const UndoHost = &raw const reovim_storage_undo_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `undo.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("u_save_cursor",entry_u_save_cursor,()->i32,reovim_undo_save_cursor(UNDO));
entry!("u_save",entry_u_save,(top:i32,bot:i32)->i32,reovim_undo_save_current(top,bot,UNDO));
entry!("u_save_buf",entry_u_save_buf,(b:*mut c_void,top:i32,bot:i32)->i32,reovim_undo_save(b,top,bot,UNDO));
entry!("u_savesub",entry_u_savesub,(line:i32)->i32,reovim_undo_save_range(line,0,0,UNDO));
entry!("u_inssub",entry_u_inssub,(line:i32)->i32,reovim_undo_save_range(line,0,1,UNDO));
entry!("u_savedel",entry_u_savedel,(line:i32,count:i32)->i32,reovim_undo_save_range(line,count,2,UNDO));
entry!("undo_allowed",entry_undo_allowed,(b:*mut c_void)->bool,reovim_undo_allowed(b,UNDO));
entry!("u_savecommon",entry_u_savecommon,(b:*mut c_void,top:i32,bot:i32,new_bot:i32,reload:bool)->i32,
    save::reovim_undo_save_common(b,top,bot,new_bot,reload,&raw const reovim_storage_undo_save_host));
entry!("u_compute_hash",entry_u_compute_hash,(b:*mut c_void,hash:*mut u8)->(),metadata::reovim_undo_hash(b,hash,UNDO));
entry!("u_get_undo_file_name",entry_u_get_undo_file_name,(name:*const u8,reading:bool)->*mut u8,
    metadata::reovim_undo_file_name(name,reading,&raw const reovim_storage_undo_metadata_host));
entry!("u_write_undo",entry_u_write_undo,(name:*const u8,force:bool,b:*mut c_void,hash:*mut u8)->(),
    file::reovim_undo_write_file(name,force,b,hash,&raw const reovim_storage_undo_file_host));
entry!("u_read_undo",entry_u_read_undo,(name:*mut u8,hash:*const u8,original:*const u8)->(),
    file::reovim_undo_read_file(name,hash,original,&raw const reovim_storage_undo_file_host));
entry!("u_undo",entry_u_undo,(count:i32)->(),replay::reovim_undo_command(count,false,&raw const reovim_storage_undo_replay_host));
entry!("u_redo",entry_u_redo,(count:i32)->(),replay::reovim_undo_command(count,true,&raw const reovim_storage_undo_replay_host));
entry!("u_undo_and_forget",entry_u_undo_and_forget,(count:i32,event:bool)->bool,
    replay::reovim_undo_forget(count,event,&raw const reovim_storage_undo_replay_host));
entry!("undo_time",entry_undo_time,(step:i32,sec:bool,file:bool,absolute:bool)->(),
    time::reovim_undo_time(step,sec,file,absolute,&raw const reovim_storage_undo_time_host));
entry!("undo_fmt_time",entry_undo_fmt_time,(out:*mut u8,capacity:usize,stamp:i64)->(),
    report::reovim_undo_format_time(out,capacity,stamp,&raw const reovim_storage_undo_report_host));
entry!("u_sync",entry_u_sync,(force:bool)->(),reovim_undo_sync(force,UNDO));
entry!("ex_undolist",entry_ex_undolist,(_eap:*mut c_void)->(),report::reovim_undo_list(&raw const reovim_storage_undo_report_host));
entry!("ex_undojoin",entry_ex_undojoin,(_eap:*mut c_void)->(),replay::reovim_undo_join(&raw const reovim_storage_undo_replay_host));
entry!("u_unchanged",entry_u_unchanged,(b:*mut c_void)->(),reovim_undo_unchanged(b,UNDO));
entry!("u_find_first_changed",entry_u_find_first_changed,()->(),reovim_undo_first_changed(UNDO));
entry!("u_update_save_nr",entry_u_update_save_nr,(b:*mut c_void)->(),reovim_undo_save_number(b,UNDO));
entry!("u_clearall",entry_u_clearall,(b:*mut c_void)->(),reovim_undo_clear(b,UNDO));
entry!("u_blockfree",entry_u_blockfree,(b:*mut c_void)->(),reovim_undo_block_free(b,UNDO));
entry!("u_clearallandblockfree",entry_u_clearallandblockfree,(b:*mut c_void)->(),reovim_undo_clear_and_free(b,UNDO));
entry!("u_clearline",entry_u_clearline,(b:*mut c_void)->(),reovim_undo_clear_line(b,UNDO));
entry!("u_undoline",entry_u_undoline,()->(),reovim_undo_line(UNDO));
entry!("bufIsChanged",entry_bufIsChanged,(b:*mut c_void)->bool,reovim_undo_buffer_changed(b,UNDO));
entry!("anyBufIsChanged",entry_anyBufIsChanged,()->bool,reovim_undo_any_changed(UNDO));
entry!("curbufIsChanged",entry_curbufIsChanged,()->bool,reovim_undo_current_changed(UNDO));
entry!("f_undofile",entry_f_undofile,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::reovim_undo_file_result(args,result,&raw const reovim_storage_undo_metadata_host));
entry!("f_undotree",entry_f_undotree,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::reovim_undo_tree_result(args,result,&raw const reovim_storage_undo_metadata_host));
entry!("u_force_get_undo_header",entry_u_force_get_undo_header,(b:*mut c_void)->*mut Header,reovim_undo_force_header(b,UNDO));
