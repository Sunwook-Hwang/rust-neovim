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
    reovim_ml_allocated, reovim_ml_append_buffer, reovim_ml_append_current, reovim_ml_clear_marked,
    reovim_ml_current_deleted, reovim_ml_decrement, reovim_ml_decrement_skip,
    reovim_ml_delete_buffer, reovim_ml_delete_current, reovim_ml_deleted_len,
    reovim_ml_find_offset, reovim_ml_first_marked, reovim_ml_flush_deleted, reovim_ml_get,
    reovim_ml_get_buf, reovim_ml_get_length, reovim_ml_get_mut, reovim_ml_increment,
    reovim_ml_increment_skip, reovim_ml_length, reovim_ml_mark, reovim_ml_position,
    reovim_ml_position_char, reovim_ml_position_length, reovim_ml_replace, reovim_ml_replace_buf,
    reovim_ml_replace_current, reovim_ml_replace_current_len, report, selection,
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

/// Typed status notice emitted by swapfile selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SelectionNotice {
    DeletingUnused,
    Newline,
    TooManySwapFiles,
}

/// Typed storage/swapfile lifecycle error or status notice (replacing magic integer IDs).
#[derive(Clone, Copy)]
pub(super) enum StorageError<'a> {
    LostSwapFile,
    RenameFailed,
    Block0Missing,
    UnableToOpen(LiveBuffer<'a>),
    CannotPreserve,
    FilePreserved,
    PreserveFailed,
    BlockMissing(u8),
}

impl StorageError<'_> {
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
#[cfg(unix)]
pub(crate) use crate::ffi::libc_ext::strcasecmp;
pub(super) use crate::fileio::retired::{c_modname as modname, c_readfile as readfile};
pub(crate) use crate::fileio::retired::{
    c_vim_deltempdir as vim_deltempdir, c_vim_rename as vim_rename, c_vim_tempname as vim_tempname,
};
use crate::filesystem::operations::os_mkdir_recurse_c as os_mkdir_recurse;
use crate::paths::after_pathsep;
use crate::runtime_rs::uv::error::UvError;
pub(super) use crate::startup::main_retired::getout;
use crate::storage::buffer_retired::{buf_spname, setfname};
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;

use message::reovim_do_dialog as do_dialog;
pub(super) use message::reovim_msg_reset_scroll as msg_reset_scroll;

pub(crate) use crate::environment::home::home_replace_c as home_replace;
pub(crate) use crate::environment::identity::{os_get_hostname, reovim_os_get_pid as os_get_pid};
pub(super) use crate::filesystem::operations::reovim_os_remove as os_remove;
pub(super) use crate::filesystem::reovim_os_isdir as os_isdir;
use crate::filesystem::reovim_os_path_exists as os_path_exists;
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
#[inline]
fn get_trans_bufname(buf: LiveBuffer<'_>) {
    // SAFETY: `LiveBuffer` guarantees a live `buf_T` on the editor main thread.
    unsafe { dn_get_trans_bufname(buf.as_ptr() as _) }
}
#[inline]
fn set_fileformat(format: i32, flags: i32) {
    // SAFETY: Editor option state is initialized on the main thread.
    unsafe { dn_set_fileformat(format as _, flags as _) }
}

use crate::autocmd::retired::has_autocmd;
use crate::options::option_retired::c_set_option_value_give_err as dn_set_option_value_give_err;
use crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input as dn_prompt_for_input;
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;

#[inline]
fn prompt_for_input(
    prompt: &core::ffi::CStr,
    highlight: i32,
    one_key: bool,
    mouse: Option<&mut bool>,
) -> i32 {
    let mouse_ptr = mouse.map_or(ptr::null_mut(), |m| m as *mut bool);
    // SAFETY: `prompt` is a valid NUL-terminated CStr; `mouse_ptr` is either null or a live `&mut bool`.
    unsafe {
        dn_prompt_for_input(
            prompt.as_ptr().cast_mut().cast(),
            highlight,
            one_key,
            mouse_ptr,
        )
    }
}

#[inline]
fn set_option_value_give_err(index: i32, value: OptionValue, flags: i32) {
    // SAFETY: Editor option state is initialized on the main thread; caller constructs valid `OptionValue`.
    unsafe { dn_set_option_value_give_err(index, value, flags) }
}

// The C message functions are thin wrappers over these Rust kernels; call them directly.
use message::{
    reovim_msg_end as msg_end, reovim_msg_home_replace as msg_home_replace,
    reovim_msg_multiline as msg_multiline, reovim_msg_start as msg_start,
    reovim_verb_msg as verb_msg,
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

fn format_ml_missing_line_message(number: i64, fnum: i32, name: &str) -> String {
    format!("E316: ml_get: Cannot find line {number}in buffer {fnum} {name}")
}

fn emit_iemsg_bytes(bytes: &[u8]) {
    let mut buf = [0u8; IOSIZE];
    let text = format_stack_cstr(&mut buf, &[bytes]);
    message::iemsg_cstr(text);
}

pub(crate) unsafe extern "C-unwind" fn ml_error(kind: i32, buf: *mut c_void, number: i64) {
    if let Some(text) = format_ml_error_message(kind, number) {
        emit_iemsg_bytes(text.as_bytes());
        return;
    }
    match kind {
        1 => {
            // SAFETY: Called on the main thread; `buf` is a live `buf_T` and `get_trans_bufname`
            // writes a NUL-terminated path into `NameBuff`.
            let text = unsafe {
                LiveBuffer::from_raw(buf).map(|buf_ref| {
                    get_trans_bufname(buf_ref);
                    crate::paths::native::shorten_dir(NameBuff.get().cast(), 0);
                    let fnum = buf_ref.number();
                    let name = crate::logging::cstr_lossy(NameBuff.get().cast_const().cast());
                    format_ml_missing_line_message(number, fnum, &name)
                })
            };
            if let Some(text) = text {
                emit_iemsg_bytes(text.as_bytes());
            }
        }
        9 => message::set_keep_msg_cstr(reovim_base::errors::NO_LINES_MSG, 0),
        _ => {}
    }
}
pub(crate) unsafe extern "C-unwind" fn ml_open_buffer() -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { open_buffer(false, ptr::null_mut(), 0) }
}

pub(crate) use selection::select_swap as find_swap_name;
fn cstr_to_path(name: &core::ffi::CStr) -> &std::path::Path {
    use std::os::unix::ffi::OsStrExt;
    std::path::Path::new(std::ffi::OsStr::from_bytes(name.to_bytes()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SwapReadError {
    Open,
    Read,
}

#[inline]
pub(super) fn zero_block_from_bytes(bytes: &[u8; core::mem::size_of::<ZeroBlock>()]) -> ZeroBlock {
    use core::mem::offset_of;
    let mut z = super::empty_zero_block();
    z.id.copy_from_slice(&bytes[0..2]);
    z.version.copy_from_slice(&bytes[2..12]);
    z.page_size.copy_from_slice(&bytes[12..16]);
    z.mtime.copy_from_slice(&bytes[16..20]);
    z.inode.copy_from_slice(&bytes[20..24]);
    z.pid.copy_from_slice(&bytes[24..28]);
    z.user.copy_from_slice(&bytes[28..68]);
    z.hostname.copy_from_slice(&bytes[68..108]);
    z.filename.copy_from_slice(&bytes[108..1008]);
    z.magic_long = i64::from_ne_bytes(
        bytes[offset_of!(ZeroBlock, magic_long)..][..8]
            .try_into()
            .unwrap(),
    );
    z.magic_int = i32::from_ne_bytes(
        bytes[offset_of!(ZeroBlock, magic_int)..][..4]
            .try_into()
            .unwrap(),
    );
    z.magic_short = i16::from_ne_bytes(
        bytes[offset_of!(ZeroBlock, magic_short)..][..2]
            .try_into()
            .unwrap(),
    );
    z.magic_char = bytes[offset_of!(ZeroBlock, magic_char)] as i8;
    z
}

pub(super) fn read_zero_block(name: &core::ffi::CStr) -> Result<ZeroBlock, SwapReadError> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(cstr_to_path(name)).map_err(|_| SwapReadError::Open)?;
    let mut bytes = [0u8; core::mem::size_of::<ZeroBlock>()];
    file.read_exact(&mut bytes)
        .map_err(|_| SwapReadError::Read)?;
    Ok(zero_block_from_bytes(&bytes))
}

fn format_stack_cstr<'a>(buf: &'a mut [u8; IOSIZE], parts: &[&[u8]]) -> &'a core::ffi::CStr {
    let mut len = 0;
    let max_len = IOSIZE - 1;
    for &part in parts {
        let avail = max_len.saturating_sub(len);
        if avail == 0 {
            break;
        }
        let take = part.len().min(avail);
        buf[len..len + take].copy_from_slice(&part[..take]);
        len += take;
    }
    buf[len] = 0;
    core::ffi::CStr::from_bytes_until_nul(&buf[..=len]).unwrap_or(c"")
}

fn emsg_with_arg(prefix: &[u8], arg: &core::ffi::CStr, suffix: &[u8]) {
    let mut buf = [0u8; IOSIZE];
    let text = format_stack_cstr(&mut buf, &[prefix, arg.to_bytes(), suffix]);
    message::emsg_cstr(text);
}

fn smsg_with_arg(highlight: i32, prefix: &[u8], arg: &core::ffi::CStr, suffix: &[u8]) {
    let mut buf = [0u8; IOSIZE];
    let text = format_stack_cstr(&mut buf, &[prefix, arg.to_bytes(), suffix]);
    message::msg_cstr(text, highlight);
}

#[inline]
fn msg_outnum_safe(number: i32) {
    let text = number.to_string();
    message::msg_puts_hl_bytes(text.as_bytes(), 0, false);
}

#[inline]
fn with_msg_block(f: impl FnOnce()) {
    // SAFETY: Runs on the editor main thread with initialized message state.
    unsafe { msg_start() };
    f();
    // SAFETY: Pairs with `msg_start` on the editor main thread.
    unsafe { msg_end() };
}

pub(crate) fn storage_stat(name: &core::ffi::CStr) -> Option<FileStat> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(cstr_to_path(name)).ok()?;
    Some(FileStat {
        seconds: meta.mtime(),
        nanos: meta.mtime_nsec(),
        size: meta.len(),
        inode: meta.ino(),
        mode: meta.mode() as i32,
    })
}
#[inline]
fn emit_multiline_bytes(bytes: &[u8]) {
    let mut clear = false;
    // SAFETY: Main-thread message subsystem upholds invariants; `bytes` is live for `msg_multiline`.
    unsafe {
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

#[inline]
fn apply_storage_autocmd(
    event_id: i32,
    fname: Option<&core::ffi::CStr>,
    buffer: Option<LiveBuffer<'_>>,
) {
    let fname_ptr = fname.map_or(ptr::null(), |s| s.as_ptr().cast());
    let (fname_io_ptr, buf_ptr) = match buffer {
        Some(buf_ref) => (buf_ref.read(buf::FNAME).cast_const(), buf_ref.as_ptr()),
        None => (ptr::null(), ptr::null_mut()),
    };
    // SAFETY: `fname_ptr` is null or a valid CStr; `buf_ptr` and `fname_io_ptr` are null or
    // come from a live `buf_T` (`LiveBuffer`) on the main thread.
    unsafe { apply_autocmds(event_id, fname_ptr, fname_io_ptr, false, buf_ptr) };
}

#[inline]
fn with_buffer_display_name<R>(
    buf_ref: LiveBuffer<'_>,
    f: impl FnOnce(&core::ffi::CStr) -> R,
) -> R {
    // SAFETY: `buf_ref` is a live `buf_T` on the main thread; `buf_spname` and `buf::FNAME`
    // yield null or a NUL-terminated buffer/static name valid across this synchronous call.
    let name = unsafe {
        let special = buf_spname(buf_ref.as_ptr());
        let ptr = if special.is_null() {
            buf_ref.read(buf::FNAME).cast_const()
        } else {
            special
        };
        if ptr.is_null() {
            c"[NULL]"
        } else {
            core::ffi::CStr::from_ptr(ptr.cast())
        }
    };
    f(name)
}

pub(super) fn storage_error(error: StorageError<'_>) {
    if let Some((is_iemsg, is_emsg, text)) = error.static_message() {
        if is_iemsg {
            message::iemsg_cstr(text);
        } else if is_emsg {
            message::emsg_cstr(text);
        } else {
            message::msg_cstr(text, 0);
        }
        return;
    }
    if let StorageError::UnableToOpen(buf_ref) = error {
        with_buffer_display_name(buf_ref, |name| {
            emsg_with_arg(
                b"E303: Unable to open swap file for \"",
                name,
                b"\", recovery impossible",
            );
        });
    }
}

pub(super) fn read_link(name: &core::ffi::CStr, out: &mut [u8]) -> (i32, bool) {
    use std::os::unix::ffi::OsStrExt;
    match std::fs::read_link(cstr_to_path(name)) {
        Ok(target) => {
            let bytes = target.as_os_str().as_bytes();
            let len = bytes.len().min(out.len());
            out[..len].copy_from_slice(&bytes[..len]);
            (len as i32, false)
        }
        Err(err) => {
            // EINVAL, ENOENT
            let stop = matches!(err.raw_os_error(), Some(22) | Some(2));
            (-1, stop)
        }
    }
}
pub(super) fn symlink_error(name: &core::ffi::CStr) {
    emsg_with_arg(b"E773: Symlink loop for \"", name, b"\"");
}
pub(super) use crate::paths::native::after_separator;
pub(super) fn swap_event(name: Option<&core::ffi::CStr>) {
    apply_storage_autocmd(EVENT_SWAPEXISTS, name, None);
}
pub(super) fn recovery_start() {
    message::msg_ext_set_kind_cstr(c"list_cmd");
    message::msg_cstr(c"Swap files found:", 0);
    message::msg_puts_hl_bytes(b"\n", 0, false);
}
fn recovery_directory_heading(name: &core::ffi::CStr, unnamed: bool) -> Option<&'static [u8]> {
    (name.to_bytes() == b".").then_some(if unnamed {
        b"   In current directory:\n"
    } else {
        b"   Using specified name:\n"
    })
}
pub(super) fn recovery_directory(name: &core::ffi::CStr, unnamed: bool) {
    if let Some(heading) = recovery_directory_heading(name, unnamed) {
        message::msg_puts_hl_bytes(heading, 0, false);
    } else {
        message::msg_puts_hl_bytes(b"   In directory ", 0, false);
        // SAFETY: `name` is a valid NUL-terminated CStr on the editor main thread.
        unsafe { msg_home_replace(name.as_ptr().cast()) };
        message::msg_puts_hl_bytes(b":\n", 0, false);
    }
}
pub(super) fn recovery_file(count: i32, name: &core::ffi::CStr) {
    let mut message = Vec::with_capacity(IOSIZE);
    report::swap_info(name, &mut message);
    msg_outnum_safe(count);
    message::msg_puts_hl_bytes(b".    ", 0, false);
    message::msg_puts_hl_bytes(
        crate::paths::native::path_tail_slice(name.to_bytes()),
        0,
        false,
    );
    message::msg_putchar_safe(i32::from(b'\n'));
    emit_multiline_bytes(&message);
}
pub(super) fn recovery_none() {
    crate::message::msg_puts_hl_bytes(b"      -- none --\n", 0, false);
}
pub(super) fn expand(source: &core::ffi::CStr, dest: &mut [u8]) {
    // SAFETY: `source` is NUL-terminated and `dest` provides `dest.len()` writable bytes.
    unsafe {
        expand_env(source.as_ptr().cast(), dest.as_mut_ptr(), dest.len() as i32);
    }
}

pub(super) fn report_stat_pair(name: &core::ffi::CStr) -> Option<(i64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(cstr_to_path(name)).ok()?;
    Some((meta.mtime(), u64::from(meta.uid())))
}
pub(super) fn report_username(uid: u64, out: &mut [u8]) -> i32 {
    reovim_base::environment_users::format_uname(uid as u32, out)
}
pub(super) fn attention_error() {
    crate::message::emsg_cstr(c"E325: ATTENTION");
}

pub(super) fn link_exists(name: &core::ffi::CStr) -> bool {
    std::fs::symlink_metadata(cstr_to_path(name)).is_ok()
}
pub(super) fn has_swap_event(name: &core::ffi::CStr, buffer: LiveBuffer<'_>) -> bool {
    // SAFETY: `name` is NUL-terminated and `buffer` is a live `buf_T` on the main thread.
    unsafe {
        has_autocmd(
            EVENT_SWAPEXISTS,
            name.as_ptr().cast_mut().cast(),
            buffer.as_ptr(),
        )
    }
}
pub(super) fn home_name(name: &core::ffi::CStr) -> *mut u8 {
    // SAFETY: `name` is a valid NUL-terminated CStr on the main thread.
    unsafe { home_replace_save(ptr::null_mut(), name.as_ptr().cast()) }
}
pub(super) fn flush_input() {
    // SAFETY: Runs on the editor main thread with initialized input buffers.
    unsafe { flush_buffers(FLUSH_TYPEAHEAD) }
}
pub(super) fn make_directory(name: &core::ffi::CStr) {
    if let Err(err) = std::fs::create_dir_all(cstr_to_path(name)) {
        let mut msg = Vec::with_capacity(name.to_bytes().len() + 96);
        msg.extend_from_slice(b"E303: Unable to create directory \"");
        msg.extend_from_slice(name.to_bytes());
        msg.extend_from_slice(b"\" for swap file, recovery impossible: ");
        msg.extend_from_slice(err.to_string().as_bytes());
        msg.push(0);
        if let Ok(cstr) = core::ffi::CStr::from_bytes_until_nul(&msg) {
            crate::message::emsg_cstr(cstr);
        }
    }
}
pub(super) fn selection_message(notice: SelectionNotice) {
    match notice {
        SelectionNotice::DeletingUnused => {
            // SAFETY: Runs on the editor main thread with initialized message state.
            unsafe {
                verb_msg(
                    c"Found a swap file that is not useful, deleting it"
                        .as_ptr()
                        .cast(),
                );
            }
        }
        SelectionNotice::Newline => message::msg_puts_hl_bytes(b"\n", 0, false),
        SelectionNotice::TooManySwapFiles => {
            message::emsg_cstr(c"E326: Too many swap files found");
        }
    }
}
pub(super) fn swap_dialog(message: &core::ffi::CStr, running: bool) -> i32 {
    let buttons = if running {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Quit\n&Abort"
    } else {
        c"&Open Read-Only\n&Edit anyway\n&Recover\n&Delete it\n&Quit\n&Abort"
    };
    // SAFETY: `message` and `buttons` are valid NUL-terminated C strings on the main thread.
    unsafe {
        do_dialog(
            VIM_WARNING,
            c"VIM - ATTENTION".as_ptr().cast(),
            message.as_ptr().cast(),
            buttons.as_ptr().cast(),
            1,
            ptr::null(),
            0,
        )
    }
}
pub(super) fn swap_multiline(bytes: &[u8]) {
    message::msg_ext_set_kind_cstr(c"wmsg");
    emit_multiline_bytes(bytes);
}

pub(super) use crate::upcalls_l6_ui::ui_has_messages as recovery_external;
pub(super) fn recovery_choose() -> i32 {
    prompt_for_input(
        c"Enter number of swap file to use (0 to quit): ",
        0,
        false,
        None,
    )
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
pub(super) enum RecoveryMessage<'a> {
    NoSwapFileFound(&'a core::ffi::CStr),
    Newline,
    CannotOpen(&'a core::ffi::CStr),
    UnableToReadBlock0(&'a core::ffi::CStr),
    Vim30(&'a core::ffi::CStr),
    NotSwapFile(&'a core::ffi::CStr),
    CannotUseOnComputer {
        name: &'a core::ffi::CStr,
        block: &'a mut ZeroBlock,
    },
    PageSizeTooSmall(&'a core::ffi::CStr),
    UsingSwapFile(&'a core::ffi::CStr),
    OriginalFile(&'a core::ffi::CStr),
    OriginalFileChanged,
    UnableToReadBlock1(&'a core::ffi::CStr),
    PointerBlockCorrupted,
    Block1IdWrong(&'a core::ffi::CStr),
    Interrupted,
    ErrorsDetectedHeader,
    ErrorsDetectedFooter,
    CompletedModified,
    CompletedUnchanged,
    DeleteSwapHint,
    ProcessStillRunning(&'a ZeroBlock),
    TrailingBlankLines,
}

pub(super) fn recovery_kind(kind: RecoveryMsgKind) {
    let label = match kind {
        RecoveryMsgKind::Error => c"emsg",
        RecoveryMsgKind::Warning => c"wmsg",
    };
    crate::message::msg_ext_set_kind_cstr(label);
}
pub(super) use crate::storage::buffer_retired::buf_spname as recovery_special;
pub(super) fn recovery_name(buffer: LiveBuffer<'_>, name: &core::ffi::CStr) -> i32 {
    // SAFETY: `buffer` is a live `buf_T` and `name` is a valid NUL-terminated CStr on the main thread.
    unsafe {
        setfname(
            buffer.as_ptr(),
            name.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            true,
        )
    }
}
pub(super) fn recovery_read(
    name: Option<&core::ffi::CStr>,
    line: i32,
    skip: i32,
    count: i32,
    flags: i32,
) -> i32 {
    let name_ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `name_ptr` is null or a valid NUL-terminated CStr on the main thread.
    unsafe {
        readfile(
            name_ptr,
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
pub(super) fn recovery_format(format: i32) {
    set_fileformat(format, OPT_LOCAL);
}
pub(super) fn recovery_encoding(encoding: &core::ffi::CStr) {
    let value = OptionValue {
        kind: OPT_VAL_STRING,
        data: OptionData {
            string: OptionString {
                data: encoding.as_ptr().cast_mut().cast(),
                size: encoding.count_bytes(),
            },
        },
    };
    set_option_value_give_err(OPT_FILEENCODING, value, OPT_LOCAL);
}
pub(super) fn recovery_redraw() {
    // SAFETY: Runs on the editor main thread with initialized screen state.
    unsafe { redraw_curbuf_later(UPD_NOT_VALID) }
}
pub(super) fn recovery_post(event: RecoveryAutocmd, buffer: LiveBuffer<'_>) {
    let event_id = match event {
        RecoveryAutocmd::BufReadPost => EVENT_BUFREADPOST,
        RecoveryAutocmd::BufWinEnter => EVENT_BUFWINENTER,
    };
    apply_storage_autocmd(event_id, None, Some(buffer));
}

pub(super) fn recovery_message(msg_kind: RecoveryMessage<'_>) {
    let hl_id = HLF_E;
    match msg_kind {
        RecoveryMessage::NoSwapFileFound(name) => {
            emsg_with_arg(b"E305: No swap file found for ", name, b"");
        }
        RecoveryMessage::Newline => message::msg_putchar_safe(i32::from(b'\n')),
        RecoveryMessage::CannotOpen(name) => {
            emsg_with_arg(b"E306: Cannot open ", name, b"");
        }
        RecoveryMessage::UnableToReadBlock0(name) => {
            with_msg_block(|| {
                message::msg_puts_hl_bytes(b"Unable to read block 0 from ", hl_id, true);
                message::msg_outtrans_bytes(name.to_bytes(), hl_id, true);
                message::msg_puts_hl_bytes(
                    b"\nMaybe no changes were made or Nvim did not update the swap file.",
                    hl_id,
                    true,
                );
            });
        }
        RecoveryMessage::Vim30(name) => {
            with_msg_block(|| {
                message::msg_outtrans_bytes(name.to_bytes(), 0, true);
                message::msg_puts_hl_bytes(
                    b" cannot be used with this version of Nvim.\n",
                    0,
                    true,
                );
                message::msg_puts_hl_bytes(b"Use Vim version 3.0.\n", 0, true);
            });
        }
        RecoveryMessage::NotSwapFile(name) => {
            emsg_with_arg(b"E307: ", name, b" does not look like a Nvim swap file");
        }
        RecoveryMessage::CannotUseOnComputer { name, block } => {
            with_msg_block(|| {
                message::msg_outtrans_bytes(name.to_bytes(), hl_id, true);
                message::msg_puts_hl_bytes(b" cannot be used on this computer.\n", hl_id, true);
                message::msg_puts_hl_bytes(b"The file was created on ", hl_id, true);
                block.filename[0] = 0;
                let host_len = block
                    .hostname
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(block.hostname.len());
                message::msg_puts_hl_bytes(&block.hostname[..host_len], hl_id, true);
                message::msg_puts_hl_bytes(b",\nor the file has been damaged.", hl_id, true);
            });
        }
        RecoveryMessage::PageSizeTooSmall(name) => {
            with_msg_block(|| {
                message::msg_outtrans_bytes(name.to_bytes(), hl_id, true);
                message::msg_puts_hl_bytes(
                    b" has been damaged (page size is smaller than minimum value).\n",
                    hl_id,
                    true,
                );
            });
        }
        RecoveryMessage::UsingSwapFile(name) => {
            smsg_with_arg(0, b"Using swap file \"", name, b"\"");
        }
        RecoveryMessage::OriginalFile(name) => {
            message::msg_putchar_safe(i32::from(b'\n'));
            smsg_with_arg(0, b"Original file \"", name, b"\"");
            message::msg_putchar_safe(i32::from(b'\n'));
        }
        RecoveryMessage::OriginalFileChanged => {
            message::emsg_cstr(c"E308: Warning: Original file may have been changed");
        }
        RecoveryMessage::UnableToReadBlock1(name) => {
            emsg_with_arg(b"E309: Unable to read block 1 from ", name, b"");
        }
        RecoveryMessage::PointerBlockCorrupted => {
            message::emsg_cstr(c"E1364: Warning: Pointer block corrupted");
        }
        RecoveryMessage::Block1IdWrong(name) => {
            emsg_with_arg(b"E310: Block 1 ID wrong (", name, b" not a .swp file?)");
        }
        RecoveryMessage::Interrupted => {
            message::emsg_cstr(c"E311: Recovery Interrupted");
        }
        RecoveryMessage::ErrorsDetectedHeader => {
            message::msg_cstr(c">>>>>>>>>>>>>\n", 0);
            message::emsg_cstr(
                c"E312: Errors detected while recovering; look for lines starting with ???",
            );
        }
        RecoveryMessage::ErrorsDetectedFooter => {
            message::msg_putchar_safe(i32::from(b'\n'));
            message::msg_cstr(c"See \":help E312\" for more information.", 0);
            message::msg_cstr(c"\n>>>>>>>>>>>>>", 0);
        }
        RecoveryMessage::CompletedModified => {
            message::msg_cstr(
                c"Recovery completed. You should check if everything is OK.",
                0,
            );
            message::msg_puts_hl_bytes(
                b"\n(You might want to write out this file under another name\n",
                0,
                false,
            );
            message::msg_puts_hl_bytes(
                b"and run diff with the original file to check for changes)",
                0,
                false,
            );
        }
        RecoveryMessage::CompletedUnchanged => {
            message::msg_cstr(
                c"Recovery completed. Buffer contents equals file contents.",
                0,
            );
        }
        RecoveryMessage::DeleteSwapHint => {
            message::msg_puts_hl_bytes(b"\nYou may want to delete the .swp file now.", 0, false);
        }
        RecoveryMessage::ProcessStillRunning(block) => {
            message::msg_puts_hl_bytes(b"\nNote: process STILL RUNNING: ", 0, false);
            let pid = i64::from(u32::from_le_bytes(block.pid)) as i32;
            msg_outnum_safe(pid);
        }
        RecoveryMessage::TrailingBlankLines => message::msg_puts_hl_bytes(b"\n\n", 0, false),
    }
}

/// Defines safe C entry points of the retired memline.c whose Rust kernels are safe.
macro_rules! safe_entry {
    ($($c:literal fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)? = $body:expr;)*) => {$(
        #[unsafe(export_name = $c)]
        pub extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    )*};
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
safe_entry! {
    "ml_open_files" fn ml_open_files() = reovim_storage_all(0, false);
    "check_need_swap" fn check_need_swap(newfile: bool) = reovim_storage_check_swap(newfile);
    "ml_close_all" fn ml_close_all(del_file: bool) = reovim_storage_all(1, del_file);
    "ml_close_notmod" fn ml_close_notmod() = reovim_storage_all(2, true);
    "ml_recover" fn ml_recover(checkext: bool) = reovim_storage_recover(checkext);
    "goto_byte" fn goto_byte(cnt: i32) = reovim_storage_goto_byte(cnt);
}
entry! {
    "ml_open" fn ml_open(buf: *mut c_void) -> i32 = reovim_storage_open(buf);
    "ml_setname" fn ml_setname(buf: *mut c_void) = reovim_storage_set_name(buf);
    "ml_open_file" fn ml_open_file(buf: *mut c_void) = reovim_storage_open_file(buf);
    "ml_close" fn ml_close(buf: *mut c_void, del_file: i32) =
        reovim_storage_close(buf, del_file);
    "ml_timestamp" fn ml_timestamp(buf: *mut c_void) =
        reovim_storage_update_header(buf, 0);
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
    "inc" fn inc(lp: *mut Position) -> i32 = reovim_ml_increment(lp);
    "incl" fn incl(lp: *mut Position) -> i32 = reovim_ml_increment_skip(lp);
    "dec" fn dec(lp: *mut Position) -> i32 = reovim_ml_decrement(lp);
    "decl" fn decl(lp: *mut Position) -> i32 = reovim_ml_decrement_skip(lp);
}
/// # Safety
/// Retains the C `resolve_symlink` contract (HAVE_READLINK only): `buf` has MAXPATHL bytes.
#[cfg(unix)]
pub use super::discovery::reovim_storage_resolve_symlink as resolve_symlink;

/// Borrows line `lnum` of `buf` as a byte slice for the duration of `f`.
///
/// The closure scope ensures the borrowed line cannot outlive a subsequent
/// `ml_get_buf` call that might evict the cached line.
#[inline]
pub fn with_buf_line<R>(
    buf: reovim_base::typed_refs::LiveBuffer<'_>,
    lnum: i32,
    f: impl FnOnce(&[u8]) -> R,
) -> R {
    // SAFETY: `buf` is a live `buf_T` on the main thread; `ml_get_buf` returns a
    // NUL-terminated line buffer valid until the next memline access on `buf`.
    let bytes = unsafe {
        let ptr = ml_get_buf(buf.as_ptr(), lnum);
        core::ffi::CStr::from_ptr(ptr.cast()).to_bytes()
    };
    f(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{offset_of, size_of};

    #[test]
    fn test_native_layouts_match_c() {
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
                && src.contains("fn reovim_ml_append_bulk_lines(")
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

    #[test]
    fn format_stack_cstr_formats_and_truncates_safely() {
        use super::{IOSIZE, format_stack_cstr};

        let mut buf = [0u8; IOSIZE];
        let msg = format_stack_cstr(&mut buf, &[b"E773: Symlink loop for \"", b"/tmp/a", b"\""]);
        assert_eq!(msg.to_bytes(), b"E773: Symlink loop for \"/tmp/a\"");

        let long = [b'x'; IOSIZE + 32];
        let truncated = format_stack_cstr(&mut buf, &[b"prefix:", &long]);
        assert_eq!(truncated.to_bytes().len(), IOSIZE - 1);
        assert!(truncated.to_bytes().starts_with(b"prefix:"));
    }

    #[test]
    fn zero_block_from_bytes_decodes_header_fields_without_unsafe() {
        use super::zero_block_from_bytes;
        use crate::storage::memline::ZeroBlock;
        use core::mem::{offset_of, size_of};

        let mut raw = [0u8; size_of::<ZeroBlock>()];
        raw[0..2].copy_from_slice(b"b0");
        raw[2..12].copy_from_slice(b"VIM 9.0\0\0\0");
        raw[24..28].copy_from_slice(&4242u32.to_le_bytes());
        raw[68..73].copy_from_slice(b"host\0");
        raw[108..116].copy_from_slice(b"/tmp/ab\0");
        raw[offset_of!(ZeroBlock, magic_long)..][..8]
            .copy_from_slice(&0x3031_3233i64.to_ne_bytes());
        raw[offset_of!(ZeroBlock, magic_int)..][..4].copy_from_slice(&0x2021_2223i32.to_ne_bytes());
        raw[offset_of!(ZeroBlock, magic_short)..][..2].copy_from_slice(&0x1213i16.to_ne_bytes());
        raw[offset_of!(ZeroBlock, magic_char)] = 0x55;

        let z = zero_block_from_bytes(&raw);
        assert_eq!(z.id, *b"b0");
        assert_eq!(u32::from_le_bytes(z.pid), 4242);
        assert_eq!(&z.hostname[..5], b"host\0");
        assert_eq!(&z.filename[..8], b"/tmp/ab\0");
        assert_eq!(z.magic_long, 0x3031_3233);
        assert_eq!(z.magic_int, 0x2021_2223);
        assert_eq!(z.magic_short, 0x1213);
        assert_eq!(z.magic_char, 0x55);
    }

    #[test]
    fn format_ml_missing_line_message_formats_buffer_and_path() {
        use super::format_ml_missing_line_message;

        assert_eq!(
            format_ml_missing_line_message(42, 3, "src/main.rs"),
            "E316: ml_get: Cannot find line 42in buffer 3 src/main.rs"
        );
    }

    #[test]
    fn recovery_directory_heading_handles_dot_and_named_paths() {
        use super::recovery_directory_heading;

        assert_eq!(
            recovery_directory_heading(c".", true),
            Some(b"   In current directory:\n".as_slice())
        );
        assert_eq!(
            recovery_directory_heading(c".", false),
            Some(b"   Using specified name:\n".as_slice())
        );
        assert_eq!(recovery_directory_heading(c"/tmp/swap", true), None);
        assert_eq!(recovery_directory_heading(c"/tmp/swap", false), None);
    }
}
