//! Retired `undo.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, host tables, file-scope state and the static C callbacks the tables named
//! live here. Every scalar host field is the value of the original C initializer on
//! the build target (checked by `tests/storage_retired_undo_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{codec::Extmark, save::SaveHost, *};
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_get_buf_arg as get_buf_arg;
use crate::value::Value;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

// Declarations mirror the C prototypes; other modules spell the same symbols with
// u8/i8 pointees or a different unwind marker.
#[cfg(unix)]
use crate::ffi::libc_ext::getuid;
pub(super) use crate::ffi::libc_ext::strftime;
pub(super) use crate::fileio::retired::c_read_eintr as read_eintr;
use crate::runtime_rs::uv::error::UvError;
pub unsafe fn copy_option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    len: usize,
    sep: *const u8,
) -> usize {
    unsafe { crate::options::copy_option_part(option, buf, len, sep.cast_mut()) }
}
pub(super) use crate::value::typval_retired::reovim_value_host;

const MSG: *const crate::message::Host =
    &raw const crate::decoration_provider::reovim_message_core_host;
unsafe fn emsg(text: *const u8) -> bool {
    unsafe { crate::message::reovim_emsg(text, MSG) }
}
unsafe fn iemsg(text: *const u8) {
    unsafe { crate::message::reovim_iemsg(text, MSG) }
}
unsafe fn internal_error(place: *const u8) {
    unsafe { crate::message::reovim_internal_error(place, MSG) }
}
pub(super) unsafe fn messaging() -> bool {
    unsafe { crate::message::reovim_messaging(MSG) }
}
unsafe fn msg(text: *const u8, highlight: i32) -> bool {
    unsafe { crate::message::reovim_msg(text, highlight, MSG) }
}
pub(super) unsafe fn msg_end() -> bool {
    unsafe { crate::message::reovim_msg_end(MSG) }
}
pub unsafe fn msg_ext_set_kind(kind: *const u8) {
    unsafe { crate::message::reovim_msg_ext_set_kind(kind, MSG) }
}
pub(super) unsafe fn msg_putchar(c: i32) {
    unsafe { crate::message::reovim_msg_putchar(c, MSG) }
}
pub unsafe fn msg_puts(text: *const u8) {
    unsafe { crate::message::reovim_msg_puts(text, MSG) }
}
unsafe fn msg_puts_hl(text: *const u8, highlight: i32, history: bool) {
    unsafe { crate::message::reovim_msg_puts_hl(text, highlight, history, MSG) }
}
pub unsafe fn msg_start() {
    unsafe { crate::message::reovim_msg_start(MSG) }
}
unsafe fn verb_msg(text: *const u8) -> i32 {
    unsafe { crate::message::reovim_verb_msg(text, MSG) }
}
unsafe fn give_warning(text: *const u8, highlight: bool, history: bool) {
    unsafe { crate::message::reovim_give_warning(text, highlight, history, MSG) }
}
pub(super) unsafe fn verbose_enter() {
    unsafe { crate::message::reovim_verbose_enter(MSG) }
}
pub(super) unsafe fn verbose_leave() {
    unsafe { crate::message::reovim_verbose_leave(MSG) }
}

use crate::allocation::xfree;
pub(super) use crate::autocmd::retired::{block_autocmds, unblock_autocmds};
use crate::filesystem::attributes::{
    reovim_os_free_acl as os_free_acl, reovim_os_get_acl as os_get_acl,
    reovim_os_set_acl as os_set_acl,
};
#[cfg(unix)]
use crate::filesystem::operations::reovim_os_fchown as os_fchown;
pub(super) use crate::filesystem::operations::{
    os_fsync, os_mkdir_recurse_c as os_mkdir_recurse, reovim_os_setperm as os_setperm,
};
#[cfg(unix)]
use crate::filesystem::reovim_os_fileinfo as os_fileinfo;
pub(super) use crate::filesystem::reovim_os_getperm as os_getperm;
pub(super) use crate::os_time::{entry_os_localtime_r as os_localtime_r, entry_os_time as os_time};
pub(super) use crate::paths::retired::entry_full_name_save as FullName_save;
pub(super) use crate::storage::change::retired::{change_warning, changed};
#[cfg(unix)]
use crate::storage::memline::native::resolve_symlink;
pub(super) use crate::upcalls_features::reovim_upcall_feat_fold_open_cursor as foldOpenCursor;
use crate::upcalls_l4_display::reovim_upcall_l4d_em_apply_undo as extmark_apply_undo;
use crate::value::typval_retired::entry_tv_get_string as tv_get_string;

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

/// `NO_LOCAL_UNDOLEVEL` (option_vars.h).
/// `HLF_T` (highlight_defs.h).
const HLF_T: i32 = 23;
/// `IOSIZE` (globals.h).
pub const IOSIZE: usize = 1025;
#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
pub(super) const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o100000;
#[cfg(all(
    target_os = "linux",
    not(any(target_arch = "aarch64", target_arch = "arm"))
))]
pub(super) const WRITE_FLAGS: i32 = 0o100 | 0o1 | 0o200 | 0o400000;
#[cfg(windows)]
pub(super) const WRITE_FLAGS: i32 = 0x100 | 0x1 | 0x400;

// `buf_T` field offsets of the original initializers.
pub const B_OP_START: usize = 7704;
pub const B_OP_END: usize = 7728;
pub(super) const B_U_SEQ_LAST: usize = 7784;
pub(super) const B_U_SEQ_CUR: usize = 7792;
pub(super) const B_U_TIME_CUR: usize = 7800;

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// Static C callbacks of the retired file, ported. `reovim_undo_native_callbacks` lists
// them so the retirement test can compare the host fields against them.

pub(crate) unsafe extern "C-unwind" fn reovim_undo_native_error(id: i32) {
    unsafe {
        match id {
            0 => {
                emsg((&raw const crate::startup::globals_retired::e_modifiable).cast());
            }
            1 => {
                emsg((&raw const crate::startup::globals_retired::e_sandbox).cast());
            }
            2 => {
                emsg((&raw const crate::startup::globals_retired::e_textlock).cast());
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
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_corruption(
    tag: *const u8,
    name: *const u8,
) {
    unsafe { file::reovim_undo_corruption(tag, name) }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_check(_may_be_null: bool) {}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_replay_message(kind: i32) {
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
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_extmark(
    object: *const Extmark,
    undo: bool,
) {
    unsafe { extmark_apply_undo(*object.cast(), undo) }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_apply_error() {
    unsafe { iemsg(s(c"E438: u_undo: line numbers wrong")) }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_time_error(step: i32, internal: bool) {
    unsafe {
        if internal {
            internal_error(c"undo_time()".as_ptr().cast());
        } else {
            let text = format!("E830: Undo number {} not found", i64::from(step));
            crate::message::semsg_bytes(text.as_bytes());
        }
    }
}
pub(super) unsafe extern "C" fn reovim_undo_native_calendar(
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
pub(super) unsafe extern "C" fn reovim_undo_native_seconds(
    out: *mut u8,
    capacity: usize,
    seconds: i64,
) {
    let text = if seconds as u32 == 1 {
        format!("{seconds} second ago")
    } else {
        format!("{seconds} seconds ago")
    };
    unsafe {
        crate::message::copy_bytes_to_buf(out, capacity, text.as_bytes());
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_summary(
    kind: i32,
    count: i64,
    undo: bool,
    sequence: i32,
    stamp: *const u8,
) {
    const MESSAGES: [&str; 6] = [
        "more line",
        "more lines",
        "line less",
        "fewer lines",
        "change",
        "changes",
    ];
    unsafe {
        let dir = if undo { "before" } else { "after" };
        let stamp_str = crate::logging::cstr_lossy(stamp);
        let text = format!(
            "{count} {}; {dir} #{}  {stamp_str}",
            MESSAGES[kind as usize],
            i64::from(sequence),
        );
        crate::message::smsg_keep_bytes(0, text.as_bytes());
    }
}
pub(super) unsafe extern "C" fn reovim_undo_native_leaf_prefix(
    out: *mut u8,
    capacity: usize,
    sequence: i32,
    changes: i32,
) {
    let text = format!("{sequence:6} {changes:7}  ");
    unsafe {
        crate::message::copy_bytes_to_buf(out, capacity, text.as_bytes());
    }
}
pub(super) unsafe extern "C" fn reovim_undo_native_leaf_saved(
    out: *mut u8,
    capacity: usize,
    saved: i32,
) {
    let text = format!("  {saved:3}");
    unsafe {
        crate::message::append_bytes_to_buf(out, capacity, text.as_bytes());
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_list_message(header: bool) {
    unsafe {
        if header {
            msg_puts_hl(s(c"number changes  when               saved"), HLF_T, false);
        } else {
            msg(s(c"Nothing to undo"), 0);
        }
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_make_directory(
    directory: *const u8,
) -> bool {
    unsafe {
        let mut failed: *mut u8 = ptr::null_mut();
        let ret = os_mkdir_recurse(directory, 0o755, &mut failed, ptr::null_mut());
        if ret != 0 {
            crate::message::semsg_fmt(
                c"E5003: Unable to create directory \"%s\" for undo file: %s"
                    .as_ptr()
                    .cast(),
                &[
                    crate::message::FormatArg::Str(failed),
                    crate::message::FormatArg::Str(UvError(ret).message_ptr()),
                ],
            );
            xfree(failed.cast());
            return false;
        }
        true
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_metadata_string(
    value: *mut Value,
) -> *const u8 {
    unsafe { tv_get_string(value) }
}
pub(super) unsafe extern "C" fn reovim_undo_native_resolve(name: *const u8, out: *mut u8) -> i32 {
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
pub(super) unsafe extern "C" fn reovim_undo_native_descriptor_read(
    fd: i32,
    out: *mut u8,
    length: usize,
) -> isize {
    unsafe { read_eintr(fd, out.cast(), length) }
}
pub(super) unsafe extern "C" fn reovim_undo_native_file_group(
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
            && os_fileinfo(original, old_info.as_mut_ptr().cast())
            && os_fileinfo(filename, new_info.as_mut_ptr().cast())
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
pub(super) unsafe extern "C" fn reovim_undo_native_file_acl(
    original: *const u8,
    filename: *const u8,
) {
    let acl = os_get_acl(original);
    os_set_acl(filename, acl);
    os_free_acl(acl);
}
pub(super) unsafe extern "C" fn reovim_undo_native_owner_matches(
    original: *const u8,
    filename: *const u8,
) -> bool {
    #[cfg(unix)]
    unsafe {
        let mut original_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        let mut undo_info = core::mem::MaybeUninit::<FileInfo>::uninit();
        !(os_fileinfo(original, original_info.as_mut_ptr().cast())
            && os_fileinfo(filename, undo_info.as_mut_ptr().cast())
            && original_info.assume_init_ref().uid != undo_info.assume_init_ref().uid
            && undo_info.assume_init_ref().uid != u64::from(getuid()))
    }
    #[cfg(not(unix))]
    {
        let _ = (original, filename);
        true
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_file_message(
    kind: i32,
    name: *const u8,
    tag: *const u8,
    count: i64,
    heads: i64,
) {
    unsafe {
        use crate::message::{FormatArg, semsg_bytes, semsg_fmt, smsg_bytes, smsg_fmt};
        match kind {
            0 => {
                smsg_bytes(0, b"Cannot write undo file in any directory in 'undodir'");
            }
            1 => {
                smsg_fmt(
                    0,
                    c"Will not overwrite with undo file, cannot read: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                );
            }
            2 => {
                smsg_fmt(
                    0,
                    c"Will not overwrite, this is not an undo file: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                );
            }
            3 => {
                verb_msg(s(c"Skipping undo file write, nothing to undo"));
            }
            4 => {
                semsg_fmt(
                    c"E828: Cannot open undo file for writing: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                );
            }
            5 => {
                smsg_fmt(
                    0,
                    c"Writing undo file: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            6 => {
                semsg_fmt(
                    c"E829: Write error in undo file: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            7 => {
                smsg_fmt(
                    0,
                    c"Not reading undo file, owner differs: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            8 => {
                smsg_fmt(
                    0,
                    c"Reading undo file: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            9 => {
                semsg_fmt(
                    c"E822: Cannot open undo file for reading: %s"
                        .as_ptr()
                        .cast(),
                    &[FormatArg::Str(name)],
                );
            }
            10 => {
                semsg_fmt(
                    c"E823: Not an undo file: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            11 => {
                semsg_fmt(
                    c"E824: Incompatible undo file: %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            12 => give_warning(
                s(c"File contents changed, cannot use undo info"),
                true,
                true,
            ),
            13 => {
                smsg_fmt(
                    0,
                    c"Finished reading undo file %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            14 => {
                semsg_fmt(
                    c"E825: Corrupted undo file (%s): %s".as_ptr().cast(),
                    &[FormatArg::Str(tag), FormatArg::Str(name)],
                );
            }
            15 => {
                let first = format!("Written {count} headers, ...");
                let second = format!("... but numhead is {heads}");
                semsg_bytes(first.as_bytes());
                semsg_bytes(second.as_bytes());
            }
            16 => {
                let text = format!("uhp_table entry {count} not used, leaking memory");
                semsg_bytes(text.as_bytes());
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

pub static reovim_storage_undo_host: UndoHost = UndoHost(0);

pub static reovim_storage_undo_save_host: SaveHost = SaveHost(0);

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
    metadata::file_name(name,reading));
entry!("u_write_undo",entry_u_write_undo,(name:*const u8,force:bool,b:*mut c_void,hash:*mut u8)->(),
    file::reovim_undo_write_file(name,force,b,hash));
entry!("u_read_undo",entry_u_read_undo,(name:*mut u8,hash:*const u8,original:*const u8)->(),
    file::reovim_undo_read_file(name,hash,original));
entry!("u_undo",entry_u_undo,(count:i32)->(),replay::undo_command(count,false));
entry!("u_redo",entry_u_redo,(count:i32)->(),replay::undo_command(count,true));
entry!("u_undo_and_forget",entry_u_undo_and_forget,(count:i32,event:bool)->bool,
    replay::undo_forget(count,event));
entry!("undo_time",entry_undo_time,(step:i32,sec:bool,file:bool,absolute:bool)->(),
    time::undo_time(step,sec,file,absolute));
entry!("undo_fmt_time",entry_undo_fmt_time,(out:*mut u8,capacity:usize,stamp:i64)->(),
    report::format_time(out,capacity,stamp));
entry!("u_sync",entry_u_sync,(force:bool)->(),reovim_undo_sync(force,UNDO));
entry!("ex_undolist",entry_ex_undolist,(_eap:*mut c_void)->(),report::undo_list());
entry!("ex_undojoin",entry_ex_undojoin,(_eap:*mut c_void)->(),replay::undo_join());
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
    metadata::file_result(args,result));
entry!("f_undotree",entry_f_undotree,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::tree_result(args,result));
entry!("u_force_get_undo_header",entry_u_force_get_undo_header,(b:*mut c_void)->*mut Header,reovim_undo_force_header(b,UNDO));

mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l2_undo_global_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_global_ptr(which: i32) -> *mut c_void {
        use crate::startup::globals_retired as g;
        match which {
            0 => (&raw mut g::p_ul).cast(),
            1 => (&raw mut g::no_u_sync).cast(),
            2 => (&raw mut g::sandbox).cast(),
            3 => (&raw mut g::textlock).cast(),
            4 => (&raw mut g::p_verbose).cast(),
            5 => (&raw mut g::p_udir).cast(),
            6 => (&raw mut g::p_fs).cast(),
            7 => (&raw mut g::p_cpo).cast(),
            8 => (&raw mut g::KeyTyped).cast(),
            9 => (&raw mut g::IObuff).cast(),
            10 => (&raw mut g::global_busy).cast(),
            11 => (&raw mut g::fdo_flags).cast(),
            12 => (&raw mut g::VIsual_active).cast(),
            _ => (&raw mut g::VIsual).cast(),
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_curwin_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_curwin_ptr() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::curwin).cast()
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_firstwin_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_firstwin_ptr() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstwin).cast()
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_firstbuf_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_firstbuf_ptr() -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::firstbuf).cast()
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_buffer_empty")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_buffer_empty(buf: *mut c_void) -> bool {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::buffer::reovim_buffer_empty(
                buf,
                &raw const crate::storage::buffer_retired::reovim_storage_buffer_host,
            )
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_buffer_type")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_buffer_type(
        buf: *mut c_void,
        kind: i32,
    ) -> bool {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::buffer::reovim_buffer_type(
                buf,
                kind,
                &raw const crate::storage::buffer_retired::reovim_storage_buffer_host,
            )
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_bt_dontwrite")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_bt_dontwrite(buf: *mut c_void) -> bool {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::value::window::reovim_bt_dontwrite(
                buf,
                &raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST,
            )
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_change_format_differs")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_change_format_differs(
        buf: *mut c_void,
        check_empty: bool,
    ) -> bool {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::change::reovim_change_format_differs(
                buf,
                check_empty,
                &raw const crate::storage::change::retired::reovim_storage_change_host,
            )
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_change_unchanged")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_change_unchanged(
        buf: *mut c_void,
        ff: bool,
        empty: bool,
    ) {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::change::reovim_change_unchanged(
                buf,
                ff,
                empty,
                &raw const crate::storage::change::retired::reovim_storage_change_host,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_change_bytes")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_change_bytes(lnum: i32, col: i32) {
        // SAFETY: Delegates to `change::views::reovim_change_bytes`.
        unsafe {
            let c = &crate::storage::change::retired::reovim_storage_change_host;
            crate::storage::change::views::reovim_change_bytes(lnum, col, c.views());
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_change_lines")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_change_lines(
        buf: *mut c_void,
        l1: i32,
        col: i32,
        l2: i32,
        xtra: i32,
        ext: bool,
    ) {
        // SAFETY: Delegates to `change::views::reovim_change_lines`.
        unsafe {
            let c = &crate::storage::change::retired::reovim_storage_change_host;
            crate::storage::change::views::reovim_change_lines(
                buf,
                l1,
                col,
                l2,
                xtra,
                ext,
                c.views(),
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_change_warning")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_change_warning(
        buf: *mut c_void,
        col: i32,
    ) {
        // SAFETY: Delegates to `change_warning`.
        unsafe { change_warning(buf, col) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_changed")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_changed(buf: *mut c_void) {
        // SAFETY: Delegates to `changed`.
        unsafe { changed(buf) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_update_tick")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_update_tick(buf: *mut c_void) {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::updates::reovim_update_tick(
                buf,
                &raw const crate::storage::updates::reovim_storage_update_host,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_update_unload")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_update_unload(
        buf: *mut c_void,
        reload: bool,
    ) {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::updates::reovim_update_unload(
                buf,
                reload,
                &raw const crate::storage::updates::reovim_storage_update_host,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_extmark_splice_cols")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_extmark_splice_cols(
        buf: *mut c_void,
        start_row: i32,
        start_col: i32,
        old_col: i32,
        new_col: i32,
        undo: i32,
    ) {
        // SAFETY: Caller passes valid buffer pointer and coordinates.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols(
                buf, start_row, start_col, old_col, new_col, undo,
            );
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_virtual_active")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_virtual_active(wp: *mut c_void) -> bool {
        // SAFETY: Caller passes valid window pointer.
        unsafe { crate::value::window::eval_retired::reovim_window_virtual_active(wp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_setpcmark")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_setpcmark() {
        // SAFETY: Delegates to `setpcmark`.
        unsafe { crate::storage::memline::native::setpcmark() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_concat_fnames")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_concat_fnames(
        f1: *const u8,
        f2: *const u8,
        sep: bool,
    ) -> *mut u8 {
        // SAFETY: Caller passes valid NUL-terminated path strings.
        unsafe { crate::storage::memline::native::concat_fnames(f1, f2, sep) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_vim_ispathsep")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_vim_ispathsep(c: i32) -> bool {
        // SAFETY: Delegates to `vim_ispathsep`.
        unsafe { crate::storage::memline::native::vim_ispathsep(c) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_block_autocmds")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_block_autocmds() {
        // SAFETY: Delegates to `block_autocmds`.
        unsafe { block_autocmds() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_unblock_autocmds")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_unblock_autocmds() {
        // SAFETY: Delegates to `unblock_autocmds`.
        unsafe { unblock_autocmds() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_fold_open_cursor")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_fold_open_cursor() {
        // SAFETY: Delegates to `foldOpenCursor`.
        unsafe { foldOpenCursor() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_getperm")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_os_getperm(name: *const u8) -> i32 {
        // SAFETY: Caller passes valid NUL-terminated path.
        unsafe { os_getperm(name) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_setperm")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_os_setperm(
        name: *const u8,
        perm: i32,
    ) -> i32 {
        // SAFETY: Caller passes valid NUL-terminated path.
        unsafe { os_setperm(name, perm) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_fsync")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_os_fsync(fd: i32) -> i32 {
        // SAFETY: Caller passes valid open fd.
        unsafe { os_fsync(fd) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_time")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_os_time() -> u64 {
        // SAFETY: Delegates to `os_time`.
        unsafe { os_time() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_localtime_r")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_os_localtime_r(
        t: *const i64,
        tm: *mut c_void,
    ) -> *mut c_void {
        // SAFETY: Caller passes valid time_t and tm pointers.
        unsafe { os_localtime_r(t, tm.cast()).cast() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_messaging")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_messaging() -> bool {
        // SAFETY: Delegates to `messaging`.
        unsafe { messaging() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_start")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_start() {
        // SAFETY: Delegates to `msg_start`.
        unsafe { msg_start() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_end")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_end() -> bool {
        // SAFETY: Delegates to `msg_end`.
        unsafe { msg_end() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_ext_set_kind")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_ext_set_kind(kind: *const u8) {
        // SAFETY: Caller passes valid NUL-terminated kind string.
        unsafe { msg_ext_set_kind(kind) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_putchar")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_putchar(c: i32) {
        // SAFETY: Delegates to `msg_putchar`.
        unsafe { msg_putchar(c) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_puts")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_puts(text: *const u8) {
        // SAFETY: Caller passes valid NUL-terminated text.
        unsafe { msg_puts(text) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_verbose_enter")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_verbose_enter() {
        // SAFETY: Delegates to `verbose_enter`.
        unsafe { verbose_enter() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_verbose_leave")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_verbose_leave() {
        // SAFETY: Delegates to `verbose_leave`.
        unsafe { verbose_leave() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_error")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_error(id: i32) {
        // SAFETY: Delegates to `reovim_undo_native_error`.
        unsafe { reovim_undo_native_error(id) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_corruption")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_corruption(
        tag: *const u8,
        name: *const u8,
    ) {
        // SAFETY: Caller passes valid NUL-terminated strings.
        unsafe { reovim_undo_native_corruption(tag, name) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_replay_message")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_replay_message(kind: i32) {
        // SAFETY: Delegates to `reovim_undo_native_replay_message`.
        unsafe { reovim_undo_native_replay_message(kind) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_extmark")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_extmark(
        object: *const c_void,
        undo: bool,
    ) {
        // SAFETY: Caller passes valid extmark pointer.
        unsafe { reovim_undo_native_extmark(object.cast(), undo) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_apply_error")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_apply_error() {
        // SAFETY: Delegates to `reovim_undo_native_apply_error`.
        unsafe { reovim_undo_native_apply_error() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_time_error")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_time_error(
        step: i32,
        internal: bool,
    ) {
        // SAFETY: Delegates to `reovim_undo_native_time_error`.
        unsafe { reovim_undo_native_time_error(step, internal) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_calendar")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_calendar(
        out: *mut u8,
        capacity: usize,
        stamp: i64,
        format: *const u8,
    ) -> usize {
        // SAFETY: Caller passes valid output buffer and format string.
        unsafe { reovim_undo_native_calendar(out, capacity, stamp, format) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_seconds")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_seconds(
        out: *mut u8,
        capacity: usize,
        seconds: i64,
    ) {
        // SAFETY: Caller passes valid output buffer.
        unsafe { reovim_undo_native_seconds(out, capacity, seconds) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_summary")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_summary(
        kind: i32,
        count: i64,
        undo: bool,
        sequence: i32,
        stamp: *const u8,
    ) {
        // SAFETY: Caller passes valid stamp string.
        unsafe { reovim_undo_native_summary(kind, count, undo, sequence, stamp) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_leaf_prefix")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_leaf_prefix(
        out: *mut u8,
        capacity: usize,
        sequence: i32,
        changes: i32,
    ) {
        // SAFETY: Caller passes valid output buffer.
        unsafe { reovim_undo_native_leaf_prefix(out, capacity, sequence, changes) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_leaf_saved")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_leaf_saved(
        out: *mut u8,
        capacity: usize,
        saved: i32,
    ) {
        // SAFETY: Caller passes valid output buffer.
        unsafe { reovim_undo_native_leaf_saved(out, capacity, saved) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_list_message")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_list_message(header: bool) {
        // SAFETY: Delegates to `reovim_undo_native_list_message`.
        unsafe { reovim_undo_native_list_message(header) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_make_directory")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_make_directory(
        directory: *const u8,
    ) -> bool {
        // SAFETY: Caller passes valid NUL-terminated directory path.
        unsafe { reovim_undo_native_make_directory(directory) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_metadata_string")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_metadata_string(
        value: *mut c_void,
    ) -> *const u8 {
        // SAFETY: Caller passes valid `Value` pointer.
        unsafe { reovim_undo_native_metadata_string(value.cast()) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_resolve")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_resolve(
        name: *const u8,
        out: *mut u8,
    ) -> i32 {
        // SAFETY: Caller passes valid path and output buffer.
        unsafe { reovim_undo_native_resolve(name, out) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_descriptor_read")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_descriptor_read(
        fd: i32,
        out: *mut u8,
        length: usize,
    ) -> isize {
        // SAFETY: Caller passes valid fd and output buffer.
        unsafe { reovim_undo_native_descriptor_read(fd, out, length) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_group")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_group(
        original: *const u8,
        filename: *const u8,
        fd: i32,
        perm: i32,
    ) {
        // SAFETY: Caller passes valid paths and fd.
        unsafe { reovim_undo_native_file_group(original, filename, fd, perm) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_acl")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_acl(
        original: *const u8,
        filename: *const u8,
    ) {
        // SAFETY: Caller passes valid paths.
        unsafe { reovim_undo_native_file_acl(original, filename) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_owner_matches")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_owner_matches(
        original: *const u8,
        filename: *const u8,
    ) -> bool {
        // SAFETY: Caller passes valid paths.
        unsafe { reovim_undo_native_owner_matches(original, filename) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_message")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_message(
        kind: i32,
        name: *const u8,
        tag: *const u8,
        count: i64,
        heads: i64,
    ) {
        // SAFETY: Caller passes valid strings.
        unsafe { reovim_undo_native_file_message(kind, name, tag, count, heads) }
    }
}
