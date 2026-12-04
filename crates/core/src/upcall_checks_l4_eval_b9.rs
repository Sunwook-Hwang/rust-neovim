//! Compile-time signature checks for L4 downcalls defined in `reovim_expr::upcall_exports` (B9).
use crate::hashtab::HashTable;
use crate::value::abi_types::{ExCommand, OptionValue, SavedEvent, ScriptContext};
use crate::value::expr_types::{Call, EvalArg, FuncExec, Partial, SavedCall};
use crate::value::{Callback as Cb, Dict, List, Value as Tv};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern "C-unwind" fn($($t),*) $(-> $r)? = reovim_expr::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_x_isfilec_or_wc, (N) -> B);
c!(reovim_upcall_l4e_x_strcase_save, (U, B) -> *mut u8);
c!(reovim_upcall_l4e_x_getdigits_int, (*mut *mut u8, B, N) -> N);
c!(reovim_upcall_l4e_x_tv_check_for_string_arg, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_x_tv_check_for_number_arg, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_x_tv_check_for_string_or_number_arg, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_x_tv_check_for_dict_arg, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_x_tv_check_for_string_or_list_arg, (*const Tv, N) -> N);
c!(reovim_upcall_l4e_x_tv_dict2list, (*mut Tv, *mut Tv, N));
c!(reovim_upcall_l4e_x_get_v_event, (*mut SavedEvent) -> *mut Dict);
c!(
    reovim_upcall_l4e_x_restore_v_event,
    (*mut Dict, *mut SavedEvent)
);
c!(reovim_upcall_l4e_x_encode_tv2string, (*mut Tv, *mut usize) -> *mut u8);
c!(reovim_upcall_l4e_x_callback_call, (*mut Cb, N, *mut Tv, *mut Tv) -> B);
c!(reovim_upcall_l4e_x_partial_name, (*mut Partial) -> *mut u8);
c!(reovim_upcall_l4e_x_var_wrong_func_name, (U, B) -> B);
c!(reovim_upcall_l4e_x_global_dict, () -> *mut Dict);
c!(reovim_upcall_l4e_x_get_copy_id, () -> N);
c!(reovim_upcall_l4e_x_eval_to_number, (*mut u8, B) -> i64);
c!(reovim_upcall_l4e_x_eval_to_bool, (CV, *mut u8, *mut B, V, B, B) -> B);
c!(
    reovim_upcall_l4e_x_fill_evalarg_from_eap,
    (CV, *mut EvalArg, V, B)
);
c!(reovim_upcall_l4e_x_clear_evalarg, (CV, *mut EvalArg, V));
c!(reovim_upcall_l4e_x_eval0, (CV, *mut u8, *mut Tv, V, *mut EvalArg) -> N);
c!(reovim_upcall_l4e_x_eval_to_string_skip, (CV, *mut u8, V, B) -> *mut u8);
c!(reovim_upcall_l4e_x_iteration_eval, (CV, U, *mut B, V, *mut EvalArg) -> V);
c!(reovim_upcall_l4e_x_iteration_next, (CV, V, *mut u8) -> B);
c!(reovim_upcall_l4e_x_iteration_free, (CV, V));
c!(reovim_upcall_l4e_x_free_for_info, (V));
c!(reovim_upcall_l4e_x_user_call_func, (U, N, *mut Tv, N, *mut Tv, *mut FuncExec) -> N);
c!(reovim_upcall_l4e_x_user_get_funccal_local_ht, () -> *mut HashTable);
c!(reovim_upcall_l4e_x_func_tbl_get, () -> *mut HashTable);
c!(reovim_upcall_l4e_x_get_current_funccal, () -> *mut Call);
c!(reovim_upcall_l4e_x_do_return, (V, B, B, V) -> B);
c!(reovim_upcall_l4e_x_get_return_cmd, (V) -> *mut u8);
c!(reovim_upcall_l4e_x_get_user_func_name, (V, N) -> *mut u8);
c!(reovim_upcall_l4e_x_save_funccal, (*mut SavedCall));
c!(reovim_upcall_l4e_x_restore_funccal, ());
c!(reovim_upcall_l4e_x_set_vim_var_char, (N));
c!(reovim_upcall_l4e_x_set_vim_var_string, (N, U, isize));
c!(reovim_upcall_l4e_x_set_vim_var_list, (N, *mut List));
c!(reovim_upcall_l4e_x_set_vim_var_nr, (N, i64));
c!(reovim_upcall_l4e_x_get_user_var_name, (CV, N) -> *mut u8);
c!(reovim_upcall_l4e_x_del_menutrans_vars, ());
c!(reovim_upcall_l4e_x_ex_breakadd, (*mut ExCommand));
c!(reovim_upcall_l4e_x_dbg_check_skipped, (*mut ExCommand) -> B);
c!(reovim_upcall_l4e_x_dbg_find_breakpoint, (B, *mut u8, N) -> N);
c!(reovim_upcall_l4e_x_has_profiling, (B, *mut u8, *mut B) -> B);
c!(reovim_upcall_l4e_x_dbg_breakpoint, (*mut u8, N));
c!(reovim_upcall_l4e_x_get_expr_name, (V, N) -> *mut u8);
c!(reovim_upcall_l4e_x_get_function_name, (V, N) -> *mut u8);
c!(reovim_upcall_l4e_x_vars_new_script, (N));
c!(reovim_upcall_l4e_x_modify_fname, (*mut u8, B, *mut usize, *mut *mut u8, *mut *mut u8, *mut usize) -> N);

// Moved from `upcall_exports_l4.rs` (state) with `value::expression`.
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
