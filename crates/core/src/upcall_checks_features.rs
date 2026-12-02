//! Compile-time signature verification for `reovim-features` link-time downcalls (`R1b`).

use core::ffi::c_void;
use reovim_features::upcall_exports as defs;
use reovim_state::upcalls_features as decls;

macro_rules! check_upcall_feat {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
}

check_upcall_feat!(reovim_upcall_feat_tag_free_tagfunc_option, ());
check_upcall_feat!(reovim_upcall_feat_tag_set_ref_in_tagfunc, (i32) -> bool);
check_upcall_feat!(
    reovim_upcall_feat_tag_set_buflocal_tfu_callback,
    (*mut c_void)
);
check_upcall_feat!(
    reovim_upcall_feat_tag_do_tag,
    (*mut u8, i32, i32, i32, bool)
);
check_upcall_feat!(reovim_upcall_feat_tag_freematch, ());
check_upcall_feat!(
    reovim_upcall_feat_tag_find_tags,
    (*mut u8, *mut i32, *mut *mut *mut u8, i32, i32, *mut u8) -> i32
);
check_upcall_feat!(reovim_upcall_feat_tag_get_tagfname, (*mut c_void, i32, *mut u8) -> i32);
check_upcall_feat!(reovim_upcall_feat_tag_tagname_free, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_tag_tagstack_clear_entry, (*mut c_void));
check_upcall_feat!(
    reovim_upcall_feat_tag_expand_tags,
    (bool, *mut u8, *mut i32, *mut *mut *mut u8) -> i32
);
check_upcall_feat!(
    reovim_upcall_feat_tag_get_tags,
    (*mut reovim_state::value::List, *mut u8, *mut u8) -> i32
);
check_upcall_feat!(
    reovim_upcall_feat_tag_get_tagstack,
    (*mut c_void, *mut c_void)
);
check_upcall_feat!(reovim_upcall_feat_tag_set_tagstack, (*mut c_void, *const c_void, i32) -> i32);
check_upcall_feat!(reovim_upcall_feat_tag_do_tags, (*mut c_void));

// --- F2: quickfix ---
check_upcall_feat!(reovim_upcall_feat_qf_ex_cbelow, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cbottom, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cbuffer, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cc, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cclose, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cexpr, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cfile, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cnext, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_copen, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_cwindow, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_helpgrep, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_make, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_ex_vimgrep, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_qf_age, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_qf_history, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_qf_list, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_current_entry, (*mut c_void) -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_set_ref_in_quickfix, (i32) -> bool);
check_upcall_feat!(
    reovim_upcall_feat_qf_init,
    (*mut c_void, *const u8, *mut u8, i32, *const u8, *mut u8) -> i32
);
check_upcall_feat!(reovim_upcall_feat_qf_resize_stack, (i32));
check_upcall_feat!(reovim_upcall_feat_qf_ll_resize_stack, (*mut c_void, i32));
check_upcall_feat!(reovim_upcall_feat_qf_jump, (*mut c_void, i32, i32, i32));
check_upcall_feat!(reovim_upcall_feat_qf_stack_get_bufnr, () -> i32);
check_upcall_feat!(
    reovim_upcall_feat_qf_copy_loclist_stack,
    (*mut c_void, *mut c_void)
);
check_upcall_feat!(reovim_upcall_feat_qf_free_all, (*mut c_void));
check_upcall_feat!(reovim_upcall_feat_qf_view_result, (bool));
check_upcall_feat!(reovim_upcall_feat_qf_get_cur_idx, (*mut c_void) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_get_cur_valid_idx, (*mut c_void) -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_get_valid_size, (*mut c_void) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_get_size, (*mut c_void) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_grep_internal, (i32) -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_init_stack, ());
check_upcall_feat!(
    reovim_upcall_feat_qf_mark_adjust,
    (*mut c_void, *mut c_void, i32, i32, i32, i32) -> bool
);

/// Fold downcalls are defined at the `reovim-features` crate root.
macro_rules! check_upcall_l2_features {
    ($name:ident, $ty:ty) => {
        const _: () = {
            let _: $ty = reovim_state::upcalls_l2::$name;
            let _: $ty = reovim_features::$name;
        };
    };
}
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_expr,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_indent,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_marker,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_diff,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_syntax,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_update_all,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void)
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_new_level,
    unsafe extern "C-unwind" fn()
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_deepest_window,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void) -> i32
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_delete_tree,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void, *mut reovim_state::garray::GArray)
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_copy_state,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void, *mut core::ffi::c_void)
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_init,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void)
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_clear,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void)
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_clone,
    unsafe extern "C-unwind" fn(
        *mut reovim_state::garray::GArray,
        *mut reovim_state::garray::GArray,
    )
);
check_upcall_l2_features!(
    reovim_upcall_l2_has_folding,
    unsafe extern "C-unwind" fn(*mut core::ffi::c_void, i32, *mut i32, *mut i32) -> bool
);

/// Downcalls defined at the `reovim-features` crate root.
macro_rules! check_upcall_feat_root {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? = reovim_features::$name;
        };
    };
}
check_upcall_feat_root!(
    reovim_upcall_feat_pty_proc_init,
    (*mut c_void, *mut c_void, *mut c_void)
);
check_upcall_feat_root!(reovim_upcall_feat_os_proc_children, (i32, *mut *mut i32, *mut usize) -> i32);
check_upcall_feat_root!(reovim_upcall_feat_os_proc_running, (i32) -> bool);
check_upcall_feat_root!(reovim_upcall_feat_os_proc_tree_kill, (i32, i32) -> bool);
#[cfg(windows)]
check_upcall_feat_root!(reovim_upcall_feat_os_proc_info, (i32, *mut reovim_state::allocation::Arena) -> reovim_state::script::api_object::ApiDict);
check_upcall_feat_root!(reovim_upcall_feat_os_libcall, (*const u8, *const u8, *const u8, i32, *mut *mut u8, *mut i32) -> bool);
check_upcall_feat_root!(reovim_upcall_feat_os_get_total_mem_kib, () -> u64);
check_upcall_feat_root!(reovim_upcall_feat_os_signal_init, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_teardown, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_stop, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_reject_deadly, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_accept_deadly, ());
