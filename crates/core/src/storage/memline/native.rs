//! `memline.c` is not compiled under REOVIM_RUST_CORE: its C entry points, the six memline and
//! swap-file Host tables, their callbacks and the file-scope state live here.
//!
//! Non-pointer Host values are the C expressions of the retired initializers, written as
//! numbers with the expression in a comment; `tests/storage_retired_memline_verify.py` checks
//! every one of them (and the callback constants below) against the C headers.
use super::{
    Host, ZeroBlock,
    discovery::{
        reovim_storage_find_recovery, reovim_storage_make_swap, reovim_storage_swap_dictionary,
    },
    lifecycle::{
        FileStat, LifecycleHost, reovim_storage_all, reovim_storage_check_swap,
        reovim_storage_close, reovim_storage_file_in_directory, reovim_storage_goto_byte,
        reovim_storage_open, reovim_storage_open_file, reovim_storage_percent_name,
        reovim_storage_preserve, reovim_storage_set_flags, reovim_storage_set_name,
        reovim_storage_sync_all, reovim_storage_update_header,
    },
    recovery::reovim_storage_recover,
    reovim_ml_allocated, reovim_ml_append_buffer, reovim_ml_append_current,
    reovim_ml_bytes_to_long, reovim_ml_clear_marked, reovim_ml_current_deleted,
    reovim_ml_decrement, reovim_ml_decrement_skip, reovim_ml_delete_buffer,
    reovim_ml_delete_current, reovim_ml_deleted_len, reovim_ml_find_offset, reovim_ml_first_marked,
    reovim_ml_flush_deleted, reovim_ml_get, reovim_ml_get_buf, reovim_ml_get_length,
    reovim_ml_get_mut, reovim_ml_increment, reovim_ml_increment_skip, reovim_ml_length,
    reovim_ml_mark, reovim_ml_position, reovim_ml_position_char, reovim_ml_position_length,
    reovim_ml_replace, reovim_ml_replace_buf, reovim_ml_replace_current,
    reovim_ml_replace_current_len, report, selection,
};
use crate::{
    allocation::{AllocationHost, xfree, xrealloc},
    decoration::ApiString,
    message::{self, Host as MessageHost},
    storage::{change::ChangeHost, memfile::Host as MemfileHost, undo::UndoHost},
    value::{Dict, List, ValueHost, mbyte::Position, window::WindowHost},
};
use core::{
    ffi::{c_char, c_void},
    mem::MaybeUninit,
    ptr,
};

// Constants the retired callbacks used (verified against C by the retirement test).
/// `EVENT_SWAPEXISTS`
const EVENT_SWAPEXISTS: i32 = 109;
/// `EVENT_BUFREADPOST`
const EVENT_BUFREADPOST: i32 = 13;
/// `EVENT_BUFWINENTER`
const EVENT_BUFWINENTER: i32 = 16;
/// `kUIMessages`
const UI_MESSAGES: i32 = 4;
/// `FLUSH_TYPEAHEAD`
const FLUSH_TYPEAHEAD: i32 = 1;
/// `VIM_WARNING`
const VIM_WARNING: i32 = 2;
/// `UPD_NOT_VALID`
const UPD_NOT_VALID: i32 = 40;
/// `OPT_LOCAL`
const OPT_LOCAL: i32 = 2;
/// `kOptFileencoding`
const OPT_FILEENCODING: i32 = 92;
/// `kOptValTypeString`
const OPT_VAL_STRING: i32 = 2;
/// `HLF_E`
const HLF_E: i32 = 6;
/// `IOSIZE`
pub(super) const IOSIZE: usize = 1025;
/// `offsetof(buf_T, b_fnum)` (`b_fnum` is `handle`)
const BUF_FNUM: usize = 0;
/// `offsetof(buf_T, b_fname)`
pub(super) const BUF_FNAME: usize = 176;

/// `uv_stat_t` inside `FileInfo`: 12 `uint64_t` fields and four `uv_timespec_t`.
#[repr(C)]
struct FileInfo {
    dev: u64,
    mode: u64,
    nlink: u64,
    uid: u64,
    rest: [u64; 10],
    mtime_seconds: i64,
    mtime_nanos: i64,
    times: [i64; 4],
}
/// `StringBuilder` (`kvec_t(char)`).
#[repr(C)]
struct StringBuilder {
    size: usize,
    capacity: usize,
    items: *mut u8,
}
/// API `String`.
#[repr(C)]
struct NvimString {
    data: *mut u8,
    size: usize,
}
/// `OptVal` holding a string.
#[repr(C)]
struct OptVal {
    kind: i32,
    data: NvimString,
}

// The declarations use the exact Host field types; other modules declare some of the same C
// functions with differently spelled pointee types or without the unwind marker.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut curbuf: *mut c_void;
    static inhibit_delete_count: i32;
    static mut cmdmod: i32;
    static p_uc: i64;
    pub(super) static mut p_dir: *mut u8;
    pub(super) static mut p_shm: *mut u8;
    pub(super) static p_verbose: i64;
    static mut msg_silent: i32;
    static mut no_wait_return: i32;
    static mut need_wait_return: bool;
    static mut did_check_timestamps: bool;
    static mut need_check_timestamps: bool;
    static Versions: [*mut u8; 0];
    pub(super) static mut allbuf_lock: i32;
    pub(super) static mut msg_ext_skip_flush: bool;
    pub(super) static mut recoverymode: bool;
    pub(super) static mut swap_exists_action: i32;
    pub(super) static mut got_int: bool;
    pub(super) static mut NameBuff: [u8; 4096];
    pub(super) static msg_row: i32;
    pub(super) static mut cmdline_row: i32;
    static no_lines_msg: [c_char; 0];

    static reovim_memfile_host: MemfileHost;
    static reovim_allocation_host: AllocationHost;
    static reovim_window_host: WindowHost;
    static reovim_storage_undo_host: UndoHost;
    pub(super) static reovim_value_host: ValueHost;
    pub(super) static reovim_storage_change_host: ChangeHost;

    fn get_fileformat(buf: *mut c_void) -> i32;
    pub(crate) fn same_directory(a: *mut u8, b: *mut u8) -> bool;
    pub(crate) fn os_get_username(out: *mut u8, len: usize) -> i32;
    pub(crate) fn os_get_hostname(out: *mut u8, len: usize);
    pub(crate) fn os_get_pid() -> i64;
    pub(crate) fn home_replace(
        buf: *const c_void,
        src: *const u8,
        dst: *mut u8,
        len: usize,
        one: bool,
    ) -> usize;
    pub(crate) fn vim_tempname() -> *mut u8;
    pub(crate) fn path_fnamecmp(a: *const u8, b: *const u8) -> i32;
    pub(crate) fn vim_rename(from: *const u8, to: *const u8) -> i32;
    pub(crate) fn spell_delete_wordlist();
    pub(crate) fn vim_deltempdir();
    pub(crate) fn setpcmark();
    pub(crate) fn coladvance(window: *mut c_void, column: i32) -> i32;
    pub(crate) fn mb_adjust_cursor();
    pub(crate) fn fix_fname(name: *const u8) -> *mut u8;
    pub(crate) fn vim_ispathsep(c: i32) -> bool;
    pub(crate) fn path_tail(name: *const u8) -> *mut u8;
    pub(crate) fn concat_fnames(a: *const u8, b: *const u8, separator: bool) -> *mut u8;
    pub(crate) fn vim_FullName(name: *const u8, out: *mut u8, len: usize, force: bool) -> i32;
    pub(crate) fn uv_uptime(uptime: *mut f64) -> i32;
    pub(crate) fn os_time() -> u64;
    pub(crate) fn os_proc_running(pid: i32) -> bool;
    fn os_path_exists(path: *const u8) -> bool;
    pub(crate) fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    pub(super) fn path_is_absolute(path: *const u8) -> bool;
    pub(super) fn modname(name: *const u8, extension: *const u8, prepend_dot: bool) -> *mut u8;
    pub(super) fn set_vim_var_string(index: i32, value: *const u8, len: isize);
    pub(super) fn get_vim_var_str(index: i32) -> *const u8;
    pub(super) fn os_open(path: *const u8, flags: i32, mode: i32) -> i32;
    pub(super) fn read_eintr(fd: i32, buffer: *mut c_void, len: usize) -> isize;
    pub(super) fn close(fd: i32) -> i32;
    pub(super) fn copy_option_part(
        option: *mut *mut u8,
        buf: *mut u8,
        size: usize,
        seps: *const u8,
    ) -> usize;
    pub(super) fn expand_wildcards(
        count: i32,
        patterns: *mut *mut u8,
        found: *mut i32,
        files: *mut *mut *mut u8,
        flags: i32,
    ) -> i32;
    pub(super) fn FreeWild(count: i32, files: *mut *mut u8);
    pub(super) fn path_full_compare(
        a: *mut u8,
        b: *mut u8,
        check_name: bool,
        expand_env: bool,
    ) -> i32;
    pub(super) fn ui_flush();
    pub(super) fn os_ctime_r(clock: *const i64, out: *mut u8, len: usize, newline: bool)
    -> *mut u8;
    pub(super) fn os_isdir(path: *const u8) -> bool;
    pub(super) fn msg_reset_scroll();
    pub(super) fn os_remove(path: *const u8) -> i32;
    pub(super) fn line_breakcheck();
    pub(super) fn check_cursor(window: *mut c_void);

    fn os_fileinfo(path: *const u8, info: *mut FileInfo) -> bool;
    fn os_fileinfo_size(info: *const FileInfo) -> u64;
    fn os_fileinfo_inode(info: *const FileInfo) -> u64;
    fn os_fileinfo_link(path: *const u8, info: *mut FileInfo) -> bool;
    fn os_get_uname(uid: u32, out: *mut u8, len: usize) -> i32;
    fn readlink(path: *const u8, out: *mut u8, len: usize) -> isize;
    fn uv_strerror(err: i32) -> *const u8;
}
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn get_trans_bufname(buf: *mut c_void);
    fn shorten_dir(text: *mut u8);
    fn open_buffer(stdin: bool, cmd: *mut c_void, flags: i32) -> i32;
    fn after_pathsep(base: *const u8, p: *const u8) -> i32;
    fn expand_env(src: *const c_char, dst: *mut c_char, size: i32) -> usize;
    fn apply_autocmds(
        event: i32,
        name: *mut u8,
        name_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn has_autocmd(event: i32, name: *mut u8, buffer: *mut c_void) -> bool;
    fn home_replace_save(buf: *mut c_void, name: *const u8) -> *mut u8;
    fn flush_buffers(kind: i32);
    fn os_mkdir_recurse(
        dir: *const u8,
        mode: i32,
        failed: *mut *mut u8,
        created: *mut *mut u8,
    ) -> i32;
    fn do_dialog(
        kind: i32,
        title: *const c_char,
        message: *const u8,
        buttons: *const c_char,
        default: i32,
        textfield: *const c_char,
        ex_cmd: i32,
    ) -> i32;
    fn ui_has(extension: i32) -> bool;
    fn prompt_for_input(
        prompt: *const c_char,
        highlight: i32,
        one_key: bool,
        mouse: *mut bool,
    ) -> i32;
    pub(super) fn getout(exitval: i32);
    fn buf_spname(buf: *mut c_void) -> *const u8;
    fn setfname(buf: *mut c_void, full: *mut u8, short: *mut u8, message: bool) -> i32;
    fn readfile(
        name: *mut u8,
        short: *mut u8,
        from: i32,
        skip: i32,
        count: i32,
        eap: *mut c_void,
        flags: i32,
        silent: bool,
    ) -> i32;
    fn set_fileformat(format: i32, flags: i32);
    fn set_option_value_give_err(index: i32, value: OptVal, flags: i32);
    fn redraw_curbuf_later(kind: i32);
}

// The C message functions are thin wrappers over these Rust kernels; call them directly.
unsafe extern "C" {
    static reovim_message_core_host: MessageHost;
}
const MESSAGE: *const MessageHost = &raw const reovim_message_core_host;
unsafe fn iemsg(text: *const c_char) {
    unsafe { message::reovim_iemsg(text.cast(), MESSAGE) }
}
unsafe fn emsg(text: *const c_char) -> bool {
    unsafe { message::reovim_emsg(text.cast(), MESSAGE) }
}
unsafe fn msg(text: *const c_char, highlight: i32) -> bool {
    unsafe { message::reovim_msg(text.cast(), highlight, MESSAGE) }
}
unsafe fn verb_msg(text: *const c_char) -> i32 {
    unsafe { message::reovim_verb_msg(text.cast(), MESSAGE) }
}
unsafe fn set_keep_msg(text: *const c_char, highlight: i32) {
    unsafe { message::reovim_set_keep_msg(text.cast(), highlight, MESSAGE) }
}
unsafe fn msg_ext_set_kind(kind: *const c_char) {
    unsafe { message::reovim_msg_ext_set_kind(kind.cast(), MESSAGE) }
}
unsafe fn msg_putchar(c: i32) {
    unsafe { message::reovim_msg_putchar(c, MESSAGE) }
}
unsafe fn msg_puts(text: *const c_char) {
    unsafe { message::reovim_msg_puts(text.cast(), MESSAGE) }
}
unsafe fn msg_puts_hl(text: *const c_char, highlight: i32, history: bool) {
    unsafe { message::reovim_msg_puts_hl(text.cast(), highlight, history, MESSAGE) }
}
unsafe fn msg_outtrans(text: *const u8, highlight: i32, history: bool) -> i32 {
    unsafe { message::reovim_msg_outtrans(text, highlight, history, MESSAGE) }
}
unsafe fn msg_outnum(n: i32) {
    unsafe { message::reovim_msg_outnum(n, MESSAGE) }
}
unsafe fn msg_home_replace(name: *const u8) {
    unsafe { message::reovim_msg_home_replace(name, MESSAGE) }
}
unsafe fn msg_multiline(
    text: ApiString,
    highlight: i32,
    check_int: bool,
    history: bool,
    clear: *mut bool,
) {
    unsafe { message::reovim_msg_multiline(text, highlight, check_int, history, clear, MESSAGE) }
}
unsafe fn msg_start() {
    unsafe { message::reovim_msg_start(MESSAGE) }
}
unsafe fn msg_end() -> bool {
    unsafe { message::reovim_msg_end(MESSAGE) }
}

// File-scope state of the retired memline.c.
static mut LOWEST_MARKED: i32 = 0;
static mut RECURSIVE: i32 = 0;
static mut QUESTIONS: [u8; 4] = [0; 4];
static mut FLUSHING: bool = false;
static mut LAST_BUFFER: *mut c_void = ptr::null_mut();
static mut LAST_LINE: i32 = 0;
static mut LAST_CHUNK_LINE: i32 = 0;
static mut LAST_CHUNK: i32 = 0;
/// PID of swapfile owner, or zero if not running.
pub(super) static mut PROC_RUNNING: i32 = 0;

#[repr(transparent)]
pub struct SyncWrap<T>(pub T);
unsafe impl<T> Sync for SyncWrap<T> {}

// `_()` is the identity here: the REOVIM_RUST_CORE build has no HAVE_WORKING_LIBINTL.

unsafe extern "C-unwind" fn ml_error(kind: i32, buf: *mut c_void, number: i64) {
    unsafe {
        match kind {
            0 => {
                let text = format!("E315: ml_get: Invalid lnum: {number}");
                crate::message::siemsg_bytes(text.as_bytes());
            }
            1 => {
                get_trans_bufname(buf);
                shorten_dir((&raw mut NameBuff).cast());
                let fnum = *buf.cast::<u8>().add(BUF_FNUM).cast::<i32>();
                let name = crate::logging::cstr_lossy((&raw const NameBuff).cast());
                let text =
                    format!("E316: ml_get: Cannot find line {number}in buffer {fnum} {name}");
                crate::message::siemsg_bytes(text.as_bytes());
            }
            2 => iemsg(c"E317: Pointer block id wrong".as_ptr()),
            3 => {
                let text = format!("E322: Line number out of range: {number} past the end");
                crate::message::siemsg_bytes(text.as_bytes());
            }
            4 => {
                let text = format!("E323: Line count wrong in block {number}");
                crate::message::siemsg_bytes(text.as_bytes());
            }
            5 => iemsg(c"E317: Pointer block id wrong 2".as_ptr()),
            6 => {
                let text = format!("E320: Cannot find line {number}");
                crate::message::siemsg_bytes(text.as_bytes());
            }
            7 => iemsg(c"E317: Pointer block id wrong 3".as_ptr()),
            8 => iemsg(c"E318: Updated too many blocks?".as_ptr()),
            9 => set_keep_msg((&raw const no_lines_msg).cast(), 0),
            10 => iemsg(c"E317: Pointer block id wrong 4".as_ptr()),
            _ => {}
        }
    }
}
unsafe extern "C-unwind" fn ml_open_buffer() -> i32 {
    unsafe { open_buffer(false, ptr::null_mut(), 0) }
}

#[unsafe(export_name = "reovim_memline_host")]
pub static REOVIM_MEMLINE_HOST: SyncWrap<Host> = SyncWrap(Host {
    memfile: &raw const reovim_memfile_host,
    allocation: &raw const reovim_allocation_host,
    current: &raw mut curbuf,
    // offsetof(buf_T, b_ml), b_prev_line_count, flush_count, deleted_bytes, deleted_bytes2,
    // deleted_codepoints, deleted_codeunits, update_need_codepoints, update_callbacks.size
    lines_offset: 8,
    previous_lines: 12648,
    flush_count: 12744,
    deleted_bytes: 12712,
    deleted_bytes2: 12720,
    deleted_points: 12728,
    deleted_units: 12736,
    need_points: 12704,
    callbacks_size: 12680,
    inhibit: &raw const inhibit_delete_count,
    recursive: &raw mut RECURSIVE,
    questions: (&raw mut QUESTIONS).cast(),
    flushing: &raw mut FLUSHING,
    lowest: &raw mut LOWEST_MARKED,
    last_buffer: &raw mut LAST_BUFFER,
    last_line: &raw mut LAST_LINE,
    last_chunk_line: &raw mut LAST_CHUNK_LINE,
    last_chunk: &raw mut LAST_CHUNK,
    // offsetof(buf_T, b_p_fixeol), b_p_bin, b_p_eol
    fixeol: 10384,
    binary: 10136,
    eol: 10380,
    file_format: get_fileformat,
    // ML_GET_ALLOC_LINES is only defined for address-sanitizer builds.
    allocate_lines: false,
    error: ml_error,
    open_buffer: ml_open_buffer,
});

pub(crate) unsafe extern "C-unwind" fn find_swap_name(
    buf: *mut c_void,
    dirp: *mut *mut u8,
    old_fname: *mut u8,
    found_existing_dir: *mut bool,
) -> *mut u8 {
    unsafe { selection::select_swap(buf, dirp, old_fname, found_existing_dir) }
}
pub(crate) unsafe extern "C" fn storage_stat(name: *const u8, out: *mut FileStat) -> bool {
    unsafe {
        let mut info = MaybeUninit::<FileInfo>::uninit();
        if !os_fileinfo(name, info.as_mut_ptr()) {
            return false;
        }
        let info = info.as_ptr();
        *out = FileStat {
            seconds: (*info).mtime_seconds,
            nanos: (*info).mtime_nanos,
            size: os_fileinfo_size(info),
            inode: os_fileinfo_inode(info),
            mode: (*info).mode as i32,
        };
        true
    }
}
pub(crate) unsafe extern "C-unwind" fn storage_error(id: i32, buf: *mut c_void) {
    unsafe {
        match id {
            1 => {
                emsg(c"E301: Oops, lost the swap file!!!".as_ptr());
            }
            2 => {
                emsg(c"E302: Could not rename swap file".as_ptr());
            }
            3 => iemsg(c"E304: ml_upd_block0(): Didn't get block 0??".as_ptr()),
            4 => {
                let special = buf_spname(buf);
                let name = if special.is_null() {
                    *buf.cast::<u8>().add(BUF_FNAME).cast::<*const u8>()
                } else {
                    special
                };
                crate::message::semsg_fmt(
                    c"E303: Unable to open swap file for \"%s\", recovery impossible"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            5 => {
                emsg(c"E313: Cannot preserve, there is no swap file".as_ptr());
            }
            6 => {
                msg(c"File preserved".as_ptr(), 0);
            }
            7 => {
                emsg(c"E314: Preserve failed".as_ptr());
            }
            10 => iemsg(c"E298: Didn't get block nr 0?".as_ptr()),
            11 => iemsg(c"E298: Didn't get block nr 1?".as_ptr()),
            12 => iemsg(c"E298: Didn't get block nr 2?".as_ptr()),
            _ => {}
        }
    }
}

#[unsafe(export_name = "reovim_storage_lifecycle_host")]
pub static REOVIM_STORAGE_LIFECYCLE_HOST: SyncWrap<LifecycleHost> = SyncWrap(LifecycleHost {
    lines: &raw const REOVIM_MEMLINE_HOST.0,
    window: &raw const reovim_window_host,
    undo: &raw const reovim_storage_undo_host,
    // &cmdmod.cmod_flags (offsetof(cmdmod_T, cmod_flags) == 0)
    command_flags: &raw const cmdmod,
    update_count: &raw const p_uc,
    directory: &raw mut p_dir,
    // offsetof(buf_T, b_spell), b_p_swf, b_may_swap, b_p_ro, b_changed, b_flags, b_ffname,
    // b_p_fenc, b_mtime, b_mtime_ns, b_mtime_read, b_mtime_read_ns, b_orig_size, b_orig_mode
    spell: 11171,
    swapfile: 10672,
    may_swap: 11168,
    readonly: 10616,
    changed: 208,
    flags: 140,
    full_name: 160,
    encoding: 10400,
    mtime: 328,
    mtime_ns: 336,
    read_time: 344,
    read_ns: 352,
    original_size: 360,
    original_mode: 368,
    silent: &raw mut msg_silent,
    no_wait: &raw mut no_wait_return,
    need_wait: &raw mut need_wait_return,
    did_check: &raw mut did_check_timestamps,
    need_check: &raw mut need_check_timestamps,
    // &Versions[0]
    version: (&raw const Versions).cast(),
    // O_RDONLY
    readonly_flag: 0,
    // MAXPATHL
    path_capacity: 4096,
    exists: os_path_exists,
    full_path: vim_FullName,
    path_tail,
    concat: concat_fnames,
    home_replace,
    stat: storage_stat,
    // STRICMP(a, b) is strcasecmp with HAVE_STRCASECMP.
});

pub(super) unsafe extern "C" fn read_link(
    name: *const u8,
    out: *mut u8,
    capacity: usize,
    stop: *mut bool,
) -> i32 {
    unsafe {
        let ret = readlink(name, out, capacity) as i32;
        let errno = std::io::Error::last_os_error().raw_os_error();
        // EINVAL, ENOENT
        *stop = matches!(errno, Some(22) | Some(2));
        ret
    }
}
pub(super) unsafe extern "C-unwind" fn symlink_error(name: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            c"E773: Symlink loop for \"%s\"".as_ptr().cast(),
            &[crate::message::FormatArg::Str(name)],
        );
    }
}
pub(super) unsafe extern "C" fn after_separator(base: *const u8, p: *const u8) -> bool {
    unsafe { after_pathsep(base, p) != 0 }
}
pub(super) unsafe extern "C-unwind" fn swap_event(name: *const u8) {
    unsafe {
        apply_autocmds(
            EVENT_SWAPEXISTS,
            name.cast_mut(),
            ptr::null_mut(),
            false,
            ptr::null_mut(),
        );
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_start() {
    unsafe {
        msg_ext_set_kind(c"list_cmd".as_ptr());
        msg(c"Swap files found:".as_ptr(), 0);
        msg_putchar(i32::from(b'\n'));
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_directory(name: *const u8, unnamed: bool) {
    unsafe {
        if *name == b'.' && *name.add(1) == 0 {
            msg_puts(if unnamed {
                c"   In current directory:\n".as_ptr()
            } else {
                c"   Using specified name:\n".as_ptr()
            });
        } else {
            msg_puts(c"   In directory ".as_ptr());
            msg_home_replace(name);
            msg_puts(c":\n".as_ptr());
        }
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_file(count: i32, name: *mut u8) {
    unsafe {
        msg_outnum(count);
        msg_puts(c".    ".as_ptr());
        msg_puts(path_tail(name).cast());
        msg_putchar(i32::from(b'\n'));
        let mut message = StringBuilder {
            size: 0,
            capacity: IOSIZE,
            items: xrealloc(ptr::null_mut(), IOSIZE).cast(),
        };
        report::swap_info(name, (&raw mut message).cast());
        let mut need_clear = false;
        msg_multiline(
            ApiString {
                data: message.items,
                size: message.size,
            },
            0,
            false,
            false,
            &mut need_clear,
        );
        xfree(message.items.cast());
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_none() {
    unsafe { msg_puts(c"      -- none --\n".as_ptr()) }
}
pub(super) unsafe extern "C" fn expand(source: *const u8, dest: *mut u8, size: usize) {
    unsafe {
        expand_env(source.cast(), dest.cast(), size as i32);
    }
}

pub(super) unsafe extern "C" fn report_stat(
    name: *const u8,
    stamp: *mut i64,
    uid: *mut u64,
) -> bool {
    unsafe {
        let mut info = MaybeUninit::<FileInfo>::uninit();
        if !os_fileinfo(name, info.as_mut_ptr()) {
            return false;
        }
        *stamp = (*info.as_ptr()).mtime_seconds;
        *uid = (*info.as_ptr()).uid;
        true
    }
}
pub(super) unsafe extern "C" fn report_username(uid: u64, out: *mut u8, len: usize) -> i32 {
    unsafe { os_get_uname(uid as u32, out, len) }
}
pub(super) unsafe extern "C-unwind" fn report_append(
    out: *mut c_void,
    kind: i32,
    text: *const u8,
    number: i32,
) {
    let msg = out.cast::<crate::format::output::Builder>();
    let fixed = |s: &core::ffi::CStr| unsafe {
        crate::format::output::kv_push_bytes(msg, s.to_bytes());
    };
    let push_cstr = |p: *const u8| unsafe {
        if !p.is_null() {
            crate::format::output::kv_push_bytes(
                msg,
                core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
            );
        }
    };
    unsafe {
        match kind {
            3 => push_cstr(text),
            16 => {
                crate::format::output::kv_push_fmt(msg, format_args!("{number}"));
            }
            21 => fixed(c"\n"),
            23 => {
                push_cstr(text);
                fixed(c"\"\n");
            }
            0 => {
                fixed(c"          owned by: ");
                push_cstr(text);
            }
            1 => fixed(c"   dated: "),
            2 => fixed(c"             dated: "),
            4 => fixed(c"         [from Vim version 3.0]"),
            5 => fixed(c"         [does not look like a Nvim swap file]"),
            6 => fixed(c"         [garbled strings (not nul terminated)]"),
            7 => fixed(c"         file name: "),
            8 => fixed(c"[No Name]"),
            9 => fixed(c"\n          modified: "),
            10 => fixed(c"YES"),
            11 => fixed(c"no"),
            12 => fixed(c"\n         user name: "),
            13 => fixed(c"   host name: "),
            14 => fixed(c"\n         host name: "),
            15 => fixed(c"\n        process ID: "),
            17 => fixed(c" (STILL RUNNING)"),
            18 => fixed(c"\n         [not usable on this computer]"),
            19 => fixed(c"         [cannot be read]"),
            20 => fixed(c"         [cannot be opened]"),
            22 => fixed(c"Found a swap file by the name \""),
            24 => fixed(c"While opening file \""),
            25 => fixed(c"      CANNOT BE FOUND"),
            26 => fixed(c"      NEWER than swap file!\n"),
            27 => fixed(
                c"\n(1) Another program may be editing the same file.  If this is the case,\n    be careful not to end up with two different instances of the same\n    file when making changes.  Quit, or continue with caution.\n",
            ),
            28 => fixed(c"(2) An edit session for this file crashed.\n"),
            29 => fixed(c"    If this is the case, use \":recover\" or \"nvim -r "),
            30 => fixed(c"\"\n    to recover the changes (see \":help recovery\").\n"),
            31 => fixed(c"    If you did this already, delete the swap file \""),
            32 => fixed(c"\"\n    to avoid this message.\n"),
            _ => {}
        }
    }
}
pub(super) unsafe extern "C-unwind" fn attention_error() {
    unsafe {
        emsg(c"E325: ATTENTION".as_ptr());
    }
}

pub(super) unsafe extern "C" fn link_exists(name: *const u8) -> bool {
    let mut info = MaybeUninit::<FileInfo>::uninit();
    unsafe { os_fileinfo_link(name, info.as_mut_ptr()) }
}
pub(super) unsafe extern "C" fn has_swap_event(name: *mut u8, buffer: *mut c_void) -> bool {
    unsafe { has_autocmd(EVENT_SWAPEXISTS, name, buffer) }
}
pub(super) unsafe extern "C" fn home_name(name: *const u8) -> *mut u8 {
    unsafe { home_replace_save(ptr::null_mut(), name) }
}
pub(super) unsafe extern "C" fn flush_input() {
    unsafe { flush_buffers(FLUSH_TYPEAHEAD) }
}
pub(super) unsafe extern "C-unwind" fn make_directory(name: *const u8) {
    unsafe {
        let mut failed: *mut u8 = ptr::null_mut();
        let ret = os_mkdir_recurse(name, 0o755, &mut failed, ptr::null_mut());
        if ret != 0 {
            crate::message::semsg_fmt(
                c"E303: Unable to create directory \"%s\" for swap file, recovery impossible: %s"
                    .as_ptr()
                    .cast(),
                &[
                    crate::message::FormatArg::Str(failed),
                    crate::message::FormatArg::Str(uv_strerror(ret).cast()),
                ],
            );
            xfree(failed.cast());
        }
    }
}
pub(super) unsafe extern "C-unwind" fn selection_message(kind: i32) {
    unsafe {
        if kind == 0 {
            verb_msg(c"Found a swap file that is not useful, deleting it".as_ptr());
        } else if kind == 1 {
            msg_puts(c"\n".as_ptr());
        } else {
            emsg(c"E326: Too many swap files found".as_ptr());
        }
    }
}
pub(super) unsafe extern "C-unwind" fn dialog_tail(out: *mut c_void, name: *const u8) {
    let msg = out.cast::<crate::format::output::Builder>();
    unsafe {
        crate::format::output::kv_push_bytes(msg, b"Swap file \"");
        if !name.is_null() {
            crate::format::output::kv_push_bytes(
                msg,
                core::ffi::CStr::from_ptr(name.cast()).to_bytes(),
            );
        }
        crate::format::output::kv_push_bytes(msg, b"\" already exists!");
    }
}
pub(super) unsafe extern "C-unwind" fn swap_dialog(message: *const u8, running: bool) -> i32 {
    let buttons = if running {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Quit\n&Abort"
    } else {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Delete it\n&Quit\n&Abort"
    };
    unsafe {
        do_dialog(
            VIM_WARNING,
            c"VIM - ATTENTION".as_ptr(),
            message,
            buttons.as_ptr(),
            1,
            ptr::null(),
            0,
        )
    }
}
pub(super) unsafe extern "C-unwind" fn swap_multiline(out: *mut c_void) {
    unsafe {
        let msg = out.cast::<StringBuilder>();
        let mut clear = false;
        msg_ext_set_kind(c"wmsg".as_ptr());
        msg_multiline(
            ApiString {
                data: (*msg).items,
                size: (*msg).size,
            },
            0,
            false,
            false,
            &mut clear,
        );
    }
}

pub(super) unsafe extern "C" fn recovery_external() -> bool {
    unsafe { ui_has(UI_MESSAGES) }
}
pub(super) unsafe extern "C-unwind" fn recovery_choose() -> i32 {
    unsafe {
        prompt_for_input(
            c"Enter number of swap file to use (0 to quit): ".as_ptr(),
            0,
            false,
            ptr::null_mut(),
        )
    }
}
pub(super) unsafe extern "C" fn recovery_kind(kind: i32) {
    unsafe { msg_ext_set_kind(if kind == 0 { c"emsg" } else { c"wmsg" }.as_ptr()) }
}
pub(super) unsafe extern "C" fn recovery_special(buffer: *mut c_void) -> *const u8 {
    unsafe { buf_spname(buffer) }
}
pub(super) unsafe extern "C-unwind" fn recovery_name(buffer: *mut c_void, name: *const u8) -> i32 {
    unsafe { setfname(buffer, name.cast_mut(), ptr::null_mut(), true) }
}
pub(super) unsafe extern "C-unwind" fn recovery_read(
    name: *const u8,
    line: i32,
    skip: i32,
    count: i32,
    flags: i32,
) -> i32 {
    unsafe {
        readfile(
            name.cast_mut(),
            ptr::null_mut(),
            line,
            skip,
            count,
            ptr::null_mut(),
            flags,
            false,
        )
    }
}
pub(super) unsafe extern "C" fn recovery_format(format: i32) {
    unsafe { set_fileformat(format, OPT_LOCAL) }
}
pub(super) unsafe extern "C-unwind" fn recovery_encoding(encoding: *const u8) {
    unsafe {
        // CSTR_AS_OPTVAL(encoding)
        let size = core::ffi::CStr::from_ptr(encoding.cast()).count_bytes();
        set_option_value_give_err(
            OPT_FILEENCODING,
            OptVal {
                kind: OPT_VAL_STRING,
                data: NvimString {
                    data: encoding.cast_mut(),
                    size,
                },
            },
            OPT_LOCAL,
        );
    }
}
pub(super) unsafe extern "C" fn recovery_redraw() {
    unsafe { redraw_curbuf_later(UPD_NOT_VALID) }
}
pub(super) unsafe extern "C-unwind" fn recovery_post(kind: i32, buffer: *mut c_void) {
    unsafe {
        let name = *buffer.cast::<u8>().add(BUF_FNAME).cast::<*mut u8>();
        apply_autocmds(
            if kind == 0 {
                EVENT_BUFREADPOST
            } else {
                EVENT_BUFWINENTER
            },
            ptr::null_mut(),
            name,
            false,
            buffer,
        );
    }
}
static RECOVERY_TEXT: [&core::ffi::CStr; 10] = [
    c"???MANY LINES MISSING",
    c"???LINE COUNT WRONG",
    c"???EMPTY BLOCK",
    c"???LINES MISSING",
    c"???ILLEGAL BLOCK NUMBER",
    c"???BLOCK MISSING",
    c"??? from here until ???END lines may be messed up",
    c"??? from here until ???END lines may have been inserted/deleted",
    c"??? lines may be missing",
    c"???END",
];
pub(super) unsafe extern "C" fn recovery_text(kind: i32) -> *mut u8 {
    RECOVERY_TEXT[kind as usize].as_ptr().cast_mut().cast()
}
pub(super) unsafe extern "C-unwind" fn recovery_message(
    kind: i32,
    name: *const u8,
    block: *mut ZeroBlock,
) {
    let hl_id = HLF_E;
    unsafe {
        match kind {
            0 => {
                crate::message::semsg_fmt(
                    c"E305: No swap file found for %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            1 => msg_putchar(i32::from(b'\n')),
            2 => {
                crate::message::semsg_fmt(
                    c"E306: Cannot open %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            3 => {
                msg_start();
                msg_puts_hl(c"Unable to read block 0 from ".as_ptr(), hl_id, true);
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(
                    c"\nMaybe no changes were made or Nvim did not update the swap file.".as_ptr(),
                    hl_id,
                    true,
                );
                msg_end();
            }
            4 => {
                msg_start();
                msg_outtrans(name, 0, true);
                msg_puts_hl(
                    c" cannot be used with this version of Nvim.\n".as_ptr(),
                    0,
                    true,
                );
                msg_puts_hl(c"Use Vim version 3.0.\n".as_ptr(), 0, true);
                msg_end();
            }
            5 => {
                crate::message::semsg_fmt(
                    c"E307: %s does not look like a Nvim swap file"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            6 => {
                msg_start();
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(c" cannot be used on this computer.\n".as_ptr(), hl_id, true);
                msg_puts_hl(c"The file was created on ".as_ptr(), hl_id, true);
                (*block).filename[0] = 0;
                msg_puts_hl((&raw const (*block).hostname).cast(), hl_id, true);
                msg_puts_hl(c",\nor the file has been damaged.".as_ptr(), hl_id, true);
                msg_end();
            }
            7 => {
                msg_start();
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(
                    c" has been damaged (page size is smaller than minimum value).\n".as_ptr(),
                    hl_id,
                    true,
                );
                msg_end();
            }
            8 => {
                crate::message::smsg_fmt(
                    0,
                    c"Using swap file \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            9 => {
                msg_putchar(i32::from(b'\n'));
                crate::message::smsg_fmt(
                    0,
                    c"Original file \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
                msg_putchar(i32::from(b'\n'));
            }
            10 => {
                emsg(c"E308: Warning: Original file may have been changed".as_ptr());
            }
            11 => {
                crate::message::semsg_fmt(
                    c"E309: Unable to read block 1 from %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            12 => {
                emsg(c"E1364: Warning: Pointer block corrupted".as_ptr());
            }
            13 => {
                crate::message::semsg_fmt(
                    c"E310: Block 1 ID wrong (%s not a .swp file?)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            14 => {
                emsg(c"E311: Recovery Interrupted".as_ptr());
            }
            15 => {
                msg(c">>>>>>>>>>>>>\n".as_ptr(), 0);
                emsg(
                    c"E312: Errors detected while recovering; look for lines starting with ???"
                        .as_ptr(),
                );
            }
            16 => {
                msg_putchar(i32::from(b'\n'));
                msg(c"See \":help E312\" for more information.".as_ptr(), 0);
                msg(c"\n>>>>>>>>>>>>>".as_ptr(), 0);
            }
            17 => {
                msg(
                    c"Recovery completed. You should check if everything is OK.".as_ptr(),
                    0,
                );
                msg_puts(c"\n(You might want to write out this file under another name\n".as_ptr());
                msg_puts(c"and run diff with the original file to check for changes)".as_ptr());
            }
            18 => {
                msg(
                    c"Recovery completed. Buffer contents equals file contents.".as_ptr(),
                    0,
                );
            }
            19 => msg_puts(c"\nYou may want to delete the .swp file now.".as_ptr()),
            20 => {
                msg_puts(c"\nNote: process STILL RUNNING: ".as_ptr());
                msg_outnum(reovim_ml_bytes_to_long((&raw const (*block).pid).cast()) as i32);
            }
            21 => msg_puts(c"\n\n".as_ptr()),
            _ => {}
        }
    }
}

const MEMLINE: *const Host = &raw const REOVIM_MEMLINE_HOST.0;
const LIFECYCLE: *const LifecycleHost = &raw const REOVIM_STORAGE_LIFECYCLE_HOST.0;

/// Defines the C entry points of the retired memline.c; each calls the Rust kernel with the
/// Rust-owned Host directly.
macro_rules! entry {
    ($($c:literal fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $body:expr;)*) => {$(
        /// # Safety
        /// Retains the C entry point contract of the retired `memline.c` function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            unsafe { $body }
        }
    )*};
}
entry! {
    "ml_open" fn ml_open(buf: *mut c_void) -> i32 = reovim_storage_open(buf, LIFECYCLE);
    "ml_setname" fn ml_setname(buf: *mut c_void) = reovim_storage_set_name(buf, LIFECYCLE);
    "ml_open_files" fn ml_open_files() = reovim_storage_all(0, false, LIFECYCLE);
    "ml_open_file" fn ml_open_file(buf: *mut c_void) = reovim_storage_open_file(buf, LIFECYCLE);
    "check_need_swap" fn check_need_swap(newfile: bool) =
        reovim_storage_check_swap(newfile, LIFECYCLE);
    "ml_close" fn ml_close(buf: *mut c_void, del_file: i32) =
        reovim_storage_close(buf, del_file, LIFECYCLE);
    "ml_close_all" fn ml_close_all(del_file: bool) = reovim_storage_all(1, del_file, LIFECYCLE);
    "ml_close_notmod" fn ml_close_notmod() = reovim_storage_all(2, true, LIFECYCLE);
    "ml_timestamp" fn ml_timestamp(buf: *mut c_void) =
        reovim_storage_update_header(buf, 0, LIFECYCLE);
    "ml_recover" fn ml_recover(checkext: bool) =
        reovim_storage_recover(checkext);
    "recover_names" fn recover_names(
        fname: *mut u8,
        do_list: bool,
        ret_list: *mut List,
        nr: i32,
        fname_out: *mut *mut u8
    ) -> i32 = reovim_storage_find_recovery(fname, do_list, ret_list, nr, fname_out);
    "make_percent_swname" fn make_percent_swname(
        dir: *mut u8,
        dir_end: *mut u8,
        name: *const u8
    ) -> *mut u8 = reovim_storage_percent_name(dir, dir_end, name, LIFECYCLE);
    "swapfile_dict" fn swapfile_dict(fname: *const u8, d: *mut Dict) =
        reovim_storage_swap_dictionary(fname, d);
    "ml_sync_all" fn ml_sync_all(check_file: i32, check_char: i32, do_fsync: bool) =
        reovim_storage_sync_all(check_file, check_char, do_fsync, LIFECYCLE);
    "ml_preserve" fn ml_preserve(buf: *mut c_void, message: bool, do_fsync: bool) =
        reovim_storage_preserve(buf, message, do_fsync, LIFECYCLE);
    "ml_get" fn ml_get(lnum: i32) -> *mut u8 = reovim_ml_get(lnum, MEMLINE);
    "ml_get_buf" fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8 =
        reovim_ml_get_buf(buf, lnum, MEMLINE);
    "ml_get_buf_mut" fn ml_get_buf_mut(buf: *mut c_void, lnum: i32) -> *mut u8 =
        reovim_ml_get_mut(buf, lnum, MEMLINE);
    "ml_get_pos" fn ml_get_pos(pos: *const Position) -> *mut u8 = reovim_ml_position(pos, MEMLINE);
    "ml_get_len" fn ml_get_len(lnum: i32) -> i32 = reovim_ml_length(lnum, MEMLINE);
    "ml_get_pos_len" fn ml_get_pos_len(pos: *const Position) -> i32 =
        reovim_ml_position_length(pos, MEMLINE);
    "ml_get_buf_len" fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32 =
        reovim_ml_get_length(buf, lnum, MEMLINE);
    "gchar_pos" fn gchar_pos(pos: *const Position) -> i32 = reovim_ml_position_char(pos, MEMLINE);
    "ml_line_alloced" fn ml_line_alloced() -> i32 = reovim_ml_allocated(MEMLINE);
    // newfile ? ML_APPEND_NEW : 0
    "ml_append" fn ml_append(lnum: i32, line: *mut u8, len: i32, newfile: bool) -> i32 =
        reovim_ml_append_current(lnum, line, len, i32::from(newfile), MEMLINE);
    "ml_append_flags" fn ml_append_flags(lnum: i32, line: *mut u8, len: i32, flags: i32) -> i32 =
        reovim_ml_append_current(lnum, line, len, flags, MEMLINE);
    "ml_append_buf" fn ml_append_buf(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: bool
    ) -> i32 = reovim_ml_append_buffer(buf, lnum, line, len, newfile, MEMLINE);
    "ml_add_deleted_len" fn ml_add_deleted_len(text: *mut u8, len: isize) =
        reovim_ml_current_deleted(text, len, MEMLINE);
    "ml_add_deleted_len_buf" fn ml_add_deleted_len_buf(buf: *mut c_void, text: *mut u8, len: isize) =
        reovim_ml_deleted_len(buf, text, len, MEMLINE);
    "ml_replace" fn ml_replace(lnum: i32, line: *mut u8, copy: bool) -> i32 =
        reovim_ml_replace_current(lnum, line, copy, MEMLINE);
    "ml_replace_len" fn ml_replace_len(lnum: i32, line: *mut u8, len: usize, copy: bool) -> i32 =
        reovim_ml_replace_current_len(lnum, line, len, copy, MEMLINE);
    "ml_replace_buf" fn ml_replace_buf(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        copy: bool,
        noalloc: bool
    ) -> i32 = reovim_ml_replace_buf(buf, lnum, line, copy, noalloc, MEMLINE);
    "ml_replace_buf_len" fn ml_replace_buf_len(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        len: usize,
        copy: bool,
        noalloc: bool
    ) -> i32 = reovim_ml_replace(buf, lnum, line, len, copy, noalloc, MEMLINE);
    "ml_delete_buf" fn ml_delete_buf(buf: *mut c_void, lnum: i32, message: bool) -> i32 =
        reovim_ml_delete_buffer(buf, lnum, message, MEMLINE);
    "ml_delete" fn ml_delete(lnum: i32) -> i32 = reovim_ml_delete_current(lnum, 0, MEMLINE);
    "ml_delete_flags" fn ml_delete_flags(lnum: i32, flags: i32) -> i32 =
        reovim_ml_delete_current(lnum, flags, MEMLINE);
    "ml_setmarked" fn ml_setmarked(lnum: i32) = reovim_ml_mark(lnum, MEMLINE);
    "ml_firstmarked" fn ml_firstmarked() -> i32 = reovim_ml_first_marked(MEMLINE);
    "ml_clearmarked" fn ml_clearmarked() = reovim_ml_clear_marked(MEMLINE);
    "ml_flush_deleted_bytes" fn ml_flush_deleted_bytes(
        buf: *mut c_void,
        codepoints: *mut usize,
        codeunits: *mut usize
    ) -> usize = reovim_ml_flush_deleted(buf, codepoints, codeunits, MEMLINE);
    "makeswapname" fn makeswapname(
        fname: *mut u8,
        _ffname: *mut u8,
        _buf: *mut c_void,
        dir_name: *mut u8
    ) -> *mut u8 = reovim_storage_make_swap(fname, dir_name);
    "get_file_in_dir" fn get_file_in_dir(fname: *mut u8, dname: *mut u8) -> *mut u8 =
        reovim_storage_file_in_directory(fname, dname, LIFECYCLE);
    "ml_setflags" fn ml_setflags(buf: *mut c_void) = reovim_storage_set_flags(buf, LIFECYCLE);
    "ml_find_line_or_offset" fn ml_find_line_or_offset(
        buf: *mut c_void,
        lnum: i32,
        offp: *mut i32,
        no_ff: bool
    ) -> i32 = reovim_ml_find_offset(buf, lnum, offp, no_ff, MEMLINE);
    "goto_byte" fn goto_byte(cnt: i32) = reovim_storage_goto_byte(cnt, LIFECYCLE);
    "inc" fn inc(lp: *mut Position) -> i32 = reovim_ml_increment(lp, MEMLINE);
    "incl" fn incl(lp: *mut Position) -> i32 = reovim_ml_increment_skip(lp, MEMLINE);
    "dec" fn dec(lp: *mut Position) -> i32 = reovim_ml_decrement(lp, MEMLINE);
    "decl" fn decl(lp: *mut Position) -> i32 = reovim_ml_decrement_skip(lp, MEMLINE);
}
/// # Safety
/// Retains the C `resolve_symlink` contract (HAVE_READLINK only): `buf` has MAXPATHL bytes.
#[cfg(unix)]
#[unsafe(export_name = "resolve_symlink")]
pub unsafe extern "C-unwind" fn resolve_symlink(fname: *const u8, buf: *mut u8) -> i32 {
    unsafe { super::discovery::reovim_storage_resolve_symlink(fname, buf) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{offset_of, size_of};

    #[test]
    fn test_native_layouts_match_c() {
        // sizeof(FileInfo), offsetof(FileInfo, stat.st_{mode,uid,mtim.tv_sec,mtim.tv_nsec})
        assert_eq!(size_of::<FileInfo>(), 160);
        assert_eq!(offset_of!(FileInfo, mode), 8);
        assert_eq!(offset_of!(FileInfo, uid), 24);
        assert_eq!(offset_of!(FileInfo, mtime_seconds), 112);
        assert_eq!(offset_of!(FileInfo, mtime_nanos), 120);
        // sizeof(OptVal), offsetof(OptVal, data); sizeof(StringBuilder)
        assert_eq!(size_of::<OptVal>(), 24);
        assert_eq!(offset_of!(OptVal, data), 8);
        assert_eq!(size_of::<StringBuilder>(), 24);
        assert_eq!(offset_of!(StringBuilder, items), 16);
    }
}
