//! Compile-time signature checks for L4 downcalls defined in `reovim_expr::upcall_exports` (B9).
use crate::value::abi_types::ScriptContext;
use crate::value::expr_types::{CallRef, FuncExec, Function};
use crate::value::{Callback as Cb, Dict, Value as Tv};
type B = bool;
type N = i32;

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
        const _: extern $abi fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: extern $abi fn($($t),*) $(-> $r)? = reovim_expr::upcall_exports::$n;
    };
    ($n:ident, rust ($($t:ty),*) $(-> $r:ty)?) => {
        c!("C-unwind" $n, ($($t),*) $(-> $r)?);
    };
    ($abi:tt $n:ident, rust ($($t:ty),*) $(-> $r:ty)?) => {
        const _: extern $abi fn($($t),*) $(-> $r)? = crate::upcalls_l4_eval::$n;
        const _: extern $abi fn($($t),*) $(-> $r)? = reovim_expr::upcall_exports::$n;
    };
}

c!(reovim_upcall_l4e_x_isfilec_or_wc, (N) -> B);
r!(reovim_upcall_l4e_x_tv_dict2list, (&[Tv], &mut Tv, N));
r!(reovim_upcall_l4e_x_clear_function, (&Function));
c!(reovim_upcall_l4e_x_get_copy_id, () -> N);
r!(reovim_upcall_l4e_x_user_call_func, (&[u8], &mut [Tv], usize, &mut Tv, &mut FuncExec<'_>) -> B);
r!(reovim_upcall_l4e_e_call_func_retstr, (&core::ffi::CStr, &mut [Tv]) -> Option<std::ffi::CString>);
r!(reovim_upcall_l4e_e_call_func_retlist, (&core::ffi::CStr, &mut [Tv]) -> Option<crate::value::shared::OwnedList>);
r!(
    reovim_upcall_l4e_e_user_add_defer,
    (&core::ffi::CStr, &mut [Tv])
);
r!(reovim_upcall_l4e_x_get_current_funccal, () -> Option<CallRef>);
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
    type Text = fn(&mut ExCommand<'_>) -> Option<std::ffi::CString>;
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
    (&crate::value::List, &[u8])
);
r!(reovim_upcall_l4e_x_get_user_func_name, (&reovim_base::expand::Expand, N, &mut reovim_base::expand::TakeName<'_>) -> bool);
c!(reovim_upcall_l4e_x_set_vim_var_char, (N));
r!(reovim_upcall_l4e_x_get_user_var_name, (&reovim_base::expand::Expand, N, &mut reovim_base::expand::TakeName<'_>) -> bool);
r!(
    reovim_upcall_l4e_x_ex_breakadd,
    (&mut reovim_state::value::ex_command::ExCommand<'_>)
);
r!(reovim_upcall_l4e_x_dbg_check_skipped, (&mut reovim_state::value::ex_command::ExCommand<'_>) -> B);
r!(reovim_upcall_l4e_x_get_expr_name, (&reovim_base::expand::Expand, N, &mut reovim_base::expand::TakeName<'_>) -> bool);
r!(reovim_upcall_l4e_x_get_function_name, (&reovim_base::expand::Expand, N, &mut reovim_base::expand::TakeName<'_>) -> bool);

// Moved from `upcall_exports_l4.rs` (state) with `value::expression`.
c!(reovim_upcall_l4e_t_vim_isprintc, (N) -> B);
c!(reovim_upcall_l4e_t_vim_iswordc, (N) -> B);
c!(reovim_upcall_l4e_t_char2cells, (N) -> N);
c!(reovim_upcall_l4e_t_transchar, (N, &mut [u8; 11]));
r!(reovim_upcall_l4e_t_trans_characters, (&mut [u8]));
c!(reovim_upcall_l4e_t_getwhitecols_curline, () -> isize);
r!(
    reovim_upcall_l4e_t_buf_init_chartab,
    (&mut reovim_base::typed_refs::LiveBufferMut<'_>, B) -> B
);
r!(reovim_upcall_l4e_t_valid_isopt, (&[u8]) -> B);
r!(reovim_upcall_l4e_t_shellescape, (&[u8], B, B) -> Vec<u8>);
r!(reovim_upcall_l4e_t_strcase_save, (&[u8], B) -> Vec<u8>);
r!(reovim_upcall_l4e_t_transstr, (&[u8], B) -> Vec<u8>);
c!(reovim_upcall_l4e_v_get_nr, (N) -> i64);
r!(reovim_upcall_l4e_v_get_text, (N) -> std::ffi::CString);
r!(reovim_upcall_l4e_v_get_list, (N) -> Option<crate::value::shared::OwnedList>);
c!(reovim_upcall_l4e_v_set_nr, (N, i64));
r!(reovim_upcall_l4e_v_set_text, (N, Option<&[u8]>));
c!(reovim_upcall_l4e_v_set_type, (N, N));
r!(reovim_upcall_l4e_v_set_tv, (N, &Tv));
c!(reovim_upcall_l4e_v_set_char, (N));
r!(
    reovim_upcall_l4e_v_diff,
    (
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>
    )
);
r!(
    reovim_upcall_l4e_v_patch,
    (
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>,
        Option<&core::ffi::CStr>
    )
);
r!(
    reovim_upcall_l4e_v_charconvert,
    (&core::ffi::CStr, &core::ffi::CStr, &core::ffi::CStr, &core::ffi::CStr) -> B
);
c!(reovim_upcall_l4e_v_reset_options, ());
r!(reovim_upcall_l4e_v_heredoc, (&mut reovim_state::value::ex_command::ExCommand<'_>, usize, B) -> Option<crate::value::shared::OwnedList>);
r!(reovim_upcall_l4e_v_get_global_dict, () -> crate::value::shared::OwnedDict);
r!(
    reovim_upcall_l4e_v_internal_str,
    (&core::ffi::CStr, &core::ffi::CStr)
);
r!(reovim_upcall_l4e_v_variable_text, (&core::ffi::CStr) -> Option<std::ffi::CString>);
r!(reovim_upcall_l4e_v_spell_expr, (&core::ffi::CStr, &core::ffi::CStr) -> Option<crate::value::shared::OwnedList>);
r!(reovim_upcall_l4e_v_spellword, (Option<&crate::value::List>, &mut Vec<u8>) -> Option<N>);
r!(reovim_upcall_l4e_p_do_unlet, (&core::ffi::CStr, B) -> B);
r!(reovim_upcall_l4e_p_var_redir_str, (&[u8]));
r!(reovim_upcall_l4e_p_tv_tostring, (&Tv, bool) -> std::ffi::CString);
r!(reovim_upcall_l4e_v_event, () -> crate::value::shared::OwnedDict);
r!(
    reovim_upcall_l4e_p_set_selfdict,
    (&mut Tv, &crate::value::shared::OwnedDict)
);
r!(reovim_upcall_l4e_e_cb_copy, (&Cb) -> Cb);
r!(reovim_upcall_l4e_e_cb_free, (&mut Cb));
r!(reovim_upcall_l4e_e_cb_put, (&Cb) -> Tv);
r!(reovim_upcall_l4e_e_cb_call, (&Cb, &mut [Tv], &mut Tv) -> bool);
r!(reovim_upcall_l4e_e_cb_from_tv, (&Tv) -> Option<Cb>);
r!(reovim_upcall_l4e_e_cb_mark, (&Cb, i32) -> bool);
r!(reovim_upcall_l4e_e_tv_check_str_or_nr, (&Tv) -> B);
r!(
    reovim_upcall_l4e_e_tv_dict_watcher_notify,
    (
        &crate::value::shared::OwnedDict,
        &core::ffi::CStr,
        Option<&Tv>,
        Option<&Tv>
    )
);
r!(reovim_upcall_l4e_e_tv_get_lnum, (&Tv) -> N);
r!(reovim_upcall_l4e_e_tv_get_lnum_buf, (&Tv, Option<reovim_base::typed_refs::LiveBuffer<'_>>) -> N);
r!(reovim_upcall_l4e_e_list2fpos, (&Tv) -> Option<(crate::value::mbyte::Position, N)>);
r!(reovim_upcall_l4e_e_optval_as_tv, (reovim_base::options_consts::HeldValue, B) -> Tv);
r!(reovim_upcall_l4e_e_prepare_vimvar, (N) -> Tv);
r!(reovim_upcall_l4e_e_restore_vimvar, (N, Tv) -> ());
r!(reovim_upcall_l4e_e_set_vim_var, (N, Tv));
r!(reovim_upcall_l4e_e_expression_length, (&core::ffi::CStr) -> usize);
r!(reovim_upcall_l4e_e_eval_foldexpr, (crate::typed_refs::LiveWindow<'_>) -> (i32, i32));
r!(reovim_upcall_l4e_e_eval_foldtext, (reovim_base::typed_refs::LiveWindow<'_>) -> Option<crate::script::api_own::OwnedObject>);
r!(reovim_upcall_l4e_e_eval_has_provider, (&core::ffi::CStr, B) -> B);
c!(reovim_upcall_l4e_e_eval_init, ());
r!(reovim_upcall_l4e_e_eval_to_string, (&core::ffi::CStr, B, B) -> Option<reovim_base::heap_text::HeapText>);
r!(reovim_upcall_l4e_e_eval_to_string_safe, (&core::ffi::CStr, B, B) -> Option<std::ffi::CString>);
c!(reovim_upcall_l4e_e_get_echo_hl_id, () -> N);
c!(reovim_upcall_l4e_e_last_set_msg, (ScriptContext));
r!(reovim_upcall_l4e_e_set_argv_var, (&[std::ffi::CString]));
r!(
    reovim_upcall_l4e_e_set_context_for_expr,
    (&reovim_base::expand::Expand, &core::ffi::CStr, N)
);
c!(reovim_upcall_l4e_e_timer_teardown, ());
c!(reovim_upcall_l4e_e_gc_collect, (B) -> B);
r!(reovim_upcall_l4e_e_gc_item, (&Tv, i32));
c!(reovim_upcall_l4e_e_set_reg_var, (N));
c!(reovim_upcall_l4e_e_dump_userfunc_stats, ());
c!(reovim_upcall_l4e_e_invoke_all_defer, ());
c!(reovim_upcall_l4e_e_user_can_add_defer, () -> B);
r!(reovim_upcall_l4e_e_scriptlocal_function_name, (&core::ffi::CStr) -> Option<std::ffi::CString>);
r!(reovim_upcall_l4e_e_func_ref, (&core::ffi::CStr));
r!(reovim_upcall_l4e_e_func_unref, (&core::ffi::CStr));
r!(reovim_upcall_l4e_x_refuses_function, (&Dict, &core::ffi::CStr) -> B);
r!(reovim_upcall_l4e_e_get_buf_arg, (&Tv) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>);
r!(reovim_upcall_l4e_e_tv_get_buf, (&Tv, N) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>);
r!(reovim_upcall_l4e_e_tv_get_buf_from_arg, (&Tv) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>);
r!(reovim_upcall_l4e_e_execute, (&mut [Tv], &mut Tv));
r!(reovim_upcall_l4e_e_eexe_mod_op, (&mut Tv, &Tv, &core::ffi::CStr) -> N);
