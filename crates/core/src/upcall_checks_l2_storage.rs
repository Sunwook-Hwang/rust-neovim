//! Compile-time signature verification for all L2 `storage` downcalls (`R1b`).

use crate::storage::upcall_exports as defs;
use crate::upcalls_l2_storage as decls;
use crate::value::List;
use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;

macro_rules! check_upcall_l2s {
    ($name:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = decls::$name;
            let _: $ty = defs::$name;
        };
    };
}

check_upcall_l2s!(
    reovim_upcall_l2s_buffer_type,
    unsafe extern "C-unwind" fn(*mut c_void, i32) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_init_tick,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_reset_title,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_empty,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_free_count,
    unsafe extern "C-unwind" fn() -> *mut i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_next_number,
    unsafe extern "C-unwind" fn() -> *mut i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_register,
    unsafe extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_check_current,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_last_title_value,
    unsafe extern "C-unwind" fn(bool) -> *mut *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_set_bufref,
    unsafe extern "C-unwind" fn(*mut c_void, *mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_bufref_valid,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_findnr,
    unsafe extern "C-unwind" fn(i32) -> *mut c_void
);
check_upcall_l2s!(
    reovim_upcall_l2s_do_modelines,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_bt_prompt,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_bt_help,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_bt_nofilename,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buf_ensure_loaded,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_add,
    unsafe extern "C-unwind" fn(*mut u8, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_findlnum,
    unsafe extern "C-unwind" fn(*mut c_void) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_findname_exp,
    unsafe extern "C-unwind" fn(*mut u8) -> *mut c_void
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_new,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, i32) -> *mut c_void
);
check_upcall_l2s!(reovim_upcall_l2s_maketitle, unsafe extern "C-unwind" fn());
check_upcall_l2s!(
    reovim_upcall_l2s_do_autochdir,
    unsafe extern "C-unwind" fn()
);

check_upcall_l2s!(
    reovim_upcall_l2s_change_save_format,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_change_line_marks,
    unsafe extern "C-unwind" fn(i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_change_unchanged,
    unsafe extern "C-unwind" fn(*mut c_void, bool, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_change_modified,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_changed_lines,
    unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_appended_lines_mark,
    unsafe extern "C-unwind" fn(i32, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_deleted_lines_mark,
    unsafe extern "C-unwind" fn(i32, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_inserted_bytes,
    unsafe extern "C-unwind" fn(i32, i32, i32, i32)
);

check_upcall_l2s!(
    reovim_upcall_l2s_ml_get,
    unsafe extern "C-unwind" fn(i32) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_get_buf,
    unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_get_buf_len,
    unsafe extern "C-unwind" fn(*mut c_void, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_delete_current,
    unsafe extern "C-unwind" fn(i32, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_increment_skip,
    unsafe extern "C-unwind" fn(*mut Position) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_decrement_skip,
    unsafe extern "C-unwind" fn(*mut Position) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_append_current,
    unsafe extern "C-unwind" fn(i32, *mut u8, i32, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_replace_current,
    unsafe extern "C-unwind" fn(i32, *mut u8, bool) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_replace_buf,
    unsafe extern "C-unwind" fn(*mut c_void, i32, *mut u8, bool, bool) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_recover,
    unsafe extern "C-unwind" fn(bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_open,
    unsafe extern "C-unwind" fn(*mut c_void) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_recover_names,
    unsafe extern "C-unwind" fn(*mut u8, bool, *mut List, i32, *mut *mut u8) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_open_file,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_all,
    unsafe extern "C-unwind" fn(i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_set_flags,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_set_name,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_close,
    unsafe extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_update_header,
    unsafe extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_preserve,
    unsafe extern "C-unwind" fn(*mut c_void, bool, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_percent_name,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8, *const u8) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_file_in_directory,
    unsafe extern "C-unwind" fn(*mut u8, *mut u8) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_close_all,
    unsafe extern "C-unwind" fn(bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_close_notmod,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_sync_all,
    unsafe extern "C-unwind" fn(i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_mf_close_file,
    unsafe extern "C-unwind" fn(*mut c_void, bool)
);

check_upcall_l2s!(
    reovim_upcall_l2s_undo_current_changed,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_sync,
    unsafe extern "C-unwind" fn(bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_clear,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_clear_and_free,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_unchanged,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_save_number,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_block_free,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_hash,
    unsafe extern "C-unwind" fn(*mut c_void, *mut u8)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_read_file,
    unsafe extern "C-unwind" fn(*mut u8, *const u8, *const u8)
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_write_file,
    unsafe extern "C-unwind" fn(*const u8, bool, *mut c_void, *mut u8)
);
check_upcall_l2s!(
    reovim_upcall_l2s_u_undo_and_forget,
    unsafe extern "C-unwind" fn(i32, bool) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buf_is_changed,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_undo_fmt_time,
    unsafe extern "C-unwind" fn(*mut u8, usize, i64)
);
check_upcall_l2s!(
    reovim_upcall_l2s_u_save,
    unsafe extern "C-unwind" fn(i32, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_u_savesub,
    unsafe extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_update_unload,
    unsafe extern "C-unwind" fn(*mut c_void, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_update_free,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_attach_listener,
    unsafe extern "C-unwind" fn(i32, UpdateCallbacks) -> bool
);
