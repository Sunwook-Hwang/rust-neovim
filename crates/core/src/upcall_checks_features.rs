//! Compile-time signature verification for `reovim-features` link-time downcalls (`R1b`).

use core::ffi::c_void;
use reovim_features::upcall_exports as defs;
use reovim_state::upcalls_features as decls;

macro_rules! check_upcall_feat {
    ($name:ident, ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) -> $ret = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?) -> $ret:ty) => {
        const _: () = {
            let _: fn($($arg),*) -> $ret = decls::$name;
            let _: fn($($arg),*) -> $ret = defs::$name;
        };
    };
    ($name:ident, rust ($($arg:ty),* $(,)?)) => {
        const _: () = {
            let _: fn($($arg),*) = decls::$name;
            let _: fn($($arg),*) = defs::$name;
        };
    };
}

const _: () = {
    type Tagstack =
        fn(reovim_base::typed_refs::LiveWindow<'_>, &reovim_state::value::Dict, i32) -> i32;
    let _: fn(&core::ffi::CStr, i32, i32, i32, bool) = decls::reovim_upcall_feat_tag_do_tag;
    let _: fn(&core::ffi::CStr, i32, i32, i32, bool) = defs::reovim_upcall_feat_tag_do_tag;
    let _: fn(reovim_base::typed_refs::LiveWindow<'_>, &mut reovim_state::value::Dict) =
        decls::reovim_upcall_feat_tag_get_tagstack;
    let _: fn(reovim_base::typed_refs::LiveWindow<'_>, &mut reovim_state::value::Dict) =
        defs::reovim_upcall_feat_tag_get_tagstack;
    let _: Tagstack = decls::reovim_upcall_feat_tag_set_tagstack;
    let _: Tagstack = defs::reovim_upcall_feat_tag_set_tagstack;
};
check_upcall_feat!(reovim_upcall_feat_tag_freematch, ());
const _: () = {
    let _: fn() -> Vec<std::ffi::CString> = decls::reovim_upcall_feat_tag_files;
    let _: fn() -> Vec<std::ffi::CString> = defs::reovim_upcall_feat_tag_files;
    let _: fn(bool, &core::ffi::CStr) -> Option<reovim_base::found_names::FoundNames> =
        decls::reovim_upcall_feat_tag_expand_tags;
    let _: fn(bool, &core::ffi::CStr) -> Option<reovim_base::found_names::FoundNames> =
        defs::reovim_upcall_feat_tag_expand_tags;
};
const _: () = {
    let _: fn(&core::ffi::CStr, i32, i32) -> Option<reovim_base::found_names::FoundNames> =
        decls::reovim_upcall_feat_tag_complete_tags;
    let _: fn(&core::ffi::CStr, i32, i32) -> Option<reovim_base::found_names::FoundNames> =
        defs::reovim_upcall_feat_tag_complete_tags;
    let _: fn(&mut reovim_state::value::List, &core::ffi::CStr, Option<&core::ffi::CStr>) =
        decls::reovim_upcall_feat_tag_get_tags;
    let _: fn(&mut reovim_state::value::List, &core::ffi::CStr, Option<&core::ffi::CStr>) =
        defs::reovim_upcall_feat_tag_get_tags;
};
check_upcall_feat!(reovim_upcall_feat_tag_do_tags, (*mut c_void));

// --- F2: quickfix ---
check_upcall_feat!(
    reovim_upcall_feat_qf_current_entry,
    rust(reovim_state::typed_refs::LiveWindow<'_>) -> i32
);
check_upcall_feat!(reovim_upcall_feat_qf_set_ref_in_quickfix, (i32) -> bool);
check_upcall_feat!(reovim_upcall_feat_qf_init, () -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_resize_stack, (i32));
check_upcall_feat!(
    reovim_upcall_feat_qf_ll_resize_stack,
    rust(reovim_state::typed_refs::LiveWindow<'_>, i32)
);
check_upcall_feat!(reovim_upcall_feat_qf_jump, (i32, i32, i32));
check_upcall_feat!(reovim_upcall_feat_qf_stack_get_bufnr, () -> i32);
const _: fn(
    reovim_state::typed_refs::LiveWindow<'_>,
    &mut reovim_state::typed_refs::LiveWindowMut<'_>,
) = reovim_state::upcalls_features::reovim_upcall_feat_qf_copy_loclist_stack;
const _: fn(&mut reovim_state::typed_refs::LiveWindowMut<'_>) =
    reovim_state::upcalls_features::reovim_upcall_feat_qf_free_window;
check_upcall_feat!(reovim_upcall_feat_qf_view_result, (bool));
check_upcall_feat!(reovim_upcall_feat_qf_get_cur_idx, (i32) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_get_cur_valid_idx, (i32) -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_get_valid_size, (i32) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_get_size, (i32) -> usize);
check_upcall_feat!(reovim_upcall_feat_qf_grep_internal, (i32) -> i32);
check_upcall_feat!(reovim_upcall_feat_qf_init_stack, ());
check_upcall_feat!(
    reovim_upcall_feat_qf_mark_adjust,
    rust(
        reovim_state::typed_refs::LiveBuffer<'_>,
        Option<reovim_state::typed_refs::LiveWindow<'_>>,
        i32,
        i32,
        i32,
        i32,
    ) -> bool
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
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_indent,
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_marker,
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_diff,
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_method_syntax,
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> bool
);
check_upcall_l2_features!(
    reovim_upcall_l2_fold_update_all,
    fn(&mut reovim_state::typed_refs::LiveWindowMut<'_>)
);
check_upcall_l2_features!(reovim_upcall_l2_fold_new_level, extern "C-unwind" fn());
check_upcall_l2_features!(
    reovim_upcall_l2_fold_deepest_window,
    fn(reovim_state::typed_refs::LiveWindow<'_>) -> i32
);

/// Downcalls defined at the `reovim-features` crate root.
macro_rules! check_upcall_feat_root {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: extern "C-unwind" fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: extern "C-unwind" fn($($arg),*) $(-> $ret)? = reovim_features::$name;
        };
    };
}
const _: () = {
    use reovim_state::event::proc::{PtyStart, StartedPty};
    let _: fn(&PtyStart<'_>) -> Result<StartedPty, i32> = decls::reovim_upcall_feat_pty_spawn;
    let _: fn(&PtyStart<'_>) -> Result<StartedPty, i32> =
        reovim_features::reovim_upcall_feat_pty_spawn;
};
const _: () = {
    let _: fn(i32) -> (i32, Vec<i32>) = decls::reovim_upcall_feat_os_proc_children;
    let _: fn(i32) -> (i32, Vec<i32>) = reovim_features::reovim_upcall_feat_os_proc_children;
};
check_upcall_feat_root!(reovim_upcall_feat_os_proc_running, (i32) -> bool);
check_upcall_feat_root!(reovim_upcall_feat_os_proc_tree_kill, (reovim_state::event::proc::ChildPid, i32) -> bool);
#[cfg(windows)]
check_upcall_feat_root!(reovim_upcall_feat_os_proc_info, (i32, Option<&mut reovim_state::allocation::Arena>) -> reovim_state::script::api_object::ApiDict);
const _: () = {
    type LibcallFn = fn(
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>,
        i32,
        bool,
    ) -> Option<reovim_state::os_libcall::LibcallValue>;
    let _: LibcallFn = decls::reovim_upcall_feat_os_libcall;
    let _: LibcallFn = reovim_features::reovim_upcall_feat_os_libcall;
};
check_upcall_feat_root!(reovim_upcall_feat_os_get_total_mem_kib, () -> u64);
check_upcall_feat_root!(reovim_upcall_feat_os_signal_init, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_teardown, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_stop, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_reject_deadly, ());
check_upcall_feat_root!(reovim_upcall_feat_os_signal_accept_deadly, ());
