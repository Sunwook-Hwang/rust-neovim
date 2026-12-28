//! L2 (`reovim-storage` non-storage modules) link-time downcall shims for L1 (`upcalls_l2.rs`).

use crate::value::abi_types::Exarg;
use core::ffi::c_void;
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
upcall_export!(safe reovim_upcall_l2_shorten_fnames, (force: i32), super::retired::c_shorten_fnames(force));
upcall_export!(reovim_upcall_l2_time_differs, (file_info: *const c_void, mtime: i64, mtime_ns: i64) -> bool, super::retired::c_time_differs(file_info.cast(), mtime, mtime_ns));
upcall_export!(safe reovim_upcall_l2_buf_check_timestamp, (buf: *mut c_void) -> i32, super::retired::c_buf_check_timestamp(buf));
/// Fills `command` with the format, encoding and other ways to read a file again as `buffer`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l2_prep_exarg(command: &mut Exarg, buffer: LiveBuffer<'_>) {
    super::encoding::prep_exarg(command, buffer);
}
upcall_export!(reovim_upcall_l2_buf_store_file_info, (buf: *mut c_void, file_info: *const c_void), super::retired::c_buf_store_file_info(buf, file_info.cast()));

// --- diff ---

// --- fold ---

// --- highlight & highlight_group ---

// --- decoration, extmark, signs, shada ---
