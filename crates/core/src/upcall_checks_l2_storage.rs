//! Compile-time signature verification for all L2 `storage` downcalls (`R1b`).

use crate::storage::upcall_exports as defs;
use crate::upcalls_l2_storage as decls;
use crate::value::abi_types::UpdateCallbacks;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut};

macro_rules! check_upcall_l2s {
    ($name:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = decls::$name;
            let _: $ty = defs::$name;
        };
    };
}

check_upcall_l2s!(reovim_upcall_l2s_buffer_reset_title, extern "C-unwind" fn());
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_empty,
    extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_check_current,
    extern "C-unwind" fn()
);
check_upcall_l2s!(
    reovim_upcall_l2s_buflist_findnr,
    extern "C-unwind" fn(i32) -> *mut c_void
);
check_upcall_l2s!(reovim_upcall_l2s_do_modelines, extern "C-unwind" fn(i32));
check_upcall_l2s!(reovim_upcall_l2s_maketitle, extern "C-unwind" fn());
check_upcall_l2s!(reovim_upcall_l2s_do_autochdir, extern "C-unwind" fn());

check_upcall_l2s!(
    reovim_upcall_l2s_change_save_format,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_change_line_marks,
    extern "C-unwind" fn(i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_change_modified,
    extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2s!(
    reovim_upcall_l2s_changed_lines,
    fn(reovim_base::typed_refs::LiveBuffer<'_>, i32, i32, i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_appended_lines_mark,
    extern "C-unwind" fn(i32, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_deleted_lines_mark,
    extern "C-unwind" fn(i32, i32)
);
check_upcall_l2s!(
    reovim_upcall_l2s_inserted_bytes,
    extern "C-unwind" fn(i32, i32, i32, i32)
);

check_upcall_l2s!(
    reovim_upcall_l2s_ml_get,
    extern "C-unwind" fn(i32) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_get_buf,
    extern "C-unwind" fn(*mut c_void, i32) -> *mut u8
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_get_buf_len,
    extern "C-unwind" fn(*mut c_void, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_delete_current,
    extern "C-unwind" fn(i32, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_increment_skip,
    extern "C-unwind" fn(&mut Position) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_decrement_skip,
    extern "C-unwind" fn(&mut Position) -> i32
);
type ReadLine<'a> = &'a mut dyn FnMut(&[u8]);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_with_line,
    fn(LiveBuffer<'_>, i32, ReadLine<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_append_current,
    fn(i32, &core::ffi::CStr) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_replace_current,
    fn(i32, &core::ffi::CStr) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_replace_buf,
    fn(&mut LiveBufferMut<'_>, i32, &core::ffi::CStr) -> bool
);
check_upcall_l2s!(reovim_upcall_l2s_ml_recover, extern "C-unwind" fn(bool));
check_upcall_l2s!(
    reovim_upcall_l2s_ml_open,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_forget_lines,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_unloaded,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_ml_loads_again,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(reovim_upcall_l2s_list_swap_files, fn());
check_upcall_l2s!(
    reovim_upcall_l2s_append_line_bytes,
    fn(LiveBuffer<'_>, i32, &mut Vec<u8>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_open_file,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_all,
    extern "C-unwind" fn(i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_set_flags,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_set_name,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_close,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_storage_update_header,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>, i32)
);
check_upcall_l2s!(reovim_upcall_l2s_ml_close_all, extern "C-unwind" fn(bool));
check_upcall_l2s!(reovim_upcall_l2s_ml_close_notmod, extern "C-unwind" fn());
check_upcall_l2s!(
    reovim_upcall_l2s_ml_sync_all,
    extern "C-unwind" fn(i32, i32, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_mf_close_file,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>, bool)
);

check_upcall_l2s!(
    reovim_upcall_l2s_undo_current_changed,
    extern "C-unwind" fn() -> bool
);
check_upcall_l2s!(reovim_upcall_l2s_undo_sync, extern "C-unwind" fn(bool));
check_upcall_l2s!(
    reovim_upcall_l2s_undo_reread,
    extern "C-unwind" fn(LiveBuffer<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_buf_is_changed,
    extern "C-unwind" fn(LiveBuffer<'_>) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_u_save,
    extern "C-unwind" fn(i32, i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_u_savesub,
    extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2s!(
    reovim_upcall_l2s_update_unload,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>, bool)
);
check_upcall_l2s!(
    reovim_upcall_l2s_update_free,
    extern "C-unwind" fn(&mut LiveBufferMut<'_>)
);
check_upcall_l2s!(
    reovim_upcall_l2s_attach_listener,
    extern "C-unwind" fn(i32, UpdateCallbacks) -> bool
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_last_title,
    fn(bool) -> Option<std::ffi::CString>
);
check_upcall_l2s!(
    reovim_upcall_l2s_buffer_change_last_title,
    fn(bool, Option<&core::ffi::CStr>) -> bool
);
check_upcall_l2s!(reovim_upcall_l2s_buffer_take_number, fn() -> (i32, bool));
check_upcall_l2s!(reovim_upcall_l2s_buffer_init_tick, fn(&LiveBufferMut<'_>));
check_upcall_l2s!(
    reovim_upcall_l2s_preserve_before_write,
    fn(&mut LiveBufferMut<'_>, bool)
);
