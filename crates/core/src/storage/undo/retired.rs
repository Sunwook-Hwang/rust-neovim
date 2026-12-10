//! Retired `undo.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, host tables, file-scope state and the static C callbacks the tables named
//! live here. Every scalar host field is the value of the original C initializer on
//! the build target (checked by `tests/storage_retired_undo_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{codec::Extmark, *};
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_get_buf_arg as get_buf_arg;
use crate::value::Value;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

// Declarations mirror the C prototypes; other modules spell the same symbols with
// u8/i8 pointees or a different unwind marker.
pub(super) use crate::ffi::libc_ext::strftime;
pub(super) use crate::fileio::retired::c_read_eintr as read_eintr;
use crate::message::{
    reovim_give_warning as give_warning, reovim_internal_error as internal_error,
    reovim_verb_msg as verb_msg,
};
pub(super) use crate::message::{reovim_messaging as messaging, reovim_msg_end as msg_end};
pub use crate::message::{
    reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_puts as msg_puts,
    reovim_msg_start as msg_start,
};
use crate::runtime_rs::uv::error::UvError;

use crate::allocation::xfree;
use crate::filesystem::attributes::{
    reovim_os_free_acl as os_free_acl, reovim_os_get_acl as os_get_acl,
    reovim_os_set_acl as os_set_acl,
};
pub(super) use crate::filesystem::operations::{
    os_mkdir_recurse_c as os_mkdir_recurse, reovim_os_setperm as os_setperm,
};
pub(super) use crate::filesystem::reovim_os_getperm as os_getperm;
pub(super) use crate::os_time::entry_os_localtime_r as os_localtime_r;
pub(super) use crate::paths::retired::entry_full_name_save as FullName_save;
#[cfg(unix)]
use crate::storage::memline::native::resolve_symlink;
use crate::upcalls_l4_display::reovim_upcall_l4d_em_apply_undo as extmark_apply_undo;

/// File ownership metadata read via `std::fs::metadata`.
#[cfg(unix)]
struct FileOwner {
    uid: u64,
    gid: u64,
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
pub const B_OP_START: usize = reovim_base::typed_refs::buf::OP_START.offset();
pub const B_OP_END: usize = reovim_base::typed_refs::buf::OP_END.offset();

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

#[inline]
fn undo_summary_label(kind: i32) -> Option<&'static str> {
    const MESSAGES: [&str; 6] = [
        "more line",
        "more lines",
        "line less",
        "fewer lines",
        "change",
        "changes",
    ];
    usize::try_from(kind)
        .ok()
        .and_then(|idx| MESSAGES.get(idx).copied())
}

fn format_undo_time_error(step: i32, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(
        buf,
        format_args!("E830: Undo number {} not found", i64::from(step)),
    )
}

fn format_undo_seconds(seconds: i64, buf: &mut [u8; 64]) -> usize {
    if seconds as u32 == 1 {
        crate::message::format_into_stack_buf(buf, format_args!("{seconds} second ago"))
    } else {
        crate::message::format_into_stack_buf(buf, format_args!("{seconds} seconds ago"))
    }
}

fn format_undo_leaf_prefix(sequence: i32, changes: i32, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("{sequence:6} {changes:7}  "))
}

fn format_undo_leaf_saved(saved: i32, buf: &mut [u8; 32]) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("  {saved:3}"))
}

#[cfg(unix)]
fn stat_file_info(path: Option<&core::ffi::CStr>) -> Option<FileOwner> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(path?.to_bytes()));
    let meta = std::fs::metadata(path).ok()?;
    Some(FileOwner {
        uid: u64::from(meta.uid()),
        gid: u64::from(meta.gid()),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum UndoFileMessage {
    CannotWriteInUndodir = 0,
    CannotReadExisting = 1,
    NotAnUndoFile = 2,
    SkippingEmptyWrite = 3,
    CannotOpenForWrite = 4,
    WritingFile = 5,
    WriteError = 6,
    OwnerDiffers = 7,
    ReadingFile = 8,
    CannotOpenForRead = 9,
    ReadNotUndoFile = 10,
    IncompatibleFile = 11,
    ContentsChanged = 12,
    FinishedReading = 13,
    CorruptedFile = 14,
    HeaderCountMismatch = 15,
    UnusedTableEntry = 16,
}

impl UndoFileMessage {
    const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::CannotWriteInUndodir),
            1 => Some(Self::CannotReadExisting),
            2 => Some(Self::NotAnUndoFile),
            3 => Some(Self::SkippingEmptyWrite),
            4 => Some(Self::CannotOpenForWrite),
            5 => Some(Self::WritingFile),
            6 => Some(Self::WriteError),
            7 => Some(Self::OwnerDiffers),
            8 => Some(Self::ReadingFile),
            9 => Some(Self::CannotOpenForRead),
            10 => Some(Self::ReadNotUndoFile),
            11 => Some(Self::IncompatibleFile),
            12 => Some(Self::ContentsChanged),
            13 => Some(Self::FinishedReading),
            14 => Some(Self::CorruptedFile),
            15 => Some(Self::HeaderCountMismatch),
            16 => Some(Self::UnusedTableEntry),
            _ => None,
        }
    }
}

fn format_undo_headers_written(count: i64, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("Written {count} headers, ..."))
}

fn format_undo_headers_numhead(heads: i64, buf: &mut [u8; 64]) -> usize {
    crate::message::format_into_stack_buf(buf, format_args!("... but numhead is {heads}"))
}

fn format_undo_table_leak(count: i64, buf: &mut [u8; 96]) -> usize {
    crate::message::format_into_stack_buf(
        buf,
        format_args!("uhp_table entry {count} not used, leaking memory"),
    )
}

#[cfg(any(unix, test))]
#[inline]
fn fallback_group_perm(perm: i32) -> i32 {
    (perm & 0o707) | ((perm & 0o7) << 3)
}

#[cfg(any(unix, test))]
#[inline]
fn undo_owner_matches_uids(original_uid: u64, undo_uid: u64, current_uid: u64) -> bool {
    !(original_uid != undo_uid && undo_uid != current_uid)
}

fn format_undo_summary(
    kind: i32,
    count: i64,
    undo: bool,
    sequence: i32,
    stamp: Option<&CStr>,
) -> Option<String> {
    let label = undo_summary_label(kind)?;
    let dir = if undo { "before" } else { "after" };
    let stamp_str = stamp.map(|s| s.to_string_lossy()).unwrap_or_default();
    Some(format!(
        "{count} {label}; {dir} #{}  {stamp_str}",
        i64::from(sequence),
    ))
}

fn format_cstr_parts<'a>(buf: &'a mut [u8; IOSIZE], parts: &[&[u8]]) -> &'a CStr {
    buf[0] = 0;
    for part in parts {
        crate::message::append_fixed_message(buf, part);
    }
    CStr::from_bytes_until_nul(buf).unwrap_or(c"")
}

#[inline]
fn cstr_bytes_or_null(value: Option<&CStr>) -> &[u8] {
    value.map_or(b"[NULL]".as_slice(), CStr::to_bytes)
}

#[cfg(unix)]
fn apply_undo_file_group(original: Option<&CStr>, filename: Option<&CStr>, fd: i32, perm: i32) {
    if let (Some(old_info), Some(new_info)) = (stat_file_info(original), stat_file_info(filename))
        && old_info.gid != new_info.gid
        && crate::runtime_rs::uv::fs::fchown(fd, u32::MAX, old_info.gid as u32).is_err()
        && let Some(path) = filename
    {
        let _ = crate::runtime_rs::uv::fs::chmod(path, fallback_group_perm(perm));
    }
}

#[cfg(unix)]
fn undo_owner_matches(original: Option<&CStr>, filename: Option<&CStr>) -> bool {
    match (stat_file_info(original), stat_file_info(filename)) {
        (Some(original_info), Some(undo_info)) => undo_owner_matches_uids(
            original_info.uid,
            undo_info.uid,
            u64::from(crate::runtime_rs::uv::os::getuid()),
        ),
        _ => true,
    }
}

fn undo_file_message(kind: i32, name: Option<&CStr>, tag: Option<&CStr>, count: i64, heads: i64) {
    let Some(message) = UndoFileMessage::from_raw(kind) else {
        return;
    };
    let mut buf = [0u8; IOSIZE];
    let name_bytes = cstr_bytes_or_null(name);
    let tag_bytes = cstr_bytes_or_null(tag);
    match message {
        UndoFileMessage::CannotWriteInUndodir => {
            crate::message::msg_cstr(c"Cannot write undo file in any directory in 'undodir'", 0);
        }
        UndoFileMessage::CannotReadExisting => {
            let msg = format_cstr_parts(
                &mut buf,
                &[
                    b"Will not overwrite with undo file, cannot read: ",
                    name_bytes,
                ],
            );
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::NotAnUndoFile => {
            let msg = format_cstr_parts(
                &mut buf,
                &[
                    b"Will not overwrite, this is not an undo file: ",
                    name_bytes,
                ],
            );
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::SkippingEmptyWrite => {
            // SAFETY: Static NUL-terminated message string on the main thread.
            unsafe {
                verb_msg(s(c"Skipping undo file write, nothing to undo"));
            }
        }
        UndoFileMessage::CannotOpenForWrite => {
            let msg = format_cstr_parts(
                &mut buf,
                &[b"E828: Cannot open undo file for writing: ", name_bytes],
            );
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::WritingFile => {
            let msg = format_cstr_parts(&mut buf, &[b"Writing undo file: ", name_bytes]);
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::WriteError => {
            let msg =
                format_cstr_parts(&mut buf, &[b"E829: Write error in undo file: ", name_bytes]);
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::OwnerDiffers => {
            let msg = format_cstr_parts(
                &mut buf,
                &[b"Not reading undo file, owner differs: ", name_bytes],
            );
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::ReadingFile => {
            let msg = format_cstr_parts(&mut buf, &[b"Reading undo file: ", name_bytes]);
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::CannotOpenForRead => {
            let msg = format_cstr_parts(
                &mut buf,
                &[b"E822: Cannot open undo file for reading: ", name_bytes],
            );
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::ReadNotUndoFile => {
            let msg = format_cstr_parts(&mut buf, &[b"E823: Not an undo file: ", name_bytes]);
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::IncompatibleFile => {
            let msg = format_cstr_parts(&mut buf, &[b"E824: Incompatible undo file: ", name_bytes]);
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::ContentsChanged => {
            // SAFETY: Static NUL-terminated warning string on the main thread.
            unsafe {
                give_warning(
                    s(c"File contents changed, cannot use undo info"),
                    true,
                    true,
                );
            }
        }
        UndoFileMessage::FinishedReading => {
            let msg = format_cstr_parts(&mut buf, &[b"Finished reading undo file ", name_bytes]);
            crate::message::msg_cstr(msg, 0);
        }
        UndoFileMessage::CorruptedFile => {
            let msg = format_cstr_parts(
                &mut buf,
                &[
                    b"E825: Corrupted undo file (",
                    tag_bytes,
                    b"): ",
                    name_bytes,
                ],
            );
            crate::message::emsg_cstr(msg);
        }
        UndoFileMessage::HeaderCountMismatch => {
            let mut first = [0u8; 64];
            let n1 = format_undo_headers_written(count, &mut first);
            let mut second = [0u8; 64];
            let n2 = format_undo_headers_numhead(heads, &mut second);
            if let Ok(msg) = CStr::from_bytes_until_nul(&first[..=n1]) {
                crate::message::emsg_cstr(msg);
            }
            if let Ok(msg) = CStr::from_bytes_until_nul(&second[..=n2]) {
                crate::message::emsg_cstr(msg);
            }
        }
        UndoFileMessage::UnusedTableEntry => {
            let mut text = [0u8; 96];
            let n = format_undo_table_leak(count, &mut text);
            if let Ok(msg) = CStr::from_bytes_until_nul(&text[..=n]) {
                crate::message::emsg_cstr(msg);
            }
        }
    }
}

// Static C callbacks of the retired file, ported. `reovim_undo_native_callbacks` lists
// them so the retirement test can compare the host fields against them.

pub(super) unsafe extern "C-unwind" fn reovim_undo_native_corruption(
    tag: *const u8,
    name: *const u8,
) {
    // SAFETY: Caller passes valid NUL-terminated `tag` and `name` C strings.
    unsafe { file::reovim_undo_corruption(tag, name) }
}
pub(super) extern "C-unwind" fn reovim_undo_native_check(_may_be_null: bool) {}
pub(super) unsafe extern "C-unwind" fn reovim_undo_native_extmark(
    object: *const Extmark,
    undo: bool,
) {
    // SAFETY: Caller passes a valid `Extmark*` pointer.
    unsafe { extmark_apply_undo(*object.cast(), undo) }
}
pub(super) extern "C-unwind" fn reovim_undo_native_apply_error() {
    crate::message::iemsg_cstr(c"E438: u_undo: line numbers wrong");
}
pub(super) extern "C-unwind" fn reovim_undo_native_time_error(step: i32, internal: bool) {
    if internal {
        // SAFETY: Static NUL-terminated internal error label on the main thread.
        unsafe { internal_error(c"undo_time()".as_ptr().cast()) };
    } else {
        let mut buf = [0u8; 64];
        let n = format_undo_time_error(step, &mut buf);
        let cstr = CStr::from_bytes_until_nul(&buf[..=n]).unwrap_or(c"");
        crate::message::emsg_cstr(cstr);
    }
}
pub(super) unsafe extern "C" fn reovim_undo_native_seconds(
    out: *mut u8,
    capacity: usize,
    seconds: i64,
) {
    let mut buf = [0u8; 64];
    let n = format_undo_seconds(seconds, &mut buf);
    if out.is_null() || capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable `out` buffer of at least `capacity` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    crate::message::copy_fixed_message(dst, &buf[..n]);
}
pub(super) unsafe extern "C" fn reovim_undo_native_leaf_prefix(
    out: *mut u8,
    capacity: usize,
    sequence: i32,
    changes: i32,
) {
    let mut buf = [0u8; 64];
    let n = format_undo_leaf_prefix(sequence, changes, &mut buf);
    if out.is_null() || capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable `out` buffer of at least `capacity` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    crate::message::copy_fixed_message(dst, &buf[..n]);
}
pub(super) unsafe extern "C" fn reovim_undo_native_leaf_saved(
    out: *mut u8,
    capacity: usize,
    saved: i32,
) {
    let mut buf = [0u8; 32];
    let n = format_undo_leaf_saved(saved, &mut buf);
    if out.is_null() || capacity == 0 {
        return;
    }
    // SAFETY: Caller passes writable NUL-terminated `out` buffer of at least `capacity` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(out, capacity) };
    crate::message::append_fixed_message(dst, &buf[..n]);
}
pub(super) use crate::value::typval_retired::entry_tv_get_string as reovim_undo_native_metadata_string;
pub(super) unsafe extern "C" fn reovim_undo_native_descriptor_read(
    fd: i32,
    out: *mut u8,
    length: usize,
) -> isize {
    // SAFETY: Caller passes an open fd and writable `out` buffer of at least `length` bytes.
    unsafe { read_eintr(fd, out.cast(), length) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/storage_retired_undo_verify.py`.
pub static reovim_undo_native_callbacks: [Callback; 19] = [
    Callback(reovim_undo_native_corruption as *const ()),
    Callback(reovim_undo_native_check as *const ()),
    Callback(reovim_undo_native_extmark as *const ()),
    Callback(reovim_undo_native_apply_error as *const ()),
    Callback(reovim_undo_native_time_error as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_calendar as *const ()),
    Callback(reovim_undo_native_seconds as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_summary as *const ()),
    Callback(reovim_undo_native_leaf_prefix as *const ()),
    Callback(reovim_undo_native_leaf_saved as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_list_message as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_make_directory as *const ()),
    Callback(reovim_undo_native_metadata_string as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_resolve as *const ()),
    Callback(reovim_undo_native_descriptor_read as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_file_group as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_file_acl as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_owner_matches as *const ()),
    Callback(l2_upcall_exports::reovim_upcall_l2_undo_native_file_message as *const ()),
];

// Host tables of the retired file.
// SAFETY: the tables are immutable; their pointers name process-lifetime objects.

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `undo.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
  // SAFETY: Exported C-unwind entry point forwarding validated ABI arguments to the Rust undo kernel.
  unsafe{$body}
 }
}}
entry!("u_save_cursor",entry_u_save_cursor,()->i32,reovim_undo_save_cursor());
entry!("u_save",entry_u_save,(top:i32,bot:i32)->i32,reovim_undo_save_current(top,bot));
entry!("u_save_buf",entry_u_save_buf,(b:*mut c_void,top:i32,bot:i32)->i32,reovim_undo_save(b,top,bot));
entry!("u_savesub",entry_u_savesub,(line:i32)->i32,reovim_undo_save_range(line,0,0));
entry!("u_inssub",entry_u_inssub,(line:i32)->i32,reovim_undo_save_range(line,0,1));
entry!("u_savedel",entry_u_savedel,(line:i32,count:i32)->i32,reovim_undo_save_range(line,count,2));
entry!("undo_allowed",entry_undo_allowed,(b:*mut c_void)->bool,reovim_undo_allowed(b));
entry!("u_savecommon",entry_u_savecommon,(b:*mut c_void,top:i32,bot:i32,new_bot:i32,reload:bool)->i32,
    save::reovim_undo_save_common(b,top,bot,new_bot,reload));
entry!("u_compute_hash",entry_u_compute_hash,(b:*mut c_void,hash:*mut u8)->(),metadata::reovim_undo_hash(b,hash));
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
entry!("u_sync",entry_u_sync,(force:bool)->(),reovim_undo_sync(force));
entry!("ex_undolist",entry_ex_undolist,(_eap:*mut c_void)->(),report::undo_list());
entry!("ex_undojoin",entry_ex_undojoin,(_eap:*mut c_void)->(),replay::undo_join());
entry!("u_unchanged",entry_u_unchanged,(b:*mut c_void)->(),reovim_undo_unchanged(b));
entry!("u_find_first_changed",entry_u_find_first_changed,()->(),reovim_undo_first_changed());
entry!("u_update_save_nr",entry_u_update_save_nr,(b:*mut c_void)->(),reovim_undo_save_number(b));
entry!("u_clearall",entry_u_clearall,(b:*mut c_void)->(),reovim_undo_clear(b));
entry!("u_blockfree",entry_u_blockfree,(b:*mut c_void)->(),reovim_undo_block_free(b));
entry!("u_clearallandblockfree",entry_u_clearallandblockfree,(b:*mut c_void)->(),reovim_undo_clear_and_free(b));
entry!("u_clearline",entry_u_clearline,(b:*mut c_void)->(),reovim_undo_clear_line(b));
entry!("u_undoline",entry_u_undoline,()->(),reovim_undo_line());
entry!("bufIsChanged",entry_bufIsChanged,(b:*mut c_void)->bool,reovim_undo_buffer_changed(b));
entry!("anyBufIsChanged",entry_anyBufIsChanged,()->bool,reovim_undo_any_changed());
entry!("curbufIsChanged",entry_curbufIsChanged,()->bool,reovim_undo_current_changed());
entry!("f_undofile",entry_f_undofile,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::file_result(&*args,&mut *result));
entry!("f_undotree",entry_f_undotree,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::tree_result(&*args,&mut *result));
entry!("u_force_get_undo_header",entry_u_force_get_undo_header,(b:*mut c_void)->*mut Header,reovim_undo_force_header(b));

/// Address of the editor global behind undo/change slot `which`, or `None` for an
/// unmapped slot. Retiring a global must delete its slot here *and* every
/// `global_ptr(which)` / `GlobalKey` reader, never leave the slot to a fallback.
fn undo_global_slot(which: i32) -> Option<*mut core::ffi::c_void> {
    use crate::startup::globals_retired as g;
    match which {
        0 => Some((g::p_ul.get()).cast()),
        3 => Some(g::textlock.get().cast()),
        4 => Some((g::p_verbose.get()).cast()),
        5 => Some((g::p_udir.get()).cast()),
        6 => Some((g::p_fs.get()).cast()),
        7 => Some((g::p_cpo.get()).cast()),
        9 => Some((g::IObuff.get()).cast()),
        11 => Some((g::fdo_flags.get()).cast()),
        12 => Some((g::VIsual_active.get()).cast()),
        13 => Some((g::VIsual.get()).cast()),
        14 => Some((g::p_ccv.get()).cast()),
        15 => Some((g::p_fencs.get()).cast()),
        16 => Some((g::p_ffs.get()).cast()),
        17 => Some((g::starting.get()).cast()),
        18 => Some((g::p_ic.get()).cast()),
        19 => Some((g::curwin.get()).cast()),
        21 => Some((g::curbuf.get()).cast()),
        22 => Some((g::firstbuf.get()).cast()),
        23 => Some((g::firstwin.get()).cast()),
        24 => Some((g::p_enc.get()).cast()),
        25 => Some((g::p_arshape.get()).cast()),
        26 => Some((g::p_tbidi.get()).cast()),
        27 => Some((g::p_sps.get()).cast()),
        28 => Some((g::p_msm.get()).cast()),
        29 => Some((g::p_sel.get()).cast()),
        30 => Some((g::p_ws.get()).cast()),
        103 => Some((g::p_deco.get()).cast()),
        105 => Some(g::State.get().cast()),
        106 => Some((g::p_sm.get()).cast()),
        107 => Some((g::p_ri.get()).cast()),
        109 => Some((g::p_cpo.get()).cast()),
        111 => Some(g::Rows.get().cast()),
        121 => Some((g::first_tabpage.get()).cast()),
        122 => Some((g::curtab.get()).cast()),
        123 => Some((g::Insstart.get()).cast()),
        127 => Some((g::cmdmod.get()).cast()),
        132 => Some((g::last_cursormoved.get()).cast()),
        133 => Some((g::last_cursormoved_win.get()).cast()),
        135 => Some((g::p_paste.get()).cast()),
        136 => Some((g::p_sr.get()).cast()),
        _ => None,
    }
}

mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    #[unsafe(export_name = "reovim_upcall_l2_undo_global_ptr")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_global_ptr(which: i32) -> *mut c_void {
        super::undo_global_slot(which)
            .unwrap_or_else(|| panic!("undo global slot {which} is not mapped"))
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_bt_dontwrite")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_bt_dontwrite(buf: *mut c_void) -> bool {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe { crate::value::window::reovim_bt_dontwrite(buf) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_update_tick")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_update_tick(buf: *mut c_void) {
        // SAFETY: Caller passes valid buffer pointer.
        unsafe {
            crate::storage::updates::reovim_update_tick(buf);
        }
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

    #[unsafe(export_name = "reovim_upcall_l2_undo_messaging")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_messaging() -> bool {
        // SAFETY: Main-thread message subsystem state upholds `reovim_messaging` contract.
        unsafe { messaging() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_start")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_start() {
        // SAFETY: Main-thread message subsystem state upholds `reovim_msg_start` contract.
        unsafe { msg_start() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_end")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_end() -> bool {
        // SAFETY: Main-thread message subsystem state upholds `reovim_msg_end` contract.
        unsafe { msg_end() }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_msg_ext_set_kind")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_msg_ext_set_kind(kind: *const u8) {
        // SAFETY: Caller passes valid NUL-terminated kind string.
        unsafe { msg_ext_set_kind(kind) }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_calendar")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_calendar(
        out: *mut u8,
        capacity: usize,
        stamp: i64,
        format: *const u8,
    ) -> usize {
        // `struct tm` is at most 56 bytes on the supported C libraries.
        let mut local = [0u64; 8];
        // SAFETY: `local` has 64 bytes of aligned storage for `struct tm`; caller passes valid `out`/`capacity`/`format`.
        unsafe {
            os_localtime_r(&stamp, local.as_mut_ptr().cast());
            strftime(out, capacity, format, local.as_ptr().cast())
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_summary")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_summary(
        kind: i32,
        count: i64,
        undo: bool,
        sequence: i32,
        stamp: *const u8,
    ) {
        // SAFETY: Caller passes null or a valid NUL-terminated `stamp` C string.
        let stamp_cstr = unsafe { (!stamp.is_null()).then(|| CStr::from_ptr(stamp.cast())) };
        if let Some(text) = format_undo_summary(kind, count, undo, sequence, stamp_cstr) {
            // SAFETY: Main-thread message emission.
            unsafe {
                crate::message::smsg_keep_bytes(0, text.as_bytes());
            }
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_list_message")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_list_message(header: bool) {
        if header {
            crate::message::msg_puts_hl_bytes(
                b"number changes  when               saved",
                HLF_T,
                false,
            );
        } else {
            crate::message::msg_cstr(c"Nothing to undo", 0);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_make_directory")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_make_directory(
        directory: *const u8,
    ) -> bool {
        // SAFETY: Caller passes a valid NUL-terminated directory path; `failed` is freed if allocated.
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

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_resolve")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_resolve(
        name: *const u8,
        out: *mut u8,
    ) -> i32 {
        #[cfg(unix)]
        // SAFETY: Caller passes valid NUL-terminated `name` and writable `MAXPATHL` `out` buffer.
        unsafe {
            resolve_symlink(name, out)
        }
        #[cfg(not(unix))]
        {
            let _ = (name, out);
            0 // FAIL
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_group")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_group(
        original: *const u8,
        filename: *const u8,
        fd: i32,
        perm: i32,
    ) {
        #[cfg(unix)]
        {
            // SAFETY: Caller passes null or valid NUL-terminated paths.
            let (orig_cstr, file_cstr) = unsafe {
                (
                    (!original.is_null()).then(|| CStr::from_ptr(original.cast())),
                    (!filename.is_null()).then(|| CStr::from_ptr(filename.cast())),
                )
            };
            apply_undo_file_group(orig_cstr, file_cstr, fd, perm);
        }
        #[cfg(not(unix))]
        {
            let _ = (original, filename, fd, perm);
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_acl")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_acl(
        original: *const u8,
        filename: *const u8,
    ) {
        let acl = os_get_acl(original);
        os_set_acl(filename, acl);
        os_free_acl(acl);
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_owner_matches")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_owner_matches(
        original: *const u8,
        filename: *const u8,
    ) -> bool {
        #[cfg(unix)]
        {
            // SAFETY: Caller passes null or valid NUL-terminated paths.
            let (orig_cstr, file_cstr) = unsafe {
                (
                    (!original.is_null()).then(|| CStr::from_ptr(original.cast())),
                    (!filename.is_null()).then(|| CStr::from_ptr(filename.cast())),
                )
            };
            undo_owner_matches(orig_cstr, file_cstr)
        }
        #[cfg(not(unix))]
        {
            let _ = (original, filename);
            true
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_message")]
    pub unsafe extern "C-unwind" fn reovim_upcall_l2_undo_native_file_message(
        kind: i32,
        name: *const u8,
        tag: *const u8,
        count: i64,
        heads: i64,
    ) {
        // SAFETY: Caller passes null or valid NUL-terminated `name`/`tag` C strings.
        let (name_cstr, tag_cstr) = unsafe {
            (
                (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
                (!tag.is_null()).then(|| CStr::from_ptr(tag.cast())),
            )
        };
        undo_file_message(kind, name_cstr, tag_cstr, count, heads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_summary_and_zero_alloc_formatters() {
        assert_eq!(undo_summary_label(0), Some("more line"));
        assert_eq!(undo_summary_label(5), Some("changes"));
        assert_eq!(undo_summary_label(-1), None);
        assert_eq!(undo_summary_label(6), None);

        let mut buf = [0u8; 64];
        let n = format_undo_time_error(42, &mut buf);
        assert_eq!(&buf[..n], b"E830: Undo number 42 not found");

        let n1 = format_undo_seconds(1, &mut buf);
        assert_eq!(&buf[..n1], b"1 second ago");
        let n5 = format_undo_seconds(5, &mut buf);
        assert_eq!(&buf[..n5], b"5 seconds ago");

        let np = format_undo_leaf_prefix(3, 12, &mut buf);
        assert_eq!(&buf[..np], b"     3      12  ");

        let mut sbuf = [0u8; 32];
        let ns = format_undo_leaf_saved(7, &mut sbuf);
        assert_eq!(&sbuf[..ns], b"    7");
    }

    #[test]
    fn undo_file_group_perm_and_owner_predicates() {
        assert_eq!(fallback_group_perm(0o640), 0o600);
        assert_eq!(fallback_group_perm(0o644), 0o644);
        assert_eq!(fallback_group_perm(0o751), 0o711);

        assert!(undo_owner_matches_uids(1000, 1000, 500));
        assert!(undo_owner_matches_uids(1000, 500, 500));
        assert!(!undo_owner_matches_uids(1000, 2000, 500));
    }

    #[test]
    fn undo_file_message_enum_and_formatters() {
        assert_eq!(
            UndoFileMessage::from_raw(0),
            Some(UndoFileMessage::CannotWriteInUndodir)
        );
        assert_eq!(
            UndoFileMessage::from_raw(14),
            Some(UndoFileMessage::CorruptedFile)
        );
        assert_eq!(
            UndoFileMessage::from_raw(16),
            Some(UndoFileMessage::UnusedTableEntry)
        );
        assert_eq!(UndoFileMessage::from_raw(-1), None);
        assert_eq!(UndoFileMessage::from_raw(17), None);

        let mut buf64 = [0u8; 64];
        let n1 = format_undo_headers_written(5, &mut buf64);
        assert_eq!(&buf64[..n1], b"Written 5 headers, ...");
        let n2 = format_undo_headers_numhead(4, &mut buf64);
        assert_eq!(&buf64[..n2], b"... but numhead is 4");

        let mut buf96 = [0u8; 96];
        let n3 = format_undo_table_leak(9, &mut buf96);
        assert_eq!(&buf96[..n3], b"uhp_table entry 9 not used, leaking memory");
    }

    #[test]
    fn undo_summary_and_cstr_message_formatters() {
        assert_eq!(
            format_undo_summary(0, 3, true, 7, Some(c"12:34:56")).as_deref(),
            Some("3 more line; before #7  12:34:56")
        );
        assert_eq!(
            format_undo_summary(5, 2, false, 4, None).as_deref(),
            Some("2 changes; after #4  ")
        );
        assert_eq!(format_undo_summary(99, 1, true, 1, None), None);

        let mut buf = [0u8; IOSIZE];
        assert_eq!(
            format_cstr_parts(&mut buf, &[b"Writing undo file: ", b"/tmp/a.un~"]).to_bytes(),
            b"Writing undo file: /tmp/a.un~"
        );
        assert_eq!(
            format_cstr_parts(
                &mut buf,
                &[b"E825: Corrupted undo file (", b"hdr", b"): ", b"[NULL]"]
            )
            .to_bytes(),
            b"E825: Corrupted undo file (hdr): [NULL]"
        );
    }
}

#[cfg(test)]
mod undo_global_slot_tests {
    use super::undo_global_slot;

    #[test]
    fn retired_slots_are_unmapped_not_aliased() {
        // Slots of globals retired to `editor_globals` must not fall back to another global.
        for slot in [1, 2, 8, 10, 20, 117, 118, 137, 200] {
            assert!(undo_global_slot(slot).is_none(), "slot {slot}");
        }
    }

    #[test]
    fn mapped_slots_are_distinct_globals() {
        let slots = [4, 5, 6, 12, 19, 21, 23, 105, 111, 122, 127, 136];
        let ptrs: Vec<_> = slots
            .iter()
            .map(|&slot| undo_global_slot(slot).expect("mapped slot"))
            .collect();
        for (i, ptr) in ptrs.iter().enumerate() {
            assert!(!ptrs[i + 1..].contains(ptr), "slot {} aliases", slots[i]);
        }
    }
}
