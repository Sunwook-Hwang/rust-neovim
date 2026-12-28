//! Compile-time signature checks for L4 `eval` downcalls (C6b).

use crate::value::abi_types::CommandExprAst;
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type Clock = extern "C" fn() -> u64;

macro_rules! cf {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_features::upcall_exports::$n;
    };
}

cf!(reovim_upcall_l4e_compl_use_pum, (B) -> B);
cf!(reovim_upcall_l4e_cmdline_last_prompt_id, () -> u32);
cf!(reovim_upcall_l4e_init_incsearch, (V));
cf!(reovim_upcall_l4e_ui_ext_cmdline_hide, (B));
cf!(reovim_upcall_l4e_check_opt_wim, () -> N);
cf!(reovim_upcall_l4e_cmdline_edit_key, () -> *mut N);
/// A downcall both sides declare as a safe Rust function.
macro_rules! rf {
    ($n:ident, ($($t:ty),*)) => {
        const _: fn($($t),*) = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) = reovim_features::upcall_exports::$n;
    };
}
rf!(
    reovim_upcall_l4e_globpath,
    (
        &[u8],
        &[u8],
        &mut reovim_base::found_names::FoundNames,
        N,
        B
    )
);
rf!(
    reovim_upcall_l4e_uc_clear,
    (reovim_base::buffer_store::BufferNumber)
);
macro_rules! crt {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_runtime::upcall_exports::$n;
    };
}
/// A downcall both sides declare as a safe Rust function.
macro_rules! rrt {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) $(-> $r)? = reovim_runtime::upcall_exports::$n;
    };
}
/// The same for a downcall whose definition is in `reovim-text`.
macro_rules! rtx {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = reovim_text::upcalls::$n;
    };
}
rrt!(reovim_upcall_l4e_expand_runtime_cmd, (&core::ffi::CStr) -> Option<reovim_base::found_names::FoundNames>);
rrt!(reovim_upcall_l4e_expand_packadd_dir, (&core::ffi::CStr) -> Option<reovim_base::found_names::FoundNames>);
rrt!(reovim_upcall_l4e_expand_rt_dir, (&core::ffi::CStr, N, &[&core::ffi::CStr]) -> Option<reovim_base::found_names::FoundNames>);
rrt!(
    reovim_upcall_l4e_set_ctx_runtime_cmd,
    (&reovim_base::expand::Expand, &core::ffi::CStr)
);
rrt!(reovim_upcall_l4e_runtimepath_default, (B) -> Option<Vec<u8>>);
rtx!(reovim_upcall_l4e_do_in_runtimepath, (&core::ffi::CStr, N, &mut dyn FnMut(&[&core::ffi::CStr], B)) -> N);
crt!(reovim_upcall_l4e_runtime_init, ());
crt!(reovim_upcall_l4e_load_plugins, ());

/// Downcalls defined at the `reovim-features` crate root (ex_eval, profile).
macro_rules! cfr {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_features::$n;
    };
}
/// The same for the ones with a Rust signature.
macro_rules! rfr {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) $(-> $r)? = reovim_features::$n;
    };
}
cfr!(reovim_upcall_l4e_should_abort, (N) -> B);
rfr!(reovim_upcall_l4e_cause_errthrow, (&core::ffi::CStr, B, B, B, &mut B) -> B);
cfr!(reovim_upcall_l4e_enter_cleanup, (V));
cfr!(reovim_upcall_l4e_leave_cleanup, (V));
cfr!(reovim_upcall_l4e_profile_dump, ());
cfr!(reovim_upcall_l4e_time_finish, ());
cfr!(reovim_upcall_l4e_profile_passed_limit, (u64) -> B);
cfr!(reovim_upcall_l4e_profile_setlimit, (i64, Clock) -> u64);
rfr!(
    reovim_upcall_l4e_time_init,
    (&core::ffi::CStr, &core::ffi::CStr)
);
rfr!(reovim_upcall_l4e_time_start, (&core::ffi::CStr));

/// Downcalls defined in `reovim-eval` (version, viml parser).
macro_rules! cev {
    ("Rust" $n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) $(-> $r)? = reovim_eval::upcall_exports::$n;
    };
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_eval::upcall_exports::$n;
    };
}
cev!(reovim_upcall_l4e_list_version, ());
cev!(reovim_upcall_l4e_min_vim_version, () -> N);
cev!(reovim_upcall_l4e_viml_free_ast, (CommandExprAst));
cev!(reovim_upcall_l4e_viml_parse, (V, N) -> CommandExprAst);
cev!(reovim_upcall_l4e_viml_destroy, (V));
cev!(reovim_upcall_l4e_viml_init_simple, (V, V, V));
cev!(reovim_upcall_l4e_highest_patch, () -> i32);
cev!(reovim_upcall_l4e_has_nvim_version, (*const core::ffi::c_char) -> bool);
cev!(reovim_upcall_l4e_has_vim_patch, (i32, i32) -> bool);
cev!("Rust" reovim_upcall_l4e_list_in_columns, (&[&core::ffi::CStr], i32));
