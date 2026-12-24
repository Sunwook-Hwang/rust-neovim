//! Retired `undo.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, file-scope state and what the undo kernel of `reovim-storage` asks of the
//! editor live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_get_buf_arg as get_buf_arg;
use crate::value::Value;
use core::ffi::{CStr, c_void};
use std::ffi::CString;

// Declarations mirror the C prototypes; other modules spell the same symbols with
// u8/i8 pointees or a different unwind marker.
pub(super) use crate::ffi::libc_ext::strftime;
use crate::message::{reovim_give_warning as give_warning, reovim_verb_msg as verb_msg};
pub(super) use crate::message::{reovim_messaging as messaging, reovim_msg_end as msg_end};
pub use crate::message::{
    reovim_msg_ext_set_kind as msg_ext_set_kind, reovim_msg_puts as msg_puts,
    reovim_msg_start as msg_start,
};
use crate::runtime_rs::uv::error::UvError;

use crate::filesystem::attributes::{
    reovim_os_free_acl as os_free_acl, reovim_os_get_acl as os_get_acl,
    reovim_os_set_acl as os_set_acl,
};
pub(super) use crate::os_time::entry_os_localtime_r as os_localtime_r;
pub(super) use crate::paths::retired::entry_full_name_save as FullName_save;
use crate::storage::memline::discovery::resolve_symlink;
use reovim_storage::undo::file::UndoFileMessage;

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

#[cfg(unix)]
fn stat_file_info(path: &CStr) -> Option<FileOwner> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(path.to_bytes()));
    let meta = std::fs::metadata(path).ok()?;
    Some(FileOwner {
        uid: u64::from(meta.uid()),
        gid: u64::from(meta.gid()),
    })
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
    stamp: &CStr,
) -> Option<String> {
    let label = undo_summary_label(kind)?;
    let dir = if undo { "before" } else { "after" };
    let stamp_str = stamp.to_string_lossy();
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

#[cfg(unix)]
fn apply_undo_file_group(original: &CStr, filename: &CStr, fd: i32, perm: i32) {
    if let (Some(old_info), Some(new_info)) = (stat_file_info(original), stat_file_info(filename))
        && old_info.gid != new_info.gid
        && crate::runtime_rs::uv::fs::fchown(fd, u32::MAX, old_info.gid as u32).is_err()
    {
        let _ = crate::runtime_rs::uv::fs::chmod(filename, fallback_group_perm(perm));
    }
}

#[cfg(unix)]
fn undo_owner_matches(original: &CStr, filename: &CStr) -> bool {
    match (stat_file_info(original), stat_file_info(filename)) {
        (Some(original_info), Some(undo_info)) => undo_owner_matches_uids(
            original_info.uid,
            undo_info.uid,
            u64::from(crate::runtime_rs::uv::os::getuid()),
        ),
        _ => true,
    }
}

fn undo_file_message(message: UndoFileMessage<'_>) {
    use crate::message::{emsg_cstr, msg_cstr};
    let mut buf = [0u8; IOSIZE];
    let mut text = |parts: &[&CStr]| {
        let parts: Vec<&[u8]> = parts.iter().map(|part| part.to_bytes()).collect();
        format_cstr_parts(&mut buf, &parts).to_owned()
    };
    match message {
        UndoFileMessage::CannotWriteInUndodir => {
            msg_cstr(c"Cannot write undo file in any directory in 'undodir'", 0);
        }
        UndoFileMessage::CannotReadExisting(name) => {
            msg_cstr(
                &text(&[c"Will not overwrite with undo file, cannot read: ", name]),
                0,
            );
        }
        UndoFileMessage::NotAnUndoFile(name) => {
            msg_cstr(
                &text(&[c"Will not overwrite, this is not an undo file: ", name]),
                0,
            );
        }
        UndoFileMessage::SkippingEmptyWrite => {
            // SAFETY: Static NUL-terminated message string on the main thread.
            unsafe { verb_msg(s(c"Skipping undo file write, nothing to undo")) };
        }
        UndoFileMessage::CannotOpenForWrite(name) => {
            emsg_cstr(&text(&[c"E828: Cannot open undo file for writing: ", name]));
        }
        UndoFileMessage::WritingFile(name) => {
            msg_cstr(&text(&[c"Writing undo file: ", name]), 0);
        }
        UndoFileMessage::WriteError(name) => {
            emsg_cstr(&text(&[c"E829: Write error in undo file: ", name]));
        }
        UndoFileMessage::OwnerDiffers(name) => {
            msg_cstr(&text(&[c"Not reading undo file, owner differs: ", name]), 0);
        }
        UndoFileMessage::ReadingFile(name) => {
            msg_cstr(&text(&[c"Reading undo file: ", name]), 0);
        }
        UndoFileMessage::CannotOpenForRead(name) => {
            emsg_cstr(&text(&[c"E822: Cannot open undo file for reading: ", name]));
        }
        UndoFileMessage::ReadNotUndoFile(name) => {
            emsg_cstr(&text(&[c"E823: Not an undo file: ", name]));
        }
        UndoFileMessage::IncompatibleFile(name) => {
            emsg_cstr(&text(&[c"E824: Incompatible undo file: ", name]));
        }
        UndoFileMessage::ContentsChanged => {
            let warning = s(c"File contents changed, cannot use undo info");
            // SAFETY: Static NUL-terminated warning string on the main thread.
            unsafe { give_warning(warning, true, true) };
        }
        UndoFileMessage::FinishedReading(name) => {
            msg_cstr(&text(&[c"Finished reading undo file ", name]), 0);
        }
        UndoFileMessage::Corrupted { tag, name } => {
            emsg_cstr(&text(&[c"E825: Corrupted undo file (", tag, c"): ", name]));
        }
    }
}

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `undo.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
  // SAFETY: Exported C-unwind entry point forwarding validated ABI arguments to the Rust undo kernel.
  unsafe{$body}
 }
}}
/// The entry points over scalars, which any caller may use.
macro_rules! safe_entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 #[unsafe(export_name = $c)] pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
}}
safe_entry!("u_save_cursor",entry_u_save_cursor,()->i32,reovim_undo_save_cursor());
safe_entry!("u_save",entry_u_save,(top:i32,bot:i32)->i32,reovim_undo_save_current(top,bot));
entry!("u_save_buf",entry_u_save_buf,(b:*mut c_void,top:i32,bot:i32)->i32,reovim_undo_save(b,top,bot));
safe_entry!("u_savesub",entry_u_savesub,(line:i32)->i32,reovim_undo_save_range(line,0,0));
safe_entry!("u_inssub",entry_u_inssub,(line:i32)->i32,reovim_undo_save_range(line,0,1));
safe_entry!("u_savedel",entry_u_savedel,(line:i32,count:i32)->i32,reovim_undo_save_range(line,count,2));
entry!("undo_allowed",entry_undo_allowed,(b:*mut c_void)->bool,reovim_undo_allowed(b));
entry!("u_savecommon",entry_u_savecommon,(b:*mut c_void,top:i32,bot:i32,new_bot:i32,reload:bool)->i32,
    save::reovim_undo_save_common(b,top,bot,new_bot,reload));
entry!("u_compute_hash",entry_u_compute_hash,(b:*mut c_void,hash:*mut u8)->(),metadata::reovim_undo_hash(b,hash));
entry!("u_get_undo_file_name",entry_u_get_undo_file_name,(name:*const u8,reading:bool)->*mut u8,
    if name.is_null() { core::ptr::null_mut() } else { metadata::file_name(CStr::from_ptr(name.cast()),reading)
        .map_or(core::ptr::null_mut(), |file| crate::allocation::reovim_xstrdup(file.as_ptr().cast())) });
entry!("u_write_undo",entry_u_write_undo,(name:*const u8,force:bool,b:*mut c_void,hash:*mut u8)->(),
    file::reovim_undo_write_file(name,force,b,hash));
entry!("u_read_undo",entry_u_read_undo,(name:*mut u8,hash:*const u8,original:*const u8)->(),
    file::reovim_undo_read_file(name,hash,original));
safe_entry!("u_undo",entry_u_undo,(count: i32)->(),replay::undo_command(count, false));
safe_entry!("u_redo",entry_u_redo,(count: i32)->(),replay::undo_command(count, true));
entry!("u_undo_and_forget",entry_u_undo_and_forget,(count:i32,event:bool)->bool,
    replay::undo_forget(count,event));
entry!("undo_time",entry_undo_time,(step:i32,sec:bool,file:bool,absolute:bool)->(),
    time::undo_time(step,sec,file,absolute));
entry!("undo_fmt_time",entry_undo_fmt_time,(out:*mut u8,capacity:usize,stamp:i64)->(),
    report::format_time(out,capacity,stamp));
safe_entry!("u_sync",entry_u_sync,(force: bool)->(),reovim_undo_sync(force));
entry!("ex_undolist",entry_ex_undolist,(_eap:*mut crate::value::abi_types::Exarg)->(),report::undo_list());
entry!("ex_undojoin",entry_ex_undojoin,(_eap:*mut crate::value::abi_types::Exarg)->(),replay::undo_join());
entry!("u_unchanged",entry_u_unchanged,(b:*mut c_void)->(),reovim_undo_unchanged(b));
entry!("u_find_first_changed",entry_u_find_first_changed,()->(),reovim_undo_first_changed());
entry!("u_update_save_nr",entry_u_update_save_nr,(b:*mut c_void)->(),reovim_undo_save_number(b));
entry!("u_clearall",entry_u_clearall,(b:*mut c_void)->(),reovim_undo_clear(b));
entry!("u_blockfree",entry_u_blockfree,(b:*mut c_void)->(),reovim_undo_block_free(b));
entry!("u_clearallandblockfree",entry_u_clearallandblockfree,(b:*mut c_void)->(),reovim_undo_clear_and_free(b));
entry!("u_clearline",entry_u_clearline,(b:*mut c_void)->(),reovim_undo_clear_line(b));
entry!("u_undoline",entry_u_undoline,()->(),reovim_undo_line());
entry!("bufIsChanged",entry_bufIsChanged,(b:*mut c_void)->bool,reovim_undo_buffer_changed(b));
safe_entry!("anyBufIsChanged",entry_anyBufIsChanged,()->bool,reovim_undo_any_changed());
safe_entry!("curbufIsChanged",entry_curbufIsChanged,()->bool,reovim_undo_current_changed());
entry!("f_undofile",entry_f_undofile,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::file_result(&*args,&mut *result));
entry!("f_undotree",entry_f_undotree,(args:*mut Value,result:*mut Value,_data:*const c_void)->(),
    metadata::tree_result(&*args,&mut *result));
entry!("u_force_get_undo_header",entry_u_force_get_undo_header,(b:*mut c_void)->*mut Header,reovim_undo_force_header(b));

pub(crate) mod l2_upcall_exports {
    use super::*;
    use core::ffi::c_void;

    // The declarations in `reovim-storage` have the types of the definitions here.
    const _: () = {
        use reovim_storage::upcalls as declared;
        let _: [fn(&CStr) -> bool; 2] = [
            declared::reovim_upcall_l2_undo_native_make_directory,
            reovim_upcall_l2_undo_native_make_directory,
        ];
        let _: [fn(&CStr) -> i32; 2] = [
            declared::reovim_upcall_l2_undo_os_getperm,
            reovim_upcall_l2_undo_os_getperm,
        ];
        let _: [fn(&CStr, i32) -> bool; 2] = [
            declared::reovim_upcall_l2_undo_os_setperm,
            reovim_upcall_l2_undo_os_setperm,
        ];
        type Calendar = fn(&mut [u8], i64, &CStr) -> usize;
        let _: [Calendar; 2] = [
            declared::reovim_upcall_l2_undo_native_calendar,
            reovim_upcall_l2_undo_native_calendar,
        ];
        type Summary = fn(i32, i64, bool, i32, &CStr);
        let _: [Summary; 2] = [
            declared::reovim_upcall_l2_undo_native_summary,
            reovim_upcall_l2_undo_native_summary,
        ];
        let _: [fn(&CStr) -> Option<CString>; 2] = [
            declared::reovim_upcall_l2_undo_native_resolve,
            reovim_upcall_l2_undo_native_resolve,
        ];
        let _: [fn(&CStr, &CStr, i32, i32); 2] = [
            declared::reovim_upcall_l2_undo_native_file_group,
            reovim_upcall_l2_undo_native_file_group,
        ];
        let _: [fn(&CStr, &CStr); 2] = [
            declared::reovim_upcall_l2_undo_native_file_acl,
            reovim_upcall_l2_undo_native_file_acl,
        ];
        let _: [fn(&CStr, &CStr) -> bool; 2] = [
            declared::reovim_upcall_l2_undo_native_owner_matches,
            reovim_upcall_l2_undo_native_owner_matches,
        ];
        let _: [fn(UndoFileMessage<'_>); 2] = [
            declared::reovim_upcall_l2_undo_native_file_message,
            reovim_upcall_l2_undo_native_file_message,
        ];
    };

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

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_getperm")]
    pub fn reovim_upcall_l2_undo_os_getperm(path: &CStr) -> i32 {
        crate::runtime_rs::uv::fs::stat(path).map_or_else(|error| error.0, |stat| stat.mode as i32)
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_os_setperm")]
    pub fn reovim_upcall_l2_undo_os_setperm(path: &CStr, perm: i32) -> bool {
        crate::runtime_rs::uv::fs::chmod(path, perm).is_ok()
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

    /// Formats the local time of `stamp` into `out`; 0 when it does not fit.
    #[unsafe(export_name = "reovim_upcall_l2_undo_native_calendar")]
    pub fn reovim_upcall_l2_undo_native_calendar(
        out: &mut [u8],
        stamp: i64,
        format: &CStr,
    ) -> usize {
        // `struct tm` is at most 56 bytes on the supported C libraries.
        let mut local = [0u64; 8];
        // SAFETY: `local` has 64 bytes of aligned storage for `struct tm`; `strftime` writes at most `out.len()` bytes.
        unsafe {
            os_localtime_r(&stamp, local.as_mut_ptr().cast());
            strftime(
                out.as_mut_ptr(),
                out.len(),
                s(format),
                local.as_ptr().cast(),
            )
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_summary")]
    pub fn reovim_upcall_l2_undo_native_summary(
        kind: i32,
        count: i64,
        undo: bool,
        sequence: i32,
        stamp: &CStr,
    ) {
        if let Some(text) = format_undo_summary(kind, count, undo, sequence, stamp) {
            crate::message::smsg_keep_bytes(0, text.as_bytes());
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_list_message")]
    pub extern "C-unwind" fn reovim_upcall_l2_undo_native_list_message(header: bool) {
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
    pub fn reovim_upcall_l2_undo_native_make_directory(directory: &CStr) -> bool {
        let Err(error) = crate::filesystem::operations::mkdir_recurse(directory, 0o755) else {
            return true;
        };
        crate::message::semsg_bytes(
            &[
                b"E5003: Unable to create directory \"",
                error.failed.to_bytes(),
                b"\" for undo file: ",
                UvError(error.status).message().as_bytes(),
            ]
            .concat(),
        );
        false
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_resolve")]
    pub fn reovim_upcall_l2_undo_native_resolve(name: &CStr) -> Option<CString> {
        resolve_symlink(name)
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_group")]
    pub fn reovim_upcall_l2_undo_native_file_group(
        original: &CStr,
        filename: &CStr,
        fd: i32,
        perm: i32,
    ) {
        #[cfg(unix)]
        apply_undo_file_group(original, filename, fd, perm);
        #[cfg(not(unix))]
        let _ = (original, filename, fd, perm);
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_acl")]
    pub fn reovim_upcall_l2_undo_native_file_acl(original: &CStr, filename: &CStr) {
        let acl = os_get_acl(s(original));
        os_set_acl(s(filename), acl);
        os_free_acl(acl);
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_owner_matches")]
    pub fn reovim_upcall_l2_undo_native_owner_matches(original: &CStr, filename: &CStr) -> bool {
        #[cfg(unix)]
        return undo_owner_matches(original, filename);
        #[cfg(not(unix))]
        {
            let _ = (original, filename);
            true
        }
    }

    #[unsafe(export_name = "reovim_upcall_l2_undo_native_file_message")]
    pub fn reovim_upcall_l2_undo_native_file_message(message: UndoFileMessage<'_>) {
        undo_file_message(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_summary_labels() {
        assert_eq!(undo_summary_label(0), Some("more line"));
        assert_eq!(undo_summary_label(5), Some("changes"));
        assert_eq!(undo_summary_label(-1), None);
        assert_eq!(undo_summary_label(6), None);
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
    fn undo_summary_and_cstr_message_formatters() {
        assert_eq!(
            format_undo_summary(0, 3, true, 7, c"12:34:56").as_deref(),
            Some("3 more line; before #7  12:34:56")
        );
        assert_eq!(
            format_undo_summary(5, 2, false, 4, c"").as_deref(),
            Some("2 changes; after #4  ")
        );
        assert_eq!(format_undo_summary(99, 1, true, 1, c""), None);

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
