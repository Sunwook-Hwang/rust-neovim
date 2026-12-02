//! Compile-time signature checks for L4 `eval` downcalls (C6b).
use crate::value::abi_types::{
    CommandExprAst, Exarg, OptionValue, Replacement, SavedEvent, ScriptContext,
};
type Cb = crate::value::Callback;
type Tv = crate::value::Value;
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

c!(reovim_upcall_l4e_do_cmdline, (*mut u8, Option<unsafe extern "C-unwind" fn(N, V, N, B) -> *mut u8>, V, N) -> N);
c!(reovim_upcall_l4e_expand_sfile, (*mut u8) -> *mut u8);
c!(reovim_upcall_l4e_get_pressedreturn, () -> B);
c!(reovim_upcall_l4e_set_pressedreturn, (B));
c!(reovim_upcall_l4e_get_address, (*mut Exarg, *mut *mut u8, N, B, B, N, N, *mut U) -> N);
c!(reovim_upcall_l4e_append_redir, (*mut u8, usize, U, U));
c!(reovim_upcall_l4e_ex_file, (*mut Exarg));
c!(reovim_upcall_l4e_do_cmdline_cmd, (U) -> N);
c!(reovim_upcall_l4e_do_exedit, (*mut Exarg, V));
c!(reovim_upcall_l4e_ex_errmsg, (U, U) -> *mut u8);
c!(reovim_upcall_l4e_cmd_find_nextcmd, (U) -> *mut u8);
c!(reovim_upcall_l4e_cmd_check_nextcmd, (*mut u8) -> *mut u8);
c!(reovim_upcall_l4e_set_no_hlsearch, (B));
c!(reovim_upcall_l4e_cmd_sleep, (i64, B));
c!(reovim_upcall_l4e_ex_range, (U, *mut N, N) -> *mut u8);
c!(reovim_upcall_l4e_cmd_expr_locked, () -> B);
c!(reovim_upcall_l4e_parse_modifiers, (V, *mut U, V, B) -> N);
c!(reovim_upcall_l4e_parse_address, (V, *mut U, B) -> N);
c!(reovim_upcall_l4e_parse_cmdline, (*mut *mut u8, V, V, *mut U) -> B);
c!(reovim_upcall_l4e_write_rename, (*mut u8) -> N);
c!(reovim_upcall_l4e_free_findfunc_opt, ());
c!(reovim_upcall_l4e_cleanup_help_tags, (N, *mut *mut u8));
c!(reovim_upcall_l4e_excmd_get_argt, (N) -> u32);
c!(reovim_upcall_l4e_excmd_get_cmdidx, (U, usize) -> N);
c!(reovim_upcall_l4e_execute_cmd, (V, V, B) -> N);
c!(reovim_upcall_l4e_expand_argopt, (*mut u8, V, V, *mut *mut *mut u8, *mut N) -> N);
c!(reovim_upcall_l4e_expand_findfunc, (*mut u8, *mut *mut *mut u8, *mut N) -> N);
c!(reovim_upcall_l4e_find_help_tags, (U, *mut N, *mut *mut *mut u8, B) -> N);
c!(reovim_upcall_l4e_skip_cmd_arg, (*mut u8, B) -> *mut u8);
c!(reovim_upcall_l4e_undo_cmdmod, (V));
c!(reovim_upcall_l4e_write_secure, () -> B);
c!(reovim_upcall_l4e_filter_command, (*mut u8, *mut u8, *mut u8, B) -> *mut u8);
c!(reovim_upcall_l4e_cmd_autowrite_all, ());
c!(reovim_upcall_l4e_eval_filename, (*mut u8, U, *mut usize, *mut N, *mut U, *mut N, B) -> *mut u8);
c!(reovim_upcall_l4e_cmd_is_loclist, (N) -> B);
c!(reovim_upcall_l4e_ex_cd, (*mut Exarg));
c!(reovim_upcall_l4e_help_language, (*mut u8) -> *mut u8);
c!(reovim_upcall_l4e_cmd_can_abandon, (V, B) -> B);
c!(reovim_upcall_l4e_do_ecmd, (N, *mut u8, *mut u8, *mut Exarg, N, N, V) -> N);
c!(
    reovim_upcall_l4e_filter_append_redir,
    (*mut u8, usize, U, U)
);
c!(reovim_upcall_l4e_do_shell, (*mut u8, N));
c!(reovim_upcall_l4e_vimgrep_pattern, (*mut u8, *mut *mut u8, *mut N) -> *mut u8);
c!(reovim_upcall_l4e_sub_message, (B) -> B);
c!(reovim_upcall_l4e_prepare_tagpreview, (B) -> B);
c!(reovim_upcall_l4e_getfile, (N, *mut u8, *mut u8, B, N, B) -> N);
c!(reovim_upcall_l4e_sub_get_replacement, (*mut Replacement));
c!(reovim_upcall_l4e_sub_set_replacement, (Replacement));
c!(reovim_upcall_l4e_filetype_maybe_enable, ());
c!(reovim_upcall_l4e_filetype_plugin_enable, ());
#[cfg(feature = "exitfree")]
c!(reovim_upcall_l4e_free_prev_shellcmd, ());
c!(reovim_upcall_l4e_free_cd_dir, ());
c!(reovim_upcall_l4e_expr_map_locked, () -> B);
c!(reovim_upcall_l4e_separate_nextcmd, (*mut Exarg));
c!(reovim_upcall_l4e_expand_filename, (*mut Exarg, *mut *mut u8, *mut U) -> N);
c!(reovim_upcall_l4e_help_heuristic, (U, N, B) -> N);
c!(reovim_upcall_l4e_ex_close_tab, (N));
c!(reovim_upcall_l4e_cmd_dialog_changed, (V, B));
c!(reovim_upcall_l4e_ex_new_tab, ());
c!(reovim_upcall_l4e_cmd_close_terminal, (V) -> B);
c!(reovim_upcall_l4e_autowrite, (V, B) -> N);
c!(reovim_upcall_l4e_get_local_additions, ());
c!(reovim_upcall_l4e_setting_eval, (*mut u8, B, B) -> *mut u8);

c!(reovim_upcall_l4e_t_chartab, () -> U);
c!(reovim_upcall_l4e_t_getdigits_int, (*mut *mut u8, B, N) -> N);
c!(reovim_upcall_l4e_t_getdigits_int32, (*mut *mut u8, B, N) -> N);
c!(reovim_upcall_l4e_t_getdigits_long, (*mut *mut u8, B, core::ffi::c_long) -> core::ffi::c_long);
c!(reovim_upcall_l4e_t_try_getdigits, (*mut *mut u8, *mut i64) -> B);
c!(reovim_upcall_l4e_t_vim_isprintc, (N) -> B);
c!(reovim_upcall_l4e_t_vim_iswordc, (N) -> B);
c!(reovim_upcall_l4e_t_vim_iswordc_tab, (N, *const u64) -> B);
c!(reovim_upcall_l4e_t_vim_iswordp, (U) -> B);
c!(reovim_upcall_l4e_t_vim_iswordp_buf, (U, V) -> B);
c!(reovim_upcall_l4e_t_ptr2cells, (U) -> N);
c!(reovim_upcall_l4e_t_char2cells, (N) -> N);
c!(reovim_upcall_l4e_t_rem_backslash, (U) -> B);
c!(reovim_upcall_l4e_t_transchar, (N) -> *mut u8);
c!(reovim_upcall_l4e_t_transchar_byte_buf, (CV, N) -> *mut u8);
c!(reovim_upcall_l4e_t_trans_characters, (*mut u8, N));
c!(reovim_upcall_l4e_t_backslash_halve_save, (U) -> *mut u8);
c!(reovim_upcall_l4e_t_vim_strsize, (U) -> N);
c!(reovim_upcall_l4e_t_vim_strnsize, (U, N) -> N);
c!(reovim_upcall_l4e_t_getwhitecols_curline, () -> isize);
c!(reovim_upcall_l4e_t_buf_init_chartab, (V, B) -> N);
c!(reovim_upcall_l4e_t_parse_isopt, (U, V, B) -> N);
c!(reovim_upcall_l4e_t_concat_str, (U, U) -> *mut u8);
c!(reovim_upcall_l4e_t_str_foldcase, (U, N, *mut u8, N) -> *mut u8);
c!(reovim_upcall_l4e_t_shellescape, (U, B, B) -> *mut u8);
c!(reovim_upcall_l4e_t_strcase_save, (U, B) -> *mut u8);
c!(reovim_upcall_l4e_t_strrep, (U, U, U) -> *mut u8);
c!(reovim_upcall_l4e_t_tv_nr, (*mut crate::value::Value, *mut N) -> i64);
c!(reovim_upcall_l4e_t_tv_str, (*mut crate::value::Value, *mut N, *mut *mut u8) -> U);
c!(reovim_upcall_l4e_t_tv_ptr, (*mut crate::value::Value, *mut N) -> CV);
c!(reovim_upcall_l4e_t_tv_float, (*mut crate::value::Value, *mut N) -> f64);
c!(reovim_upcall_l4e_t_fmt_overflow, (U));
c!(reovim_upcall_l4e_t_parse_fmt_types, (*mut *mut U, *mut N, U, *mut crate::value::Value) -> N);
c!(
    reovim_upcall_l4e_t_f_charclass,
    (V, V, *const u64, crate::unicode::Property)
);
c!(reovim_upcall_l4e_t_byteidx_common, (V, V, B));
c!(reovim_upcall_l4e_t_strchar_common, (V, V, B));
c!(
    reovim_upcall_l4e_t_f_strwidth,
    (
        V,
        V,
        *const crate::unicode::WidthOptions,
        crate::unicode::Property,
        unsafe extern "C" fn(i32, i32, *mut i32) -> bool,
        B
    )
);
c!(reovim_upcall_l4e_t_transstr, (U, B) -> *mut u8);
c!(reovim_upcall_l4e_t_transchar_buf, () -> *mut u8);
c!(reovim_upcall_l4e_t_chartab_init, () -> B);
c!(reovim_upcall_l4e_t_f_str_builtin, (u8, V, V));

c!(reovim_upcall_l4e_v_get_nr, (N) -> i64);
c!(reovim_upcall_l4e_v_get_str, (N) -> *mut u8);
c!(reovim_upcall_l4e_v_get_list, (N) -> *mut crate::value::List);
c!(reovim_upcall_l4e_v_set_nr, (N, i64));
c!(reovim_upcall_l4e_v_set_str, (N, U, isize));
c!(reovim_upcall_l4e_v_set_type, (N, N));
c!(reovim_upcall_l4e_v_set_tv, (N, *mut crate::value::Value));
c!(reovim_upcall_l4e_v_set_char, (N));
c!(reovim_upcall_l4e_v_set_cmdarg, (V, *mut u8) -> *mut u8);
c!(reovim_upcall_l4e_v_clear, (*mut crate::hashtab::HashTable));
c!(reovim_upcall_l4e_v_unref_dict, (*mut crate::value::Dict));
c!(reovim_upcall_l4e_v_diff, (U, U, U));
c!(reovim_upcall_l4e_v_patch, (U, U, U));
c!(reovim_upcall_l4e_v_charconvert, (U, U, U, U) -> N);
c!(reovim_upcall_l4e_v_get_var_value, (U) -> *mut u8);
c!(reovim_upcall_l4e_v_reset_options, ());
c!(reovim_upcall_l4e_v_heredoc, (V, *mut u8, B) -> *mut crate::value::List);
c!(reovim_upcall_l4e_v_get_global_dict, () -> *mut crate::value::Dict);
c!(reovim_upcall_l4e_v_internal_str, (U, *mut u8));
c!(reovim_upcall_l4e_v_spell_expr, (U, *mut u8) -> *mut crate::value::List);
c!(reovim_upcall_l4e_v_spellword, (*mut crate::value::List, *mut U) -> N);
c!(reovim_upcall_l4e_v_check_ro, (N, U, usize) -> B);
c!(reovim_upcall_l4e_p_do_unlet, (U, usize, B) -> N);
c!(reovim_upcall_l4e_p_var_redir_str, (U, N));
c!(
    reovim_upcall_l4e_p_f_string,
    (*mut crate::value::Value, *mut crate::value::Value)
);
c!(reovim_upcall_l4e_p_tv_tostring, (*mut crate::value::Value, B) -> *mut u8);
c!(reovim_upcall_l4e_p_encode_list_write, (V, U, usize));
c!(reovim_upcall_l4e_p_do_string_sub, (*mut u8, usize, *mut u8, *mut u8, *mut crate::value::Value, U, *mut usize) -> *mut u8);
c!(reovim_upcall_l4e_p_get_v_event, (*mut SavedEvent) -> *mut crate::value::Dict);
c!(
    reovim_upcall_l4e_p_restore_v_event,
    (*mut crate::value::Dict, *mut SavedEvent)
);
c!(reovim_upcall_l4e_p_var_item_copy, (CV, *const crate::value::Value, *mut crate::value::Value, B, N) -> N);
c!(
    reovim_upcall_l4e_p_set_selfdict,
    (*mut crate::value::Value, *mut crate::value::Dict)
);
c!(reovim_upcall_l4e_p_encode_vim_to_msgpack, (V, *mut crate::value::Value, U) -> N);

c!(reovim_upcall_l4e_e_cb_copy, (*mut Cb, *mut Cb));
c!(reovim_upcall_l4e_e_cb_free, (*mut Cb));
c!(reovim_upcall_l4e_e_cb_put, (*mut Cb, *mut Tv));
c!(reovim_upcall_l4e_e_cb_to_string, (*mut Cb, V) -> *mut u8);
c!(reovim_upcall_l4e_e_cb_call, (*mut Cb, N, *mut Tv, *mut Tv) -> B);
c!(reovim_upcall_l4e_e_cb_from_tv, (*mut Cb, *const Tv) -> B);
c!(reovim_upcall_l4e_e_cb_set_ref, (*mut Cb, N, *mut V, *mut V) -> B);
c!(reovim_upcall_l4e_e_string2float, (U, *mut f64) -> usize);
c!(reovim_upcall_l4e_e_tv_check_dict, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_e_tv_check_nonempty_str, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_e_tv_check_nonnull_dict, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_e_tv_check_str, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_e_tv_check_str_or_nr, (*const Tv) -> B);
c!(reovim_upcall_l4e_e_tv_dict_watcher_free, (V));
c!(
    reovim_upcall_l4e_e_tv_dict_watcher_notify,
    (*mut crate::value::Dict, U, *mut Tv, *mut Tv)
);
c!(reovim_upcall_l4e_e_tv_get_lnum, (*const Tv) -> N);
c!(reovim_upcall_l4e_e_tv_get_lnum_buf, (*const Tv, CV) -> N);
c!(reovim_upcall_l4e_e_eval_expr_tv, (*const Tv, B, *mut Tv, N, *mut Tv) -> N);
c!(reovim_upcall_l4e_e_func_equal, (*mut Tv, *mut Tv, B) -> B);
c!(
    reovim_upcall_l4e_e_init_var_dict,
    (*mut crate::value::Dict, *mut crate::value::DictItem, N)
);
c!(reovim_upcall_l4e_e_list2fpos, (*mut Tv, *mut crate::value::mbyte::Position, *mut N, *mut N, B) -> N);
c!(reovim_upcall_l4e_e_optval_as_tv, (OptionValue, B) -> Tv);
c!(reovim_upcall_l4e_e_partial_unref, (V));
c!(reovim_upcall_l4e_e_partial_name, (CV) -> U);
c!(reovim_upcall_l4e_e_prepare_vimvar, (N, *mut Tv));
c!(reovim_upcall_l4e_e_restore_vimvar, (N, *const Tv));
c!(
    reovim_upcall_l4e_e_set_vim_var_list,
    (N, *mut crate::value::List)
);
c!(reovim_upcall_l4e_e_skip_expr, (*mut *mut u8, V) -> N);
c!(reovim_upcall_l4e_e_valid_varname, (U) -> B);
c!(reovim_upcall_l4e_e_call_func_retlist, (CV, N, V) -> V);
c!(reovim_upcall_l4e_e_call_func_retstr, (CV, N, V) -> V);
c!(reovim_upcall_l4e_e_call_func, (U, N, *mut Tv, N, *mut Tv, V) -> N);
#[cfg(feature = "exitfree")]
#[cfg(feature = "exitfree")]
c!(reovim_upcall_l4e_e_eval_clear, ());
c!(reovim_upcall_l4e_e_eval_expr, (V, V) -> V);
c!(reovim_upcall_l4e_e_eval_foldexpr, (CV, V) -> N);
c!(reovim_upcall_l4e_e_eval_foldtext, (CV, V));
c!(reovim_upcall_l4e_e_eval_has_provider, (U, B) -> B);
c!(reovim_upcall_l4e_e_eval_init, ());
c!(reovim_upcall_l4e_e_eval_to_string, (V, B, B) -> V);
c!(reovim_upcall_l4e_e_eval_to_string_safe, (V, B, B) -> V);
c!(reovim_upcall_l4e_e_get_echo_hl_id, () -> N);
c!(reovim_upcall_l4e_e_last_set_msg, (ScriptContext));
c!(reovim_upcall_l4e_e_set_argv_var, (V, N));
c!(reovim_upcall_l4e_e_set_context_for_expr, (V, V, N));
c!(reovim_upcall_l4e_e_timer_teardown, ());
c!(reovim_upcall_l4e_e_get_copy_id, () -> N);
c!(reovim_upcall_l4e_e_gc_collect, (B) -> B);
c!(reovim_upcall_l4e_e_gc_item, (*mut Tv, N, V, V) -> B);
c!(reovim_upcall_l4e_e_set_ref_in_ht, (*mut crate::hashtab::HashTable, N, V) -> B);
c!(reovim_upcall_l4e_e_set_ref_in_list_items, (*mut crate::value::List, N, V) -> B);
c!(reovim_upcall_l4e_e_var_flavour, (U) -> N);
c!(reovim_upcall_l4e_e_var_set_global, (U, Tv));
c!(reovim_upcall_l4e_e_set_reg_var, (N));
c!(reovim_upcall_l4e_e_get_globvar_ht, () -> *mut crate::hashtab::HashTable);
c!(reovim_upcall_l4e_e_encode_tv2json, (*mut Tv, *mut usize) -> *mut u8);
c!(reovim_upcall_l4e_e_dump_userfunc_stats, ());
c!(reovim_upcall_l4e_e_invoke_all_defer, ());
c!(reovim_upcall_l4e_e_user_add_defer, (*mut u8, N, *mut Tv));
c!(reovim_upcall_l4e_e_user_can_add_defer, () -> B);
c!(reovim_upcall_l4e_e_user_get_scriptlocal_funcname, (*mut u8) -> *mut u8);
c!(reovim_upcall_l4e_e_func_ref, (*mut u8));
c!(reovim_upcall_l4e_e_func_unref, (*mut u8));
c!(reovim_upcall_l4e_e_save_funccal, (V));
c!(reovim_upcall_l4e_e_restore_funccal, ());
c!(reovim_upcall_l4e_e_get_buf_arg, (*mut Tv) -> V);
c!(reovim_upcall_l4e_e_tv_get_buf, (*mut Tv, N) -> V);
c!(reovim_upcall_l4e_e_tv_get_buf_from_arg, (*mut Tv) -> V);
c!(reovim_upcall_l4e_e_get_optional_window, (*mut Tv, N) -> *mut u8);
c!(reovim_upcall_l4e_e_execute_common, (*mut Tv, *mut Tv, N));
c!(reovim_upcall_l4e_e_eexe_mod_op, (*mut Tv, *mut Tv, U) -> N);
c!(reovim_upcall_l4e_e_value_check_lock, (N, U, usize) -> B);
c!(reovim_upcall_l4e_e_tv_check_blob, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_e_tv_check_list, (*const Tv, N) -> N);
