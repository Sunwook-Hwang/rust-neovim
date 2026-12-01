//! Compile-time signature verification for all L2 (`reovim-storage` non-storage) downcalls (`R1b`).

use crate::fileio::upcall_exports as defs;
use crate::garray::GArray;
use crate::highlight::HlAttrs;
use crate::upcalls_l2 as decls;
use crate::value::List;
use crate::value::abi_types::Exarg;
use core::ffi::{c_char, c_void};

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

check_upcall_l2!(
    reovim_upcall_l2_diff_mode_buf,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_diff_buf_add,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_diff_buf_delete,
    unsafe extern "C-unwind" fn(*mut c_void, *mut bool, i32)
);
check_upcall_l2!(
    reovim_upcall_l2_diff_buf_adjust,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_diffanchors_changed,
    unsafe extern "C-unwind" fn(bool) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_diffopt_changed,
    unsafe extern "C-unwind" fn() -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_diffopt_horizontal,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_diffopt_closeoff,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_diffopt_hiddenoff,
    unsafe extern "C-unwind" fn() -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_diff_clear,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_diff_win_options,
    unsafe extern "C-unwind" fn(*mut c_void, bool)
);

check_upcall_l2!(
    reovim_upcall_l2_fold_method_expr,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_fold_method_indent,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_fold_method_marker,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_fold_method_diff,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_fold_method_syntax,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_fold_update_all,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_fold_new_level,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2!(
    reovim_upcall_l2_fold_deepest_window,
    unsafe extern "C-unwind" fn(*mut c_void) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_fold_delete_tree,
    unsafe extern "C-unwind" fn(*mut c_void, *mut GArray)
);
check_upcall_l2!(
    reovim_upcall_l2_fold_copy_state,
    unsafe extern "C-unwind" fn(*mut c_void, *mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_fold_init,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_fold_clear,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_fold_clone,
    unsafe extern "C-unwind" fn(*mut GArray, *mut GArray)
);
check_upcall_l2!(
    reovim_upcall_l2_has_folding,
    unsafe extern "C-unwind" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool
);

check_upcall_l2!(
    reovim_upcall_l2_hl_combine_attr,
    unsafe extern "C-unwind" fn(i32, i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_hl_invalidate_blends,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2!(
    reovim_upcall_l2_ns_hl_def,
    unsafe extern "C-unwind" fn(i32, i32, HlAttrs, i32, *mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_dump_hl_inspect_stats,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2!(
    reovim_upcall_l2_init_highlight,
    unsafe extern "C-unwind" fn(bool, bool)
);
check_upcall_l2!(
    reovim_upcall_l2_highlight_changed,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2!(
    reovim_upcall_l2_syn_check_group,
    unsafe extern "C-unwind" fn(*const u8, usize) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_group_syn_id2attr,
    unsafe extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_get_highlight_name,
    unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8
);

check_upcall_l2!(
    reovim_upcall_l2_bump_decor_provider_hl_valid,
    unsafe extern "C-unwind" fn(i32)
);
check_upcall_l2!(
    reovim_upcall_l2_decor_conceal_line,
    unsafe extern "C-unwind" fn(*mut c_void, i32, bool) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_clear_virttext,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_extmark_free_all,
    unsafe extern "C-unwind" fn(*mut c_void)
);
check_upcall_l2!(
    reovim_upcall_l2_extmark_clear,
    unsafe extern "C-unwind" fn(*mut c_void, u32, i32, i32, i32, i32) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_extmark_splice_cols,
    unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32)
);
check_upcall_l2!(
    reovim_upcall_l2_sign_set_context_in_sign_cmd,
    unsafe extern "C-unwind" fn(*mut c_void, *mut u8)
);
check_upcall_l2!(
    reovim_upcall_l2_buf_has_signs,
    unsafe extern "C-unwind" fn(*mut c_void) -> bool
);
check_upcall_l2!(
    reovim_upcall_l2_get_buffer_signs,
    unsafe extern "C-unwind" fn(*mut c_void) -> *mut List
);
check_upcall_l2!(
    reovim_upcall_l2_get_shada_parameter,
    unsafe extern "C-unwind" fn(i32) -> i32
);
check_upcall_l2!(
    reovim_upcall_l2_shada_write_file,
    unsafe extern "C-unwind" fn(*const c_char, bool) -> i32
);
