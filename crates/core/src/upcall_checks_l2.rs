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
    reovim_upcall_l2_check_timestamps,
    unsafe extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_file_pat_to_reg_pat,
    unsafe extern "C-unwind" fn(*const u8, *const u8, *mut u8, i32) -> *mut u8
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
    fn(&mut Exarg, reovim_base::typed_refs::LiveBuffer<'_>)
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

/// The same for the upcalls that `crate::storage::$module` answers.
macro_rules! check_upcall_storage {
    ($name:ident, $module:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = reovim_storage::upcalls::$name;
            let _: $ty = crate::storage::$module::retired::l2_upcall_exports::$name;
        };
    };
}

check_upcall_storage!(
    reovim_upcall_l2_chg_buffer_increment_tick,
    change,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_mb_adjust_cursor,
    change,
    unsafe extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_mb_prevptr,
    change,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8) -> *mut u8
);
check_upcall_storage!(
    reovim_upcall_l2_chg_msg_clr_eos,
    change,
    unsafe extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_msg_delay,
    change,
    unsafe extern "C-unwind" fn(u64, bool)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_open_lisp_indent,
    change,
    unsafe extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_readonly_warning,
    change,
    unsafe extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_update_changes,
    change,
    unsafe extern "C-unwind" fn(*mut c_void, i32, i64, i64)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_wait_return,
    change,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_window_redraw_line,
    change,
    unsafe extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_storage!(
    reovim_upcall_l2_undo_bt_dontwrite,
    undo,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_storage!(
    reovim_upcall_l2_undo_messaging,
    undo,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_storage!(
    reovim_upcall_l2_undo_native_list_message,
    undo,
    unsafe extern "C-unwind" fn(bool)
);
check_upcall_storage!(
    reovim_upcall_l2_undo_update_tick,
    undo,
    unsafe extern "C-unwind" fn(*mut c_void)
);
