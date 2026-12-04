//! Compile-time signature verification for all L2 (`reovim-storage` non-storage) downcalls (`R1b`).

use crate::fileio::upcall_exports as defs;
use crate::upcalls_l2 as decls;
use crate::value::abi_types::Exarg;
use core::ffi::c_void;

macro_rules! check_upcall_l2 {
    ($name:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = decls::$name;
            let _: $ty = defs::$name;
        };
    };
}

check_upcall_l2!(
    reovim_upcall_l2_fileio_forward_slash,
    unsafe extern "C-unwind" fn(*mut u8)
);
check_upcall_l2!(
    reovim_upcall_l2_check_timestamps,
    unsafe extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_file_pat_to_reg_pat,
    unsafe extern "C-unwind" fn(*const u8, *const u8, *mut u8, i32) -> *mut u8
);
check_upcall_l2!(
    reovim_upcall_l2_match_file_pat,
    unsafe extern "C-unwind" fn(*mut u8, *mut *mut c_void, *mut u8, *mut u8, *mut u8, i32) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_match_file_pat_list,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8, *mut u8, *mut u8, usize) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_shorten_fnames,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall_l2!(
    reovim_upcall_l2_readfile,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, i32, i32, *mut Exarg, i32, bool) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_time_differs,
    unsafe extern "C-unwind" fn(*const c_void, i64, i64) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_buf_check_timestamp,
    unsafe extern "C-unwind" fn(*mut c_void) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_prep_exarg,
    unsafe extern "C-unwind" fn(*mut Exarg, *const c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_filemess,
    unsafe extern "C-unwind" fn(*mut c_void, *const u8, *const u8)
);
check_upcall_l2!(
    reovim_upcall_l2_need_conversion,
    unsafe extern "C-unwind" fn(*const u8) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_add_quoted_fname,
    unsafe extern "C-unwind" fn(*mut u8, usize, *const c_void, *const u8)
);
check_upcall_l2!(
    reovim_upcall_l2_msg_add_lines,
    unsafe extern "C-unwind" fn(i32, i32, i64)
);
check_upcall_l2!(
    reovim_upcall_l2_buf_store_file_info,
    unsafe extern "C-unwind" fn(*mut c_void, *const c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_get_fio_flags,
    unsafe extern "C-unwind" fn(*const u8) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_modname,
    unsafe extern "C-unwind" fn(*const u8, *const u8, bool) -> *mut u8
);
check_upcall_l2!(
    reovim_upcall_l2_msg_add_fileformat,
    unsafe extern "C-unwind" fn(i32) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_set_rw_fname,
    unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_vim_rename,
    unsafe extern "C-unwind" fn(*const u8, *const u8) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_vim_tempname,
    unsafe extern "C-unwind" fn() -> *mut u8
);
