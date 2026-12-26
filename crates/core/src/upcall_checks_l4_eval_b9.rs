//! Compile-time signature checks for L4 downcalls defined in `reovim_expr::upcall_exports` (B9).
use crate::hashtab::HashTable;
use crate::value::abi_types::{OptionValue, ScriptContext};
use crate::value::expr_types::{Call, FuncExec, Function};
use crate::value::{Callback as Cb, Dict, Value as Tv};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

macro_rules! r {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: fn($($t),*) $(-> $r)? = reovim_expr::upcall_exports::$n;
    };
}
macro_rules! c {
    ($n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        c!("C-unwind" $n, ($($t),*) $(-> $r)?);
    };
    ($abi:tt $n:ident, ($($t:ty),*) $(-> $r:ty)?) => {
        const _: unsafe extern $abi fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: unsafe extern $abi fn($($t),*) $(-> $r)? = reovim_expr::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_x_isfilec_or_wc, (N) -> B);
c!(reovim_upcall_l4e_x_tv_dict2list, (*mut Tv, *mut Tv, N));
c!("Rust" reovim_upcall_l4e_x_free_function, (*mut Function));
c!(reovim_upcall_l4e_x_get_copy_id, () -> N);
c!("Rust" reovim_upcall_l4e_x_user_call_func, (U, N, *mut Tv, N, *mut Tv, *mut FuncExec) -> N);
c!(reovim_upcall_l4e_x_func_tbl_get, () -> *mut HashTable);
c!("Rust" reovim_upcall_l4e_x_get_current_funccal, () -> *mut Call);
const _: () = {
    use reovim_features::{
        ex_command::ExCommand,
        ex_eval::{
            conditionals::{ConditionalStack, LoopItems},
            pending::Return,
            upcalls,
        },
    };
    type Items = fn(&mut ExCommand<'_>, B) -> Option<Box<dyn LoopItems>>;
    const _: [Items; 2] = [
        upcalls::reovim_upcall_l4e_x_loop_items,
        reovim_expr::upcall_exports::reovim_upcall_l4e_x_loop_items,
    ];
    type Condition = fn(&mut ExCommand<'_>, B) -> Option<B>;
    const _: [Condition; 2] = [
        upcalls::reovim_upcall_l4e_x_eval_condition,
        reovim_expr::upcall_exports::reovim_upcall_l4e_x_eval_condition,
    ];
    type Text = fn(&mut ExCommand<'_>) -> *mut u8;
    const _: [Text; 2] = [
        upcalls::reovim_upcall_l4e_x_eval_string,
        reovim_expr::upcall_exports::reovim_upcall_l4e_x_eval_string,
    ];
    type DoReturn = fn(&mut ConditionalStack, Return) -> B;
    const _: [DoReturn; 2] = [
        upcalls::reovim_upcall_l4e_x_do_return,
        reovim_expr::upcall_exports::reovim_upcall_l4e_x_do_return,
    ];
};
r!(reovim_upcall_l4e_e_eval_expr, (&core::ffi::CStr) -> Option<Tv>);
r!(reovim_upcall_l4e_e_eval_argument, (&mut crate::value::ex_command::ExCommand<'_>) -> Option<Tv>);
r!(reovim_upcall_l4e_e_eval_expr_tv, (&Tv, B, &mut [Tv], usize, &mut Tv) -> B);
r!(reovim_upcall_l4e_x_get_return_cmd, (Option<&Tv>) -> Vec<u8>);
r!(reovim_upcall_l4e_x_string_of, (&Tv) -> Vec<u8>);
r!(
    reovim_upcall_l4e_x_append_lines,
    (&mut crate::value::List, &[u8])
);
r!(reovim_upcall_l4e_x_get_user_func_name, (&reovim_base::expand::Expand, N) -> *mut u8);
c!(reovim_upcall_l4e_x_set_vim_var_char, (N));
r!(reovim_upcall_l4e_x_get_user_var_name, (&reovim_base::expand::Expand, N) -> *mut u8);
r!(
    reovim_upcall_l4e_x_ex_breakadd,
    (&mut reovim_state::value::ex_command::ExCommand<'_>)
);
r!(reovim_upcall_l4e_x_dbg_check_skipped, (&mut reovim_state::value::ex_command::ExCommand<'_>) -> B);
r!(reovim_upcall_l4e_x_get_expr_name, (&reovim_base::expand::Expand, N) -> *mut u8);
r!(reovim_upcall_l4e_x_get_function_name, (&reovim_base::expand::Expand, N) -> *mut u8);
c!(reovim_upcall_l4e_x_modify_fname, (*mut u8, B, *mut usize, *mut *mut u8, *mut *mut u8, *mut usize) -> N);

// Moved from `upcall_exports_l4.rs` (state) with `value::expression`.
c!(reovim_upcall_l4e_t_chartab, () -> U);
c!(reovim_upcall_l4e_t_vim_isprintc, (N) -> B);
c!(reovim_upcall_l4e_t_vim_iswordc, (N) -> B);
c!(reovim_upcall_l4e_t_vim_iswordp, (U) -> B);
c!(reovim_upcall_l4e_t_vim_iswordp_buf, (U, V) -> B);
c!(reovim_upcall_l4e_t_ptr2cells, (U) -> N);
c!(reovim_upcall_l4e_t_char2cells, (N) -> N);
c!(reovim_upcall_l4e_t_rem_backslash, (U) -> B);
c!(reovim_upcall_l4e_t_transchar, (N, &mut [u8; 11]));
c!(reovim_upcall_l4e_t_transchar_byte_buf, (CV, N) -> *mut u8);
c!(reovim_upcall_l4e_t_trans_characters, (*mut u8, N));
c!(reovim_upcall_l4e_t_backslash_halve_save, (U) -> *mut u8);
c!(reovim_upcall_l4e_t_vim_strsize, (U) -> N);
c!(reovim_upcall_l4e_t_vim_strnsize, (U, N) -> N);
c!(reovim_upcall_l4e_t_getwhitecols_curline, () -> isize);
c!(reovim_upcall_l4e_t_buf_init_chartab, (&mut reovim_base::typed_refs::LiveBufferMut<'_>, B) -> B);
r!(reovim_upcall_l4e_t_valid_isopt, (&[u8]) -> B);
c!(reovim_upcall_l4e_t_shellescape, (U, B, B) -> *mut u8);
c!(reovim_upcall_l4e_t_strcase_save, (U, B) -> *mut u8);
c!(
    reovim_upcall_l4e_t_f_charclass,
    (V, V, *const u64, crate::unicode::Property)
);
c!(reovim_upcall_l4e_t_transstr, (U, B) -> *mut u8);
c!(reovim_upcall_l4e_t_transchar_buf, () -> *mut u8);
c!(reovim_upcall_l4e_t_chartab_init, () -> B);
c!(reovim_upcall_l4e_v_get_nr, (N) -> i64);
c!(reovim_upcall_l4e_v_get_str, (N) -> *mut u8);
c!("Rust" reovim_upcall_l4e_v_get_list, (N) -> *mut crate::value::List);
c!(reovim_upcall_l4e_v_set_nr, (N, i64));
c!(reovim_upcall_l4e_v_set_str, (N, U, isize));
c!(reovim_upcall_l4e_v_set_type, (N, N));
c!(reovim_upcall_l4e_v_set_tv, (N, *mut crate::value::Value));
c!(reovim_upcall_l4e_v_set_char, (N));
c!(reovim_upcall_l4e_v_clear, (*mut crate::hashtab::HashTable));
c!(reovim_upcall_l4e_v_diff, (U, U, U));
c!(reovim_upcall_l4e_v_patch, (U, U, U));
c!(reovim_upcall_l4e_v_charconvert, (U, U, U, U) -> N);
c!(reovim_upcall_l4e_v_get_var_value, (U) -> *mut u8);
c!(reovim_upcall_l4e_v_reset_options, ());
r!(reovim_upcall_l4e_v_heredoc, (&mut reovim_state::value::ex_command::ExCommand<'_>, usize, B) -> Option<crate::value::owned::OwnedList>);
c!(reovim_upcall_l4e_v_get_global_dict, () -> *mut crate::value::Dict);
c!(reovim_upcall_l4e_v_internal_str, (U, *mut u8));
c!("Rust" reovim_upcall_l4e_v_spell_expr, (U, *mut u8) -> *mut crate::value::List);
c!("Rust" reovim_upcall_l4e_v_spellword, (*mut crate::value::List, *mut U) -> N);
r!(reovim_upcall_l4e_p_do_unlet, (&core::ffi::CStr, B) -> B);
c!(reovim_upcall_l4e_p_var_redir_str, (U, N));
c!(reovim_upcall_l4e_p_tv_tostring, (*mut crate::value::Value, B) -> *mut u8);
r!(reovim_upcall_l4e_v_event, () -> crate::value::owned::OwnedDict);
c!(reovim_upcall_l4e_p_var_item_copy, (CV, *const crate::value::Value, *mut crate::value::Value, B, N) -> N);
c!(
    reovim_upcall_l4e_p_set_selfdict,
    (*mut crate::value::Value, *mut crate::value::Dict)
);
r!(reovim_upcall_l4e_e_cb_copy, (&Cb) -> Cb);
r!(reovim_upcall_l4e_e_cb_free, (&mut Cb));
c!(reovim_upcall_l4e_e_cb_put, (*mut Cb, *mut Tv));
c!(reovim_upcall_l4e_e_cb_call, (*mut Cb, N, *mut Tv, *mut Tv) -> B);
r!(reovim_upcall_l4e_e_cb_from_tv, (&Tv) -> Option<Cb>);
c!(reovim_upcall_l4e_e_cb_set_ref, (*mut Cb, N, *mut V, *mut V) -> B);
c!(reovim_upcall_l4e_e_string2float, (U, *mut f64) -> usize);
c!(reovim_upcall_l4e_e_tv_check_str_or_nr, (*const Tv) -> B);
c!(reovim_upcall_l4e_e_tv_dict_watcher_free, (V));
c!(
    reovim_upcall_l4e_e_tv_dict_watcher_notify,
    (*mut crate::value::Dict, U, *mut Tv, *mut Tv)
);
c!(reovim_upcall_l4e_e_tv_get_lnum, (*const Tv) -> N);
c!(reovim_upcall_l4e_e_tv_get_lnum_buf, (*const Tv, CV) -> N);
c!(reovim_upcall_l4e_e_func_equal, (*mut Tv, *mut Tv, B) -> B);
c!(
    reovim_upcall_l4e_e_init_var_dict,
    (*mut crate::value::Dict, *mut crate::value::DictItem, N)
);
c!(reovim_upcall_l4e_e_list2fpos, (*mut Tv, *mut crate::value::mbyte::Position, *mut N, *mut N, B) -> N);
c!(reovim_upcall_l4e_e_optval_as_tv, (OptionValue, B) -> Tv);
c!(reovim_upcall_l4e_e_prepare_vimvar, (N) -> Tv);
c!(reovim_upcall_l4e_e_restore_vimvar, (N, Tv));
r!(reovim_upcall_l4e_e_set_vim_var, (N, Tv));
c!(reovim_upcall_l4e_e_skip_expr, (*mut *mut u8, V) -> N);
c!(reovim_upcall_l4e_e_call_func_retlist, (CV, N, V) -> V);
c!(reovim_upcall_l4e_e_call_func_retstr, (CV, N, V) -> V);
c!(reovim_upcall_l4e_e_eval_foldexpr, (CV, V) -> N);
c!(reovim_upcall_l4e_e_eval_foldtext, (CV, V));
c!(reovim_upcall_l4e_e_eval_has_provider, (U, B) -> B);
c!(reovim_upcall_l4e_e_eval_init, ());
c!(reovim_upcall_l4e_e_eval_to_string, (V, B, B) -> V);
c!(reovim_upcall_l4e_e_eval_to_string_safe, (V, B, B) -> V);
c!(reovim_upcall_l4e_e_get_echo_hl_id, () -> N);
c!(reovim_upcall_l4e_e_last_set_msg, (ScriptContext));
c!(reovim_upcall_l4e_e_set_argv_var, (V, N));
r!(
    reovim_upcall_l4e_e_set_context_for_expr,
    (&reovim_base::expand::Expand, &core::ffi::CStr, N)
);
c!(reovim_upcall_l4e_e_timer_teardown, ());
c!(reovim_upcall_l4e_e_gc_collect, (B) -> B);
c!(reovim_upcall_l4e_e_gc_item, (*mut Tv, N, V, V) -> B);
c!(reovim_upcall_l4e_e_set_reg_var, (N));
c!(reovim_upcall_l4e_e_dump_userfunc_stats, ());
c!(reovim_upcall_l4e_e_invoke_all_defer, ());
c!(reovim_upcall_l4e_e_user_add_defer, (*mut u8, N, *mut Tv));
c!(reovim_upcall_l4e_e_user_can_add_defer, () -> B);
c!(reovim_upcall_l4e_e_user_get_scriptlocal_funcname, (*mut u8) -> *mut u8);
r!(reovim_upcall_l4e_e_func_ref, (&core::ffi::CStr));
r!(reovim_upcall_l4e_e_func_unref, (&core::ffi::CStr));
r!(reovim_upcall_l4e_x_refuses_function, (&Dict, &core::ffi::CStr) -> B);
c!(reovim_upcall_l4e_e_get_buf_arg, (*mut Tv) -> V);
c!(reovim_upcall_l4e_e_tv_get_buf, (*mut Tv, N) -> V);
c!(reovim_upcall_l4e_e_tv_get_buf_from_arg, (*mut Tv) -> V);
c!(reovim_upcall_l4e_e_execute_common, (*mut Tv, *mut Tv, N));
c!(reovim_upcall_l4e_e_eexe_mod_op, (*mut Tv, *mut Tv, U) -> N);
