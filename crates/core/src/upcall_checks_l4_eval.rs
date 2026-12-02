//! Compile-time signature checks for L4 `eval` downcalls (C6b).

use crate::value::abi_types::CommandExprAst;
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;

macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcall_exports_l4::$n;
    };
}

macro_rules! cf {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_features::upcall_exports::$n;
    };
}

cf!(reovim_upcall_l4e_ends_excmd, (N) -> N);
cf!(reovim_upcall_l4e_compl_use_pum, (B) -> B);
cf!(reovim_upcall_l4e_cmdline_last_prompt_id, () -> u32);
cf!(reovim_upcall_l4e_expand_init, (V));
cf!(reovim_upcall_l4e_init_incsearch, (V));
cf!(reovim_upcall_l4e_ui_ext_cmdline_hide, (B));
cf!(reovim_upcall_l4e_check_opt_wim, () -> N);
cf!(
    reovim_upcall_l4e_expand_generic,
    (
        U,
        V,
        V,
        *mut *mut *mut u8,
        *mut N,
        crate::options::OptionGetter,
        B
    )
);
cf!(reovim_upcall_l4e_set_ctx_wildcard, (V, U, B, V, *mut N));
cf!(reovim_upcall_l4e_gotocmdline, (B));
cf!(reovim_upcall_l4e_cmdline_edit_key, () -> *mut N);
cf!(
    reovim_upcall_l4e_globpath,
    (*mut u8, *mut u8, *mut crate::garray::GArray, N, B)
);
cf!(reovim_upcall_l4e_get_list_range, (*mut *mut u8, *mut N, *mut N) -> N);
cf!(reovim_upcall_l4e_cmdline_init, ());
cf!(reovim_upcall_l4e_ex_comclear, (V));
cf!(reovim_upcall_l4e_text_locked, () -> B);
cf!(reovim_upcall_l4e_text_locked_msg, ());
cf!(reovim_upcall_l4e_expand_one, (V, *mut u8, *mut u8, N, N) -> *mut u8);
cf!(reovim_upcall_l4e_expand_cleanup, (V));
cf!(reovim_upcall_l4e_is_in_cmdwin, () -> B);
cf!(reovim_upcall_l4e_text_or_buf_locked, () -> B);
cf!(reovim_upcall_l4e_compute_cmdrow, ());
cf!(reovim_upcall_l4e_curbuf_locked, () -> B);
cf!(reovim_upcall_l4e_cmdline_fuzzy_complete, (U) -> B);
cf!(reovim_upcall_l4e_uc_clear, (V));
c!(reovim_upcall_l4e_menu_is_separator, (U) -> B);
macro_rules! crt {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_runtime::upcall_exports::$n;
    };
}
crt!(reovim_upcall_l4e_estack_pop, ());
crt!(reovim_upcall_l4e_estack_push, (N, *mut u8, N) -> V);
crt!(reovim_upcall_l4e_dump_source_stats, ());
crt!(reovim_upcall_l4e_source_runtime_vim_lua, (*mut u8, N) -> N);
crt!(reovim_upcall_l4e_estack_sfile, (N) -> *mut u8);
crt!(reovim_upcall_l4e_expand_runtime_cmd, (*mut u8, *mut N, *mut *mut *mut u8) -> N);
crt!(reovim_upcall_l4e_expand_packadd_dir, (*mut u8, *mut N, *mut *mut *mut u8) -> N);
crt!(reovim_upcall_l4e_expand_rt_dir, (*mut u8, N, *mut N, *mut *mut *mut u8, *mut *mut u8) -> N);
crt!(reovim_upcall_l4e_set_ctx_runtime_cmd, (V, U));
crt!(reovim_upcall_l4e_runtimepath_default, (B) -> *mut u8);
crt!(reovim_upcall_l4e_do_in_runtimepath, (*mut u8, N, RtpCb, V) -> N);
crt!(reovim_upcall_l4e_do_source, (*mut u8, B, N, *mut N) -> N);
crt!(reovim_upcall_l4e_runtime_init, ());
crt!(reovim_upcall_l4e_estack_init, ());
crt!(reovim_upcall_l4e_load_plugins, ());

/// Downcalls defined at the `reovim-features` crate root (ex_eval, profile).
macro_rules! cfr {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_features::$n;
    };
}
cfr!(reovim_upcall_l4e_aborting, () -> B);
cfr!(reovim_upcall_l4e_should_abort, (N) -> B);
cfr!(reovim_upcall_l4e_cause_errthrow, (U, B, B, B, *mut B) -> B);
cfr!(reovim_upcall_l4e_enter_cleanup, (V));
cfr!(reovim_upcall_l4e_leave_cleanup, (V));
cfr!(reovim_upcall_l4e_prof_child_enter, (*mut u64));
cfr!(reovim_upcall_l4e_prof_child_exit, (*mut u64));
cfr!(reovim_upcall_l4e_time_msg, (U, *const u64));
cfr!(reovim_upcall_l4e_profile_dump, ());
cfr!(reovim_upcall_l4e_time_finish, ());
cfr!(reovim_upcall_l4e_profile_passed_limit, (u64) -> B);
cfr!(reovim_upcall_l4e_profile_passed_limit_clk, (u64, Clock) -> B);
cfr!(reovim_upcall_l4e_profile_setlimit, (i64, Clock) -> u64);
cfr!(reovim_upcall_l4e_profile_msg, (u64, *mut u8, usize) -> U);
cfr!(reovim_upcall_l4e_profile_divide, (u64, N) -> u64);
cfr!(reovim_upcall_l4e_time_init, (U, U));
cfr!(reovim_upcall_l4e_time_start, (U));

/// Downcalls defined in `reovim-eval` (version, viml parser).
macro_rules! cev {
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
cev!(
    reovim_upcall_l4e_list_in_columns,
    (*const *const u8, i32, i32)
);
