#![allow(unused_imports)]
//! `memline.c` is not compiled under REOVIM_RUST_CORE: its C entry points, the six memline and
//! swap-file Host tables, their callbacks and the file-scope state live here.
//!
//! Non-pointer Host values are the C expressions of the retired initializers, written as
//! numbers with the expression in a comment; `tests/storage_retired_memline_verify.py` checks
//! every one of them (and the callback constants below) against the C headers.
use super::{
    ZeroBlock,
    discovery::{
        reovim_storage_find_recovery, reovim_storage_make_swap, reovim_storage_swap_dictionary,
    },
    lifecycle::{
        FileStat, reovim_storage_all, reovim_storage_check_swap, reovim_storage_close,
        reovim_storage_file_in_directory, reovim_storage_goto_byte, reovim_storage_open,
        reovim_storage_open_file, reovim_storage_percent_name, reovim_storage_preserve,
        reovim_storage_set_flags, reovim_storage_set_name, reovim_storage_sync_all,
        reovim_storage_update_header,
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
use crate::upcalls_l5_input::reovim_upcall_l5i_buf_flush_buffers as flush_buffers;
use crate::{
    allocation::xfree,
    decoration::ApiString,
    message::{self},
    value::{Dict, List, mbyte::Position},
};
use core::sync::atomic::{AtomicI32, Ordering};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
use reovim_base::options_consts::{OptionData, OptionString, OptionValue};
use reovim_base::typed_refs::{LiveBuffer, buf};

// Constants the retired callbacks used (verified against C by the retirement test).
/// `EVENT_SWAPEXISTS`
const EVENT_SWAPEXISTS: i32 = 109;
/// `EVENT_BUFREADPOST`
const EVENT_BUFREADPOST: i32 = 13;
/// `EVENT_BUFWINENTER`
const EVENT_BUFWINENTER: i32 = 16;
/// `kUIMessages`
/// `FLUSH_TYPEAHEAD`
const FLUSH_TYPEAHEAD: i32 = 1;
/// `VIM_WARNING`
const VIM_WARNING: i32 = 2;
/// `UPD_NOT_VALID`
const UPD_NOT_VALID: i32 = 40;
/// `OPT_LOCAL`
const OPT_LOCAL: i32 = 2;
/// `kOptFileencoding`
const OPT_FILEENCODING: i32 = crate::options::ids::K_OPT_FILEENCODING;
/// `kOptValTypeString`
const OPT_VAL_STRING: i32 = 2;
/// `HLF_E`
const HLF_E: i32 = 6;
/// `IOSIZE`
pub const IOSIZE: usize = 1025;

/// `uv_stat_t` inside `FileInfo`: 12 `uint64_t` fields and four `uv_timespec_t`.
#[repr(C)]
#[derive(Default)]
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

/// Typed status notice emitted by swapfile selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionNotice {
    DeletingUnused,
    Newline,
    TooManySwapFiles,
}

/// Typed storage/swapfile lifecycle error or status notice (replacing magic integer IDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StorageError {
    LostSwapFile,
    RenameFailed,
    Block0Missing,
    UnableToOpen(*mut c_void),
    CannotPreserve,
    FilePreserved,
    PreserveFailed,
    BlockMissing(u8),
}

impl StorageError {
    /// Returns `(is_internal_error, is_error, message)` for static-message variants.
    #[inline]
    pub(super) const fn static_message(self) -> Option<(bool, bool, &'static core::ffi::CStr)> {
        match self {
            Self::LostSwapFile => Some((false, true, c"E301: Oops, lost the swap file!!!")),
            Self::RenameFailed => Some((false, true, c"E302: Could not rename swap file")),
            Self::Block0Missing => {
                Some((true, false, c"E304: ml_upd_block0(): Didn't get block 0??"))
            }
            Self::UnableToOpen(_) => None,
            Self::CannotPreserve => {
                Some((false, true, c"E313: Cannot preserve, there is no swap file"))
            }
            Self::FilePreserved => Some((false, false, c"File preserved")),
            Self::PreserveFailed => Some((false, true, c"E314: Preserve failed")),
            Self::BlockMissing(0) => Some((true, false, c"E298: Didn't get block nr 0?")),
            Self::BlockMissing(1) => Some((true, false, c"E298: Didn't get block nr 1?")),
            Self::BlockMissing(2) => Some((true, false, c"E298: Didn't get block nr 2?")),
            Self::BlockMissing(_) => None,
        }
    }
}

// The declarations use the exact Host field types; other modules declare some of the same C
// functions with differently spelled pointee types or without the unwind marker.
use crate::autocmd::apply_autocmds;
use crate::environment::expand::reovim_expand_env as expand_env;
use crate::environment::home::home_replace_save_c as home_replace_save;
use crate::environment::users::entry_os_get_uname as os_get_uname;
pub(crate) use crate::environment::users::entry_os_get_username as os_get_username;
pub(super) use crate::ffi::libc_ext::close;
#[cfg(unix)]
use crate::ffi::libc_ext::readlink;
pub(crate) use crate::ffi::libc_ext::strcasecmp;
pub(super) use crate::fileio::retired::{
    c_modname as modname, c_read_eintr as read_eintr, c_readfile as readfile,
};
pub(crate) use crate::fileio::retired::{
    c_vim_deltempdir as vim_deltempdir, c_vim_rename as vim_rename, c_vim_tempname as vim_tempname,
};
use crate::filesystem::operations::os_mkdir_recurse_c as os_mkdir_recurse;
use crate::runtime_rs::uv::error::UvError;
pub unsafe fn copy_option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    size: usize,
    seps: *const u8,
) -> usize {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { crate::options::copy_option_part(option, buf, size, seps.cast_mut()) }
}
use crate::paths::after_pathsep;
pub(super) use crate::startup::main_retired::getout;
use crate::storage::buffer_retired::{buf_spname, setfname};
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;

use message::reovim_do_dialog as do_dialog;
pub(super) use message::reovim_msg_reset_scroll as msg_reset_scroll;

pub(crate) use crate::environment::home::home_replace_c as home_replace;
pub(crate) use crate::environment::identity::{os_get_hostname, reovim_os_get_pid as os_get_pid};
pub(super) use crate::filesystem::descriptors::reovim_os_open as os_open;
pub(super) use crate::filesystem::operations::reovim_os_remove as os_remove;
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
use crate::filesystem::{
    reovim_os_fileinfo as os_fileinfo, reovim_os_fileinfo_link as os_fileinfo_link,
    reovim_os_path_exists as os_path_exists,
};
use crate::filesystem::{
    reovim_os_fileinfo_inode as os_fileinfo_inode, reovim_os_fileinfo_size as os_fileinfo_size,
};
use crate::options::option_retired::c_get_fileformat as get_fileformat;
use crate::options::option_retired::c_set_fileformat as dn_set_fileformat;
pub(crate) use crate::os_proc::os_proc_running;
pub(super) use crate::os_time::entry_os_ctime_r as os_ctime_r;
pub(crate) use crate::os_time::entry_os_time as os_time;
pub(crate) use crate::paths::retired::{
    entry_concat_fnames as concat_fnames, entry_fix_fname as fix_fname,
    entry_path_fnamecmp as path_fnamecmp, entry_path_tail as path_tail,
    entry_same_directory as same_directory, entry_vim_full_name as vim_FullName,
    entry_vim_ispathsep as vim_ispathsep,
};
pub(super) use crate::paths::retired::{
    entry_expand_wildcards as expand_wildcards, entry_free_wild as FreeWild,
    entry_path_full_compare as path_full_compare, entry_path_is_absolute as path_is_absolute,
};
pub(super) use crate::startup::globals_retired::NameBuff;
use crate::storage::buffer_retired::open_buffer;
pub(crate) use crate::upcalls_l3::reovim_upcall_l3_spell_delete_wordlist as spell_delete_wordlist;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_v_get_str as get_vim_var_str,
    reovim_upcall_l4e_v_set_str as set_vim_var_string,
};
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_coladvance as coladvance;
pub(crate) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
use crate::upcalls_l6_grid::reovim_upcall_l6g_stl_get_trans_bufname as dn_get_trans_bufname;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as ui_flush;
pub(crate) use crate::value::mbyte::retired::mb_adjust_cursor;
// passb-adapter:get_trans_bufname
#[inline]
unsafe fn get_trans_bufname(buf: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { dn_get_trans_bufname(buf as _) }
}
// passb-adapter:set_fileformat
#[inline]
unsafe fn set_fileformat(format: i32, flags: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { dn_set_fileformat(format as _, flags as _) }
}

use crate::autocmd::retired::has_autocmd;
use crate::options::option_retired::c_set_option_value_give_err as dn_set_option_value_give_err;
use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input as dn_prompt_for_input;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;

#[inline]
unsafe fn prompt_for_input(
    prompt: *const c_char,
    highlight: i32,
    one_key: bool,
    mouse: *mut bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { dn_prompt_for_input(prompt.cast_mut().cast(), highlight, one_key, mouse) }
}

#[inline]
unsafe fn set_option_value_give_err(index: i32, value: OptionValue, flags: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { dn_set_option_value_give_err(index, value, flags) }
}

// The C message functions are thin wrappers over these Rust kernels; call them directly.
use message::reovim_msg_ext_set_kind as msg_ext_set_kind;
use message::{
    reovim_emsg as emsg, reovim_iemsg as iemsg, reovim_msg as msg, reovim_msg_end as msg_end,
    reovim_msg_home_replace as msg_home_replace, reovim_msg_multiline as msg_multiline,
    reovim_msg_outnum as msg_outnum, reovim_msg_outtrans as msg_outtrans,
    reovim_msg_putchar as msg_putchar, reovim_msg_puts as msg_puts,
    reovim_msg_puts_hl as msg_puts_hl, reovim_msg_start as msg_start,
    reovim_set_keep_msg as set_keep_msg, reovim_verb_msg as verb_msg,
};

// File-scope state of the retired memline.c.

/// PID of swapfile owner, or zero if not running.
static PROC_RUNNING: AtomicI32 = AtomicI32::new(0);

#[inline]
pub(super) fn proc_running() -> i32 {
    PROC_RUNNING.load(Ordering::Relaxed)
}

#[inline]
pub(super) fn set_proc_running(pid: i32) {
    PROC_RUNNING.store(pid, Ordering::Relaxed);
}

// `_()` is the identity here: the REOVIM_RUST_CORE build has no HAVE_WORKING_LIBINTL.

fn format_ml_error_message(kind: i32, number: i64) -> Option<String> {
    match kind {
        0 => Some(format!("E315: ml_get: Invalid lnum: {number}")),
        2 => Some("E317: Pointer block id wrong".to_owned()),
        3 => Some(format!(
            "E322: Line number out of range: {number} past the end"
        )),
        4 => Some(format!("E323: Line count wrong in block {number}")),
        5 => Some("E317: Pointer block id wrong 2".to_owned()),
        6 => Some(format!("E320: Cannot find line {number}")),
        7 => Some("E317: Pointer block id wrong 3".to_owned()),
        8 => Some("E318: Updated too many blocks?".to_owned()),
        10 => Some("E317: Pointer block id wrong 4".to_owned()),
        _ => None,
    }
}

pub(crate) unsafe extern "C-unwind" fn ml_error(kind: i32, buf: *mut c_void, number: i64) {
    // SAFETY: Called on the main thread; for `kind == 1`, `buf` is a live `buf_T`.
    unsafe {
        if let Some(text) = format_ml_error_message(kind, number) {
            crate::message::siemsg_bytes(text.as_bytes());
            return;
        }
        match kind {
            1 => {
                if let Some(buf_ref) = LiveBuffer::from_raw(buf) {
                    get_trans_bufname(buf_ref.as_ptr());
                    crate::paths::native::shorten_dir(NameBuff.get().cast(), 0);
                    let fnum = buf_ref.number();
                    let name = crate::logging::cstr_lossy(NameBuff.get().cast_const().cast());
                    let text =
                        format!("E316: ml_get: Cannot find line {number}in buffer {fnum} {name}");
                    crate::message::siemsg_bytes(text.as_bytes());
                }
            }
            9 => set_keep_msg(
                (&raw const crate::startup::globals_retired::no_lines_msg).cast(),
                0,
            ),
            _ => {}
        }
    }
}
pub(crate) unsafe extern "C-unwind" fn ml_open_buffer() -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { open_buffer(false, ptr::null_mut(), 0) }
}

pub(crate) use selection::select_swap as find_swap_name;
unsafe fn stat_file_info(name: *const u8) -> Option<FileInfo> {
    let mut info = FileInfo::default();
    // SAFETY: Caller passes a valid NUL-terminated path C string on the main thread.
    unsafe { os_fileinfo(name, (&raw mut info).cast()).then_some(info) }
}

pub(crate) unsafe extern "C" fn storage_stat(name: *const u8, out: *mut FileStat) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated path and writable `FileStat` pointer.
    unsafe {
        let Some(info) = stat_file_info(name) else {
            return false;
        };
        let info_ptr = core::ptr::from_ref(&info);
        *out = FileStat {
            seconds: info.mtime_seconds,
            nanos: info.mtime_nanos,
            size: os_fileinfo_size(info_ptr.cast()),
            inode: os_fileinfo_inode(info_ptr.cast()),
            mode: info.mode as i32,
        };
        true
    }
}
pub(super) unsafe fn storage_error(error: StorageError) {
    // SAFETY: Caller upholds editor main-thread invariants and passes a live `buf_T` for `UnableToOpen`.
    unsafe {
        if let Some((is_iemsg, is_emsg, text)) = error.static_message() {
            if is_iemsg {
                iemsg(text.as_ptr().cast());
            } else if is_emsg {
                emsg(text.as_ptr().cast());
            } else {
                msg(text.as_ptr().cast(), 0);
            }
            return;
        }
        if let StorageError::UnableToOpen(buf) = error {
            let special = buf_spname(buf);
            let name = if special.is_null() {
                LiveBuffer::from_raw(buf)
                    .expect("live buffer")
                    .read(buf::FNAME)
                    .cast_const()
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
    }
}

pub(super) unsafe extern "C" fn read_link(
    name: *const u8,
    out: *mut u8,
    capacity: usize,
    stop: *mut bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let ret = readlink(name, out, capacity) as i32;
        let errno = std::io::Error::last_os_error().raw_os_error();
        // EINVAL, ENOENT
        *stop = matches!(errno, Some(22) | Some(2));
        ret
    }
}
pub(super) unsafe extern "C-unwind" fn symlink_error(name: *const u8) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        crate::message::semsg_fmt(
            c"E773: Symlink loop for \"%s\"".as_ptr().cast(),
            &[crate::message::FormatArg::Str(name)],
        );
    }
}
pub(super) use crate::paths::native::after_separator;
pub(super) unsafe extern "C-unwind" fn swap_event(name: *const u8) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        apply_autocmds(EVENT_SWAPEXISTS, name, ptr::null(), false, ptr::null_mut());
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_start() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        msg_ext_set_kind(c"list_cmd".as_ptr().cast());
        msg(c"Swap files found:".as_ptr().cast(), 0);
        msg_putchar(i32::from(b'\n'));
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_directory(name: *const u8, unnamed: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if *name == b'.' && *name.add(1) == 0 {
            msg_puts(
                if unnamed {
                    c"   In current directory:\n"
                } else {
                    c"   Using specified name:\n"
                }
                .as_ptr()
                .cast(),
            );
        } else {
            msg_puts(c"   In directory ".as_ptr().cast());
            msg_home_replace(name);
            msg_puts(c":\n".as_ptr().cast());
        }
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_file(count: i32, name: *mut u8) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        msg_outnum(count);
        msg_puts(c".    ".as_ptr().cast());
        msg_puts(path_tail(name).cast());
        msg_putchar(i32::from(b'\n'));
        let mut message = Vec::with_capacity(IOSIZE);
        report::swap_info(name, &mut message);
        let mut need_clear = false;
        msg_multiline(
            ApiString {
                data: message.as_mut_ptr(),
                size: message.len(),
            },
            0,
            false,
            false,
            &mut need_clear,
        );
    }
}
pub(super) unsafe extern "C-unwind" fn recovery_none() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { msg_puts(c"      -- none --\n".as_ptr().cast()) }
}
pub(super) unsafe extern "C" fn expand(source: *const u8, dest: *mut u8, size: usize) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        expand_env(source, dest, size as i32);
    }
}

pub(super) unsafe fn report_stat_pair(name: *const u8) -> Option<(i64, u64)> {
    // SAFETY: Caller passes a valid NUL-terminated path on the main thread.
    let info = unsafe { stat_file_info(name) }?;
    Some((info.mtime_seconds, info.uid))
}
pub(super) unsafe extern "C" fn report_username(uid: u64, out: *mut u8, len: usize) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { os_get_uname(uid as u32, out, len) }
}
pub(super) unsafe extern "C-unwind" fn attention_error() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        emsg(c"E325: ATTENTION".as_ptr().cast());
    }
}

pub(super) unsafe extern "C" fn link_exists(name: *const u8) -> bool {
    let mut info = FileInfo::default();
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { os_fileinfo_link(name, (&raw mut info).cast()) }
}
pub(super) unsafe extern "C" fn has_swap_event(name: *mut u8, buffer: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { has_autocmd(EVENT_SWAPEXISTS, name, buffer) }
}
pub(super) unsafe extern "C" fn home_name(name: *const u8) -> *mut u8 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { home_replace_save(ptr::null_mut(), name) }
}
pub(super) unsafe extern "C" fn flush_input() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { flush_buffers(FLUSH_TYPEAHEAD) }
}
pub(super) unsafe extern "C-unwind" fn make_directory(name: *const u8) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
                    crate::message::FormatArg::Str(UvError(ret).message_ptr().cast()),
                ],
            );
            xfree(failed.cast());
        }
    }
}
pub(super) unsafe fn selection_message(notice: SelectionNotice) {
    // SAFETY: Caller upholds editor main-thread invariants.
    unsafe {
        match notice {
            SelectionNotice::DeletingUnused => {
                verb_msg(
                    c"Found a swap file that is not useful, deleting it"
                        .as_ptr()
                        .cast(),
                );
            }
            SelectionNotice::Newline => msg_puts(c"\n".as_ptr().cast()),
            SelectionNotice::TooManySwapFiles => {
                emsg(c"E326: Too many swap files found".as_ptr().cast());
            }
        }
    }
}
pub(super) unsafe extern "C-unwind" fn swap_dialog(message: *const u8, running: bool) -> i32 {
    let buttons = if running {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Quit\n&Abort"
    } else {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Delete it\n&Quit\n&Abort"
    };
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        do_dialog(
            VIM_WARNING,
            c"VIM - ATTENTION".as_ptr().cast(),
            message,
            buttons.as_ptr().cast(),
            1,
            ptr::null(),
            0,
        )
    }
}
pub(super) unsafe fn swap_multiline(bytes: &[u8]) {
    // SAFETY: Main-thread message subsystem upholds invariants; `bytes` is live for `msg_multiline`.
    unsafe {
        let mut clear = false;
        msg_ext_set_kind(c"wmsg".as_ptr().cast());
        msg_multiline(
            ApiString {
                data: bytes.as_ptr().cast_mut(),
                size: bytes.len(),
            },
            0,
            false,
            false,
            &mut clear,
        );
    }
}

pub(super) use crate::upcalls_l6_ui::ui_has_messages as recovery_external;
pub(super) unsafe extern "C-unwind" fn recovery_choose() -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        prompt_for_input(
            c"Enter number of swap file to use (0 to quit): ".as_ptr(),
            0,
            false,
            ptr::null_mut(),
        )
    }
}
/// Typed message kind for swapfile recovery output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryMsgKind {
    Error,
    Warning,
}

/// Typed post-recovery autocmd event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryAutocmd {
    BufReadPost,
    BufWinEnter,
}

/// Typed placeholder line markers inserted during damaged swapfile recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryMarker {
    ManyLinesMissing,
    LineCountWrong,
    EmptyBlock,
    LinesMissing,
    IllegalBlockNumber,
    BlockMissing,
    LinesMessedUp,
    LinesInsertedDeleted,
    MayBeMissing,
    End,
}

impl RecoveryMarker {
    #[inline]
    pub(super) const fn as_cstr(self) -> &'static core::ffi::CStr {
        match self {
            Self::ManyLinesMissing => c"???MANY LINES MISSING",
            Self::LineCountWrong => c"???LINE COUNT WRONG",
            Self::EmptyBlock => c"???EMPTY BLOCK",
            Self::LinesMissing => c"???LINES MISSING",
            Self::IllegalBlockNumber => c"???ILLEGAL BLOCK NUMBER",
            Self::BlockMissing => c"???BLOCK MISSING",
            Self::LinesMessedUp => c"??? from here until ???END lines may be messed up",
            Self::LinesInsertedDeleted => {
                c"??? from here until ???END lines may have been inserted/deleted"
            }
            Self::MayBeMissing => c"??? lines may be missing",
            Self::End => c"???END",
        }
    }
}

/// Typed diagnostics emitted during `:recover` (replacing 22 magic integer codes).
pub(super) enum RecoveryMessage {
    NoSwapFileFound(*const u8),
    Newline,
    CannotOpen(*const u8),
    UnableToReadBlock0(*const u8),
    Vim30(*const u8),
    NotSwapFile(*const u8),
    CannotUseOnComputer {
        name: *const u8,
        block: *mut ZeroBlock,
    },
    PageSizeTooSmall(*const u8),
    UsingSwapFile(*const u8),
    OriginalFile(*const u8),
    OriginalFileChanged,
    UnableToReadBlock1(*const u8),
    PointerBlockCorrupted,
    Block1IdWrong(*const u8),
    Interrupted,
    ErrorsDetectedHeader,
    ErrorsDetectedFooter,
    CompletedModified,
    CompletedUnchanged,
    DeleteSwapHint,
    ProcessStillRunning(*mut ZeroBlock),
    TrailingBlankLines,
}

pub(super) unsafe fn recovery_kind(kind: RecoveryMsgKind) {
    let label = match kind {
        RecoveryMsgKind::Error => c"emsg",
        RecoveryMsgKind::Warning => c"wmsg",
    };
    // SAFETY: Main-thread message subsystem upholds invariants.
    unsafe { msg_ext_set_kind(label.as_ptr().cast()) }
}
pub(super) use crate::storage::buffer_retired::buf_spname as recovery_special;
pub(super) unsafe extern "C-unwind" fn recovery_name(buffer: *mut c_void, name: *const u8) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { setfname(buffer, name.cast_mut(), ptr::null_mut(), true) }
}
pub(super) unsafe extern "C-unwind" fn recovery_read(
    name: *const u8,
    line: i32,
    skip: i32,
    count: i32,
    flags: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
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
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { set_fileformat(format, OPT_LOCAL) }
}
pub(super) unsafe extern "C-unwind" fn recovery_encoding(encoding: *const u8) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        // CSTR_AS_OPTVAL(encoding)
        let size = core::ffi::CStr::from_ptr(encoding.cast()).count_bytes();
        let value = OptionValue {
            kind: OPT_VAL_STRING,
            data: OptionData {
                string: OptionString {
                    data: encoding.cast_mut(),
                    size,
                },
            },
        };
        set_option_value_give_err(OPT_FILEENCODING, value, OPT_LOCAL);
    }
}
pub(super) unsafe extern "C" fn recovery_redraw() {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { redraw_curbuf_later(UPD_NOT_VALID) }
}
pub(super) unsafe fn recovery_post(event: RecoveryAutocmd, buffer: *mut c_void) {
    let event_id = match event {
        RecoveryAutocmd::BufReadPost => EVENT_BUFREADPOST,
        RecoveryAutocmd::BufWinEnter => EVENT_BUFWINENTER,
    };
    // SAFETY: Caller passes a live `buf_T` on the main thread.
    unsafe {
        let name = LiveBuffer::from_raw(buffer)
            .expect("live buffer")
            .read(buf::FNAME);
        apply_autocmds(event_id, ptr::null(), name.cast_const(), false, buffer);
    }
}

pub(super) unsafe fn recovery_message(msg_kind: RecoveryMessage) {
    let hl_id = HLF_E;
    // SAFETY: Caller passes valid NUL-terminated names and live `ZeroBlock` pointers on the main thread.
    unsafe {
        match msg_kind {
            RecoveryMessage::NoSwapFileFound(name) => {
                crate::message::semsg_fmt(
                    c"E305: No swap file found for %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::Newline => msg_putchar(i32::from(b'\n')),
            RecoveryMessage::CannotOpen(name) => {
                crate::message::semsg_fmt(
                    c"E306: Cannot open %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::UnableToReadBlock0(name) => {
                msg_start();
                msg_puts_hl(c"Unable to read block 0 from ".as_ptr().cast(), hl_id, true);
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(
                    c"\nMaybe no changes were made or Nvim did not update the swap file."
                        .as_ptr()
                        .cast(),
                    hl_id,
                    true,
                );
                msg_end();
            }
            RecoveryMessage::Vim30(name) => {
                msg_start();
                msg_outtrans(name, 0, true);
                msg_puts_hl(
                    c" cannot be used with this version of Nvim.\n"
                        .as_ptr()
                        .cast(),
                    0,
                    true,
                );
                msg_puts_hl(c"Use Vim version 3.0.\n".as_ptr().cast(), 0, true);
                msg_end();
            }
            RecoveryMessage::NotSwapFile(name) => {
                crate::message::semsg_fmt(
                    c"E307: %s does not look like a Nvim swap file"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::CannotUseOnComputer { name, block } => {
                msg_start();
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(
                    c" cannot be used on this computer.\n".as_ptr().cast(),
                    hl_id,
                    true,
                );
                msg_puts_hl(c"The file was created on ".as_ptr().cast(), hl_id, true);
                (*block).filename[0] = 0;
                msg_puts_hl((&raw const (*block).hostname).cast(), hl_id, true);
                msg_puts_hl(
                    c",\nor the file has been damaged.".as_ptr().cast(),
                    hl_id,
                    true,
                );
                msg_end();
            }
            RecoveryMessage::PageSizeTooSmall(name) => {
                msg_start();
                msg_outtrans(name, hl_id, true);
                msg_puts_hl(
                    c" has been damaged (page size is smaller than minimum value).\n"
                        .as_ptr()
                        .cast(),
                    hl_id,
                    true,
                );
                msg_end();
            }
            RecoveryMessage::UsingSwapFile(name) => {
                crate::message::smsg_fmt(
                    0,
                    c"Using swap file \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::OriginalFile(name) => {
                msg_putchar(i32::from(b'\n'));
                crate::message::smsg_fmt(
                    0,
                    c"Original file \"%s\"".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
                msg_putchar(i32::from(b'\n'));
            }
            RecoveryMessage::OriginalFileChanged => {
                emsg(
                    c"E308: Warning: Original file may have been changed"
                        .as_ptr()
                        .cast(),
                );
            }
            RecoveryMessage::UnableToReadBlock1(name) => {
                crate::message::semsg_fmt(
                    c"E309: Unable to read block 1 from %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::PointerBlockCorrupted => {
                emsg(c"E1364: Warning: Pointer block corrupted".as_ptr().cast());
            }
            RecoveryMessage::Block1IdWrong(name) => {
                crate::message::semsg_fmt(
                    c"E310: Block 1 ID wrong (%s not a .swp file?)"
                        .as_ptr()
                        .cast(),
                    &[crate::message::FormatArg::Str(name)],
                );
            }
            RecoveryMessage::Interrupted => {
                emsg(c"E311: Recovery Interrupted".as_ptr().cast());
            }
            RecoveryMessage::ErrorsDetectedHeader => {
                msg(c">>>>>>>>>>>>>\n".as_ptr().cast(), 0);
                emsg(
                    c"E312: Errors detected while recovering; look for lines starting with ???"
                        .as_ptr()
                        .cast(),
                );
            }
            RecoveryMessage::ErrorsDetectedFooter => {
                msg_putchar(i32::from(b'\n'));
                msg(
                    c"See \":help E312\" for more information.".as_ptr().cast(),
                    0,
                );
                msg(c"\n>>>>>>>>>>>>>".as_ptr().cast(), 0);
            }
            RecoveryMessage::CompletedModified => {
                msg(
                    c"Recovery completed. You should check if everything is OK."
                        .as_ptr()
                        .cast(),
                    0,
                );
                msg_puts(
                    c"\n(You might want to write out this file under another name\n"
                        .as_ptr()
                        .cast(),
                );
                msg_puts(
                    c"and run diff with the original file to check for changes)"
                        .as_ptr()
                        .cast(),
                );
            }
            RecoveryMessage::CompletedUnchanged => {
                msg(
                    c"Recovery completed. Buffer contents equals file contents."
                        .as_ptr()
                        .cast(),
                    0,
                );
            }
            RecoveryMessage::DeleteSwapHint => {
                msg_puts(
                    c"\nYou may want to delete the .swp file now."
                        .as_ptr()
                        .cast(),
                );
            }
            RecoveryMessage::ProcessStillRunning(block) => {
                msg_puts(c"\nNote: process STILL RUNNING: ".as_ptr().cast());
                msg_outnum(reovim_ml_bytes_to_long((&raw const (*block).pid).cast()) as i32);
            }
            RecoveryMessage::TrailingBlankLines => msg_puts(c"\n\n".as_ptr().cast()),
        }
    }
}

/// Defines the C entry points of the retired memline.c; each calls the Rust kernel directly.
macro_rules! entry {
    ($($c:literal fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $body:expr;)*) => {$(
        /// # Safety
        /// Retains the C entry point contract of the retired `memline.c` function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $body }
        }
    )*};
}
entry! {
    "ml_open" fn ml_open(buf: *mut c_void) -> i32 = reovim_storage_open(buf);
    "ml_setname" fn ml_setname(buf: *mut c_void) = reovim_storage_set_name(buf);
    "ml_open_files" fn ml_open_files() = reovim_storage_all(0, false);
    "ml_open_file" fn ml_open_file(buf: *mut c_void) = reovim_storage_open_file(buf);
    "check_need_swap" fn check_need_swap(newfile: bool) =
        reovim_storage_check_swap(newfile);
    "ml_close" fn ml_close(buf: *mut c_void, del_file: i32) =
        reovim_storage_close(buf, del_file);
    "ml_close_all" fn ml_close_all(del_file: bool) = reovim_storage_all(1, del_file);
    "ml_close_notmod" fn ml_close_notmod() = reovim_storage_all(2, true);
    "ml_timestamp" fn ml_timestamp(buf: *mut c_void) =
        reovim_storage_update_header(buf, 0);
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
    ) -> *mut u8 = reovim_storage_percent_name(dir, dir_end, name);
    "swapfile_dict" fn swapfile_dict(fname: *const u8, d: *mut Dict) =
        reovim_storage_swap_dictionary(fname, d);
    "ml_sync_all" fn ml_sync_all(check_file: i32, check_char: i32, do_fsync: bool) =
        reovim_storage_sync_all(check_file, check_char, do_fsync);
    "ml_preserve" fn ml_preserve(buf: *mut c_void, message: bool, do_fsync: bool) =
        reovim_storage_preserve(buf, message, do_fsync);
    "ml_get" fn ml_get(lnum: i32) -> *mut u8 = reovim_ml_get(lnum);
    "ml_get_buf" fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8 =
        reovim_ml_get_buf(buf, lnum);
    "ml_get_buf_mut" fn ml_get_buf_mut(buf: *mut c_void, lnum: i32) -> *mut u8 =
        reovim_ml_get_mut(buf, lnum);
    "ml_get_pos" fn ml_get_pos(pos: *const Position) -> *mut u8 = reovim_ml_position(pos);
    "ml_get_len" fn ml_get_len(lnum: i32) -> i32 = reovim_ml_length(lnum);
    "ml_get_pos_len" fn ml_get_pos_len(pos: *const Position) -> i32 =
        reovim_ml_position_length(pos);
    "ml_get_buf_len" fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32 =
        reovim_ml_get_length(buf, lnum);
    "gchar_pos" fn gchar_pos(pos: *const Position) -> i32 = reovim_ml_position_char(pos);
    "ml_line_alloced" fn ml_line_alloced() -> i32 = reovim_ml_allocated();
    // newfile ? ML_APPEND_NEW : 0
    "ml_append" fn ml_append(lnum: i32, line: *mut u8, len: i32, newfile: bool) -> i32 =
        reovim_ml_append_current(lnum, line, len, i32::from(newfile));
    "ml_append_flags" fn ml_append_flags(lnum: i32, line: *mut u8, len: i32, flags: i32) -> i32 =
        reovim_ml_append_current(lnum, line, len, flags);
    "ml_append_buf" fn ml_append_buf(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: bool
    ) -> i32 = reovim_ml_append_buffer(buf, lnum, line, len, newfile);
    "ml_add_deleted_len" fn ml_add_deleted_len(text: *mut u8, len: isize) =
        reovim_ml_current_deleted(text, len);
    "ml_add_deleted_len_buf" fn ml_add_deleted_len_buf(buf: *mut c_void, text: *mut u8, len: isize) =
        reovim_ml_deleted_len(buf, text, len);
    "ml_replace" fn ml_replace(lnum: i32, line: *mut u8, copy: bool) -> i32 =
        reovim_ml_replace_current(lnum, line, copy);
    "ml_replace_len" fn ml_replace_len(lnum: i32, line: *mut u8, len: usize, copy: bool) -> i32 =
        reovim_ml_replace_current_len(lnum, line, len, copy);
    "ml_replace_buf" fn ml_replace_buf(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        copy: bool,
        noalloc: bool
    ) -> i32 = reovim_ml_replace_buf(buf, lnum, line, copy, noalloc);
    "ml_replace_buf_len" fn ml_replace_buf_len(
        buf: *mut c_void,
        lnum: i32,
        line: *mut u8,
        len: usize,
        copy: bool,
        noalloc: bool
    ) -> i32 = reovim_ml_replace(buf, lnum, line, len, copy, noalloc);
    "ml_delete_buf" fn ml_delete_buf(buf: *mut c_void, lnum: i32, message: bool) -> i32 =
        reovim_ml_delete_buffer(buf, lnum, message);
    "ml_delete" fn ml_delete(lnum: i32) -> i32 = reovim_ml_delete_current(lnum, 0);
    "ml_delete_flags" fn ml_delete_flags(lnum: i32, flags: i32) -> i32 =
        reovim_ml_delete_current(lnum, flags);
    "ml_setmarked" fn ml_setmarked(lnum: i32) = reovim_ml_mark(lnum);
    "ml_firstmarked" fn ml_firstmarked() -> i32 = reovim_ml_first_marked();
    "ml_clearmarked" fn ml_clearmarked() = reovim_ml_clear_marked();
    "ml_flush_deleted_bytes" fn ml_flush_deleted_bytes(
        buf: *mut c_void,
        codepoints: *mut usize,
        codeunits: *mut usize
    ) -> usize = reovim_ml_flush_deleted(buf, codepoints, codeunits);
    "makeswapname" fn makeswapname(
        fname: *mut u8,
        _ffname: *mut u8,
        _buf: *mut c_void,
        dir_name: *mut u8
    ) -> *mut u8 = reovim_storage_make_swap(fname, dir_name);
    "get_file_in_dir" fn get_file_in_dir(fname: *mut u8, dname: *mut u8) -> *mut u8 =
        reovim_storage_file_in_directory(fname, dname);
    "ml_setflags" fn ml_setflags(buf: *mut c_void) = reovim_storage_set_flags(buf);
    "ml_find_line_or_offset" fn ml_find_line_or_offset(
        buf: *mut c_void,
        lnum: i32,
        offp: *mut i32,
        no_ff: bool
    ) -> i32 = reovim_ml_find_offset(buf, lnum, offp, no_ff);
    "goto_byte" fn goto_byte(cnt: i32) = reovim_storage_goto_byte(cnt);
    "inc" fn inc(lp: *mut Position) -> i32 = reovim_ml_increment(lp);
    "incl" fn incl(lp: *mut Position) -> i32 = reovim_ml_increment_skip(lp);
    "dec" fn dec(lp: *mut Position) -> i32 = reovim_ml_decrement(lp);
    "decl" fn decl(lp: *mut Position) -> i32 = reovim_ml_decrement_skip(lp);
}
/// # Safety
/// Retains the C `resolve_symlink` contract (HAVE_READLINK only): `buf` has MAXPATHL bytes.
#[cfg(unix)]
pub use super::discovery::reovim_storage_resolve_symlink as resolve_symlink;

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
        // sizeof(OptVal), offsetof(OptVal, data)
        assert_eq!(size_of::<crate::options::OptionValue>(), 24);
        assert_eq!(offset_of!(crate::options::OptionValue, data), 8);
    }
}

#[cfg(test)]
mod memline_tests {
    use reovim_base::grapheme::cluster_len_slice;

    #[test]
    fn memline_has_no_utf_extern_trampolines() {
        let src = include_str!("../../../../storage/src/memline.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !src.contains("fn utf_head_off("),
            "storage/memline.rs must call crate::value::mbyte::reovim_utf_head_off directly"
        );
        assert!(
            !src.contains("fn utfc_ptr2len("),
            "storage/memline.rs must call crate::grapheme::reovim_utfc_ptr2len directly"
        );
    }

    #[test]
    fn safe_cluster_len_slice_handles_ascii_multibyte_composing_and_invalid() {
        let compose = |_first: i32, second: i32, _state: &mut i32| second != 0x0301;

        assert_eq!(cluster_len_slice::<false>(b"ab", false, compose), 1);
        assert_eq!(cluster_len_slice::<false>(b"", false, compose), 0);

        let multi = "é日😀".as_bytes();
        assert_eq!(cluster_len_slice::<false>(multi, false, compose), 2);
        assert_eq!(cluster_len_slice::<false>(&multi[2..], false, compose), 3);
        assert_eq!(cluster_len_slice::<false>(&multi[5..], false, compose), 4);

        // Composing cluster: 'e' + U+0301 (0x65 0xCC 0x81)
        let cluster = b"e\xcc\x81x";
        assert_eq!(cluster_len_slice::<false>(cluster, false, compose), 3);

        // Invalid lead bytes and lone continuation bytes
        let invalid = b"\xff\x80\xe2x";
        assert_eq!(cluster_len_slice::<false>(invalid, false, compose), 1);
        assert_eq!(cluster_len_slice::<false>(&invalid[1..], false, compose), 1);
        assert_eq!(cluster_len_slice::<false>(&invalid[2..], false, compose), 1);
    }

    #[test]
    fn rs_088_097_130_has_bulk_range_delete_and_append() {
        let src = include_str!("../../../../storage/src/memline.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            src.contains("fn reovim_ml_delete_range(")
                && src.contains("fn reovim_ml_append_bulk_ptrs(")
                && src.contains("fn delete_block_lines_one_by_one("),
            "RS-088/097/130: memline.rs must provide bulk range delete (with null-chunks fallback) and bulk append helpers"
        );
    }

    #[test]
    fn format_ml_error_message_covers_all_diagnostic_codes() {
        use super::format_ml_error_message;

        assert_eq!(
            format_ml_error_message(0, 7).as_deref(),
            Some("E315: ml_get: Invalid lnum: 7")
        );
        assert_eq!(
            format_ml_error_message(2, 0).as_deref(),
            Some("E317: Pointer block id wrong")
        );
        assert_eq!(
            format_ml_error_message(3, 99).as_deref(),
            Some("E322: Line number out of range: 99 past the end")
        );
        assert_eq!(
            format_ml_error_message(4, 3).as_deref(),
            Some("E323: Line count wrong in block 3")
        );
        assert_eq!(
            format_ml_error_message(6, 12).as_deref(),
            Some("E320: Cannot find line 12")
        );
        assert_eq!(
            format_ml_error_message(8, 0).as_deref(),
            Some("E318: Updated too many blocks?")
        );
        assert_eq!(
            format_ml_error_message(10, 0).as_deref(),
            Some("E317: Pointer block id wrong 4")
        );
        assert_eq!(format_ml_error_message(1, 0), None);
        assert_eq!(format_ml_error_message(9, 0), None);
        assert_eq!(format_ml_error_message(99, 0), None);
    }

    #[test]
    fn storage_error_static_messages_cover_all_variants() {
        use super::StorageError;
        assert_eq!(
            StorageError::LostSwapFile.static_message(),
            Some((false, true, c"E301: Oops, lost the swap file!!!"))
        );
        assert_eq!(
            StorageError::RenameFailed.static_message(),
            Some((false, true, c"E302: Could not rename swap file"))
        );
        assert_eq!(
            StorageError::Block0Missing.static_message(),
            Some((true, false, c"E304: ml_upd_block0(): Didn't get block 0??"))
        );
        assert_eq!(
            StorageError::UnableToOpen(core::ptr::null_mut()).static_message(),
            None
        );
        assert_eq!(
            StorageError::CannotPreserve.static_message(),
            Some((false, true, c"E313: Cannot preserve, there is no swap file"))
        );
        assert_eq!(
            StorageError::FilePreserved.static_message(),
            Some((false, false, c"File preserved"))
        );
        assert_eq!(
            StorageError::PreserveFailed.static_message(),
            Some((false, true, c"E314: Preserve failed"))
        );
        assert_eq!(
            StorageError::BlockMissing(0).static_message(),
            Some((true, false, c"E298: Didn't get block nr 0?"))
        );
        assert_eq!(
            StorageError::BlockMissing(1).static_message(),
            Some((true, false, c"E298: Didn't get block nr 1?"))
        );
        assert_eq!(
            StorageError::BlockMissing(2).static_message(),
            Some((true, false, c"E298: Didn't get block nr 2?"))
        );
        assert_eq!(StorageError::BlockMissing(9).static_message(), None);
    }
}
