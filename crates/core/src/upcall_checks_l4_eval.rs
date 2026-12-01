//! Compile-time signature checks for L4 `eval` downcalls (C6b).
use crate::value::abi_types::CommandExprAst;
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;

macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::command::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_alist_exp, (*mut u8, *mut N, *mut *mut *mut u8, B) -> N);
c!(reovim_upcall_l4e_alist_init, (V));
c!(reovim_upcall_l4e_alist_name, (CV) -> *mut u8);
c!(reovim_upcall_l4e_alist_add, (V, *mut u8, N));
c!(reovim_upcall_l4e_alist_clear, (V));
c!(reovim_upcall_l4e_alist_unlink, (V));
c!(reovim_upcall_l4e_check_arg_idx, (V));
c!(reovim_upcall_l4e_ends_excmd, (N) -> N);
c!(reovim_upcall_l4e_compl_use_pum, (B) -> B);
c!(reovim_upcall_l4e_cmdline_last_prompt_id, () -> u32);
c!(reovim_upcall_l4e_expand_init, (V));
c!(reovim_upcall_l4e_init_incsearch, (V));
c!(reovim_upcall_l4e_ui_ext_cmdline_hide, (B));
c!(reovim_upcall_l4e_check_opt_wim, () -> N);
c!(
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
c!(reovim_upcall_l4e_set_ctx_wildcard, (V, U, B, V, *mut N));
c!(reovim_upcall_l4e_gotocmdline, (B));
c!(reovim_upcall_l4e_cmdline_edit_key, () -> *mut N);
c!(
    reovim_upcall_l4e_globpath,
    (*mut u8, *mut u8, *mut crate::garray::GArray, N, B)
);
c!(reovim_upcall_l4e_get_list_range, (*mut *mut u8, *mut N, *mut N) -> N);
c!(reovim_upcall_l4e_cmdline_init, ());
c!(reovim_upcall_l4e_ex_comclear, (V));
c!(reovim_upcall_l4e_text_locked, () -> B);
c!(reovim_upcall_l4e_text_locked_msg, ());
c!(reovim_upcall_l4e_expand_one, (V, *mut u8, *mut u8, N, N) -> *mut u8);
c!(reovim_upcall_l4e_expand_cleanup, (V));
c!(reovim_upcall_l4e_is_in_cmdwin, () -> B);
c!(reovim_upcall_l4e_text_or_buf_locked, () -> B);
c!(reovim_upcall_l4e_compute_cmdrow, ());
c!(reovim_upcall_l4e_curbuf_locked, () -> B);
c!(reovim_upcall_l4e_cmdline_fuzzy_complete, (U) -> B);
c!(reovim_upcall_l4e_uc_clear, (V));
c!(reovim_upcall_l4e_aborting, () -> B);
c!(reovim_upcall_l4e_should_abort, (N) -> B);
c!(reovim_upcall_l4e_cause_errthrow, (U, B, B, B, *mut B) -> B);
c!(reovim_upcall_l4e_enter_cleanup, (V));
c!(reovim_upcall_l4e_leave_cleanup, (V));
c!(reovim_upcall_l4e_put_eol, (V) -> N);
c!(reovim_upcall_l4e_put_line, (V, U) -> N);
c!(reovim_upcall_l4e_menu_is_separator, (U) -> B);
c!(reovim_upcall_l4e_prof_child_enter, (*mut u64));
c!(reovim_upcall_l4e_prof_child_exit, (*mut u64));
c!(reovim_upcall_l4e_time_msg, (U, *const u64));
c!(reovim_upcall_l4e_profile_dump, ());
c!(reovim_upcall_l4e_time_finish, ());
c!(reovim_upcall_l4e_profile_passed_limit, (u64) -> B);
c!(reovim_upcall_l4e_profile_passed_limit_clk, (u64, Clock) -> B);
c!(reovim_upcall_l4e_profile_setlimit, (i64, Clock) -> u64);
c!(reovim_upcall_l4e_profile_msg, (u64, *mut u8, usize) -> U);
c!(reovim_upcall_l4e_profile_divide, (u64, N) -> u64);
c!(reovim_upcall_l4e_time_init, (U, U));
c!(reovim_upcall_l4e_time_start, (U));
c!(reovim_upcall_l4e_estack_pop, ());
c!(reovim_upcall_l4e_estack_push, (N, *mut u8, N) -> V);
c!(reovim_upcall_l4e_dump_source_stats, ());
c!(reovim_upcall_l4e_source_runtime_vim_lua, (*mut u8, N) -> N);
c!(reovim_upcall_l4e_estack_sfile, (N) -> *mut u8);
c!(reovim_upcall_l4e_expand_runtime_cmd, (*mut u8, *mut N, *mut *mut *mut u8) -> N);
c!(reovim_upcall_l4e_expand_packadd_dir, (*mut u8, *mut N, *mut *mut *mut u8) -> N);
c!(reovim_upcall_l4e_expand_rt_dir, (*mut u8, N, *mut N, *mut *mut *mut u8, *mut *mut u8) -> N);
c!(reovim_upcall_l4e_set_ctx_runtime_cmd, (V, U));
c!(reovim_upcall_l4e_runtimepath_default, (B) -> *mut u8);
c!(reovim_upcall_l4e_do_in_runtimepath, (*mut u8, N, RtpCb, V) -> N);
c!(reovim_upcall_l4e_do_source, (*mut u8, B, N, *mut N) -> N);
c!(reovim_upcall_l4e_runtime_init, ());
c!(reovim_upcall_l4e_estack_init, ());
c!(reovim_upcall_l4e_load_plugins, ());
c!(reovim_upcall_l4e_list_version, ());
c!(reovim_upcall_l4e_min_vim_version, () -> N);
c!(reovim_upcall_l4e_viml_free_ast, (CommandExprAst));
c!(reovim_upcall_l4e_viml_parse, (V, N) -> CommandExprAst);
c!(reovim_upcall_l4e_viml_destroy, (V));
c!(reovim_upcall_l4e_viml_init_simple, (V, V, V));
