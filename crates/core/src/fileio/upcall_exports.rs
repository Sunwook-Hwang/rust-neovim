//! L2 (`reovim-storage` non-storage modules) link-time downcall shims for L1 (`upcalls_l2.rs`).

use crate::value::abi_types::{Exarg, LinesToRead};
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::LiveBuffer;

macro_rules! upcall_export {
    (safe $name:ident, ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        pub(crate) extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        upcall_export!("C-unwind" $name, ($($arg: $ty),*) -> $ret, $body);
    };
    ($abi:literal $name:ident, ($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty, $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe extern $abi fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller obeys target L2 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),* $(,)?), $body:expr) => {
        #[unsafe(export_name = stringify!($name))]
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe extern "C-unwind" fn $name($($arg: $ty),*) {
            // SAFETY: Caller obeys target L2 ABI contract; static hosts are singletons.
            unsafe { $body }
        }
    };
}

// --- fileio ---
upcall_export!(safe reovim_upcall_l2_check_timestamps, (focus: i32) -> i32, super::retired::c_check_timestamps(focus));
upcall_export!(safe reovim_upcall_l2_shorten_fnames, (force: i32), super::retired::c_shorten_fnames(force));
upcall_export!(reovim_upcall_l2_time_differs, (file_info: *const c_void, mtime: i64, mtime_ns: i64) -> bool, super::retired::c_time_differs(file_info.cast(), mtime, mtime_ns));
upcall_export!(safe reovim_upcall_l2_buf_check_timestamp, (buf: *mut c_void) -> i32, super::retired::c_buf_check_timestamp(buf));
/// Fills `command` with the format, encoding and other ways to read a file again as `buffer`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_prep_exarg(command: &mut Exarg, buffer: LiveBuffer<'_>) {
    super::encoding::prep_exarg(command, buffer);
}
/// Reads `lines` of a file into the current buffer; 1 when that is done.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_readfile(
    name: Option<&CStr>,
    short: Option<&CStr>,
    lines: LinesToRead,
    command: Option<&Exarg>,
    flags: i32,
    silent: bool,
) -> i32 {
    super::read::readfile(name, short, lines, command, flags, silent)
}
/// The regular expression for a file name pattern, and whether it is for whole paths.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_file_pat_to_reg_pat(pattern: &[u8]) -> Option<(std::ffi::CString, bool)> {
    super::patterns::name_pattern(pattern)
}
/// The regular expression for the file name pattern in the first `limit` bytes of `pattern`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_file_pattern(
    pattern: &CStr,
    limit: Option<usize>,
) -> Option<std::ffi::CString> {
    super::patterns::file_pattern(pattern, limit)
}
/// Whether an item of the option value `list` matches the file with these names.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_match_file_list(
    list: &CStr,
    short: Option<&CStr>,
    full: Option<&CStr>,
) -> bool {
    super::patterns::matches_list(list, short, full)
}
/// Shows the name of a file with `text` after it.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_filemess(buffer: Option<LiveBuffer<'_>>, name: Option<&CStr>, text: &CStr) {
    super::messages::message(buffer, name, text);
}
/// The name of the backup file of `name` in the directory `part` of 'backupdir'.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_backup_name(
    part: &[u8],
    name: &CStr,
    extension: &[u8],
) -> Option<std::ffi::CString> {
    super::names::backup_name(part, name, extension)
}
/// `name` with `extension` added; with `prepend` a dot goes in front of it.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_modname(
    name: Option<&[u8]>,
    extension: &[u8],
    prepend: bool,
) -> Option<Vec<u8>> {
    super::names::modname_bytes(name, extension, prepend)
}
/// Renames a file, or copies it when that is not possible; whether that is done.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_vim_rename(from: &CStr, to: &CStr) -> bool {
    super::rename(from, to)
}
/// Gives the current buffer, which has no name, the name of the file that is read or written.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_set_rw_fname(full: Option<&CStr>, short: Option<&CStr>) -> bool {
    super::read_support::set_name(full, short)
}
/// Whether text in the encoding `name` has to be converted.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_need_conversion(name: &CStr) -> bool {
    super::fileio_encoding::need_conversion(name)
}
/// The way to convert text to the encoding `name`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_get_fio_flags(name: &CStr) -> i32 {
    super::fileio_encoding::encoding_flags(name)
}
upcall_export!(reovim_upcall_l2_buf_store_file_info, (buf: *mut c_void, file_info: *const c_void), super::retired::c_buf_store_file_info(buf, file_info.cast()));

// --- diff ---

// --- fold ---

// --- highlight & highlight_group ---

// --- decoration, extmark, signs, shada ---
