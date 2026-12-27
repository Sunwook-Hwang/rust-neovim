//! L2 (`reovim-storage` non-storage modules) link-time downcall shims for L1 (`upcalls_l2.rs`).

use crate::value::abi_types::Exarg;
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
upcall_export!(reovim_upcall_l2_file_pat_to_reg_pat, (pat: *const u8, pat_end: *const u8, allow_dirs: *mut u8, no_bslash: i32) -> *mut u8, super::retired::c_file_pat_to_reg_pat(pat, pat_end, allow_dirs, no_bslash));
upcall_export!(
    reovim_upcall_l2_match_file_pat_list,
    (list: *mut u8, short: *mut u8, full: *mut u8, scratch: *mut u8, cap: usize) -> bool,
    super::patterns::matches_list(list, short, full, scratch, cap)
);
upcall_export!(safe reovim_upcall_l2_shorten_fnames, (force: i32), super::retired::c_shorten_fnames(force));
upcall_export!("Rust" reovim_upcall_l2_readfile, (fname: *mut u8, sfname: *mut u8, from: i32, skip: i32, count: i32, eap: *mut Exarg, flags: i32, silent: bool) -> i32, super::read::readfile(fname, sfname, from, skip, count, eap, flags, silent));
upcall_export!(reovim_upcall_l2_time_differs, (file_info: *const c_void, mtime: i64, mtime_ns: i64) -> bool, super::retired::c_time_differs(file_info.cast(), mtime, mtime_ns));
upcall_export!(safe reovim_upcall_l2_buf_check_timestamp, (buf: *mut c_void) -> i32, super::retired::c_buf_check_timestamp(buf));
/// Fills `command` with the format, encoding and other ways to read a file again as `buffer`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_prep_exarg(command: &mut Exarg, buffer: LiveBuffer<'_>) {
    super::encoding::prep_exarg(command, buffer);
}
upcall_export!(
    reovim_upcall_l2_filemess,
    (buf: *mut c_void, name: *const u8, s: *const u8),
    super::messages::message(
        LiveBuffer::from_raw(buf),
        (!name.is_null()).then(|| CStr::from_ptr(name.cast())),
        if s.is_null() { c"" } else { CStr::from_ptr(s.cast()) },
    )
);
upcall_export!(reovim_upcall_l2_need_conversion, (fenc: *const u8) -> bool, super::encoding::reovim_fileio_need_conversion(fenc));
upcall_export!(
    reovim_upcall_l2_add_quoted_fname,
    (ret_buf: *mut u8, buf_len: usize, buf: *const c_void, fname: *const u8),
    if !ret_buf.is_null() && buf_len > 0 {
        super::messages::quoted(
            core::slice::from_raw_parts_mut(ret_buf, buf_len),
            LiveBuffer::from_raw(buf.cast_mut()),
            (!fname.is_null()).then(|| CStr::from_ptr(fname.cast())),
        );
    }
);
upcall_export!(safe reovim_upcall_l2_msg_add_lines, (insert_space: i32, lnum: i32, nchars: i64), super::messages::count(insert_space, lnum, nchars));
upcall_export!(reovim_upcall_l2_buf_store_file_info, (buf: *mut c_void, file_info: *const c_void), super::retired::c_buf_store_file_info(buf, file_info.cast()));
upcall_export!(reovim_upcall_l2_get_fio_flags, (name: *const u8) -> i32, super::encoding::reovim_fileio_encoding_flags(name));
upcall_export!(reovim_upcall_l2_modname, (fname: *const u8, ext: *const u8, prepend_dot: bool) -> *mut u8, super::retired::c_modname(fname, ext, prepend_dot));
upcall_export!(safe reovim_upcall_l2_msg_add_fileformat, (eol_type: i32) -> bool, super::messages::format(eol_type));
upcall_export!(
    reovim_upcall_l2_set_rw_fname,
    (fname: *const u8, sfname: *const u8) -> i32,
    i32::from(super::read_support::set_name(
        (!fname.is_null()).then(|| CStr::from_ptr(fname.cast())),
        (!sfname.is_null()).then(|| CStr::from_ptr(sfname.cast())),
    ))
);
upcall_export!(reovim_upcall_l2_vim_rename, (from: *const u8, to: *const u8) -> i32, super::retired::c_vim_rename(from, to));
upcall_export!(safe reovim_upcall_l2_vim_tempname, () -> *mut u8, super::retired::c_vim_tempname());

// --- diff ---

// --- fold ---

// --- highlight & highlight_group ---

// --- decoration, extmark, signs, shada ---
