//! Compile-time signature verification for all L2 (`reovim-storage` non-storage) downcalls (`R1b`).

use crate::fileio::upcall_exports as defs;
use crate::upcalls_l2 as decls;
use crate::value::abi_types::{Exarg, LinesToRead};
use core::ffi::{CStr, c_void};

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
    extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_file_pat_to_reg_pat,
    fn(&[u8]) -> Option<(std::ffi::CString, bool)>
);
check_upcall_l2!(reovim_upcall_l2_shorten_fnames, extern "C-unwind" fn(i32));
check_upcall_l2!(
    reovim_upcall_l2_buf_check_timestamp,
    extern "C-unwind" fn(*mut c_void) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_prep_exarg,
    fn(&mut Exarg, reovim_base::typed_refs::LiveBuffer<'_>)
);
type Name<'a> = Option<&'a CStr>;
type NameBytes<'a> = Option<&'a [u8]>;
type NewName = Option<Vec<u8>>;
check_upcall_l2!(
    reovim_upcall_l2_readfile,
    fn(Name<'_>, Name<'_>, LinesToRead, Option<&Exarg>, i32, bool) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_file_pattern,
    fn(&CStr, Option<usize>) -> Option<std::ffi::CString>
);
check_upcall_l2!(
    reovim_upcall_l2_match_file_list,
    fn(&CStr, Option<&CStr>, Option<&CStr>) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_filemess,
    fn(Option<reovim_base::typed_refs::LiveBuffer<'_>>, Option<&CStr>, &CStr)
);
check_upcall_l2!(
    reovim_upcall_l2_backup_name,
    fn(&[u8], &CStr, &[u8]) -> Option<std::ffi::CString>
);
check_upcall_l2!(
    reovim_upcall_l2_modname,
    fn(NameBytes<'_>, &[u8], bool) -> NewName
);
check_upcall_l2!(reovim_upcall_l2_vim_rename, fn(&CStr, &CStr) -> bool);
check_upcall_l2!(
    reovim_upcall_l2_set_rw_fname,
    fn(Option<&CStr>, Option<&CStr>) -> bool
);
check_upcall_l2!(reovim_upcall_l2_need_conversion, fn(&CStr) -> bool);
check_upcall_l2!(reovim_upcall_l2_get_fio_flags, fn(&CStr) -> i32);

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
    fn(reovim_base::typed_refs::LiveBuffer<'_>)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_mb_adjust_cursor,
    change,
    extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_msg_clr_eos,
    change,
    extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_msg_delay,
    change,
    extern "C-unwind" fn(u64, bool)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_open_lisp_indent,
    change,
    extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_readonly_warning,
    change,
    extern "C-unwind" fn()
);
check_upcall_storage!(
    reovim_upcall_l2_chg_update_changes,
    change,
    fn(reovim_base::typed_refs::LiveBuffer<'_>, i32, i64, i64)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_wait_return,
    change,
    extern "C-unwind" fn(i32)
);
check_upcall_storage!(
    reovim_upcall_l2_chg_window_redraw_line,
    change,
    extern "C-unwind" fn(*mut c_void, i32)
);
check_upcall_storage!(
    reovim_upcall_l2_undo_bt_dontwrite,
    undo,
    extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_storage!(
    reovim_upcall_l2_undo_messaging,
    undo,
    extern "C-unwind" fn() -> bool
);
check_upcall_storage!(
    reovim_upcall_l2_undo_native_list_message,
    undo,
    extern "C-unwind" fn(bool)
);
check_upcall_storage!(
    reovim_upcall_l2_undo_update_tick,
    undo,
    extern "C-unwind" fn(*mut c_void)
);

macro_rules! check_storage {
    ($defs:path; $($name:ident: $ty:ty;)*) => {
        const _: () = {
            use $defs as defs;
            use reovim_storage::upcalls as decls;
            $(
                let _: $ty = decls::$name;
                let _: $ty = defs::$name;
            )*
        };
    };
}

check_storage!(crate::upcall_exports_l2;
    reovim_upcall_l2_path_pattern:
        fn(&CStr, i32) -> Option<Box<dyn reovim_storage::upcalls::PathPattern>>;
);
check_storage!(crate::storage::undo::retired::l2_upcall_exports;
    reovim_upcall_l2_undo_native_make_directory: fn(&CStr) -> bool;
    reovim_upcall_l2_undo_os_getperm: fn(&CStr) -> i32;
    reovim_upcall_l2_undo_os_setperm: fn(&CStr, i32) -> bool;
    reovim_upcall_l2_undo_native_calendar: fn(&mut [u8], i64, &CStr) -> usize;
    reovim_upcall_l2_undo_native_summary: fn(i32, i64, bool, i32, &CStr);
    reovim_upcall_l2_undo_native_resolve: fn(&CStr) -> Option<std::ffi::CString>;
    reovim_upcall_l2_undo_native_file_group: fn(&CStr, &CStr, i32, i32);
    reovim_upcall_l2_undo_native_file_acl: fn(&CStr, &CStr);
    reovim_upcall_l2_undo_native_owner_matches: fn(&CStr, &CStr) -> bool;
    reovim_upcall_l2_undo_native_file_message:
        fn(reovim_storage::undo::file::UndoFileMessage<'_>);
);
