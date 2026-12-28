//! L4 downcalls from reovim-state into `reovim-expr` (B9).
#![allow(clippy::too_many_arguments, unused_unsafe)]
use crate::value::expr_types::{CallRef, EvalArg, FuncExec, Function};
use crate::value::expression::evaluator::{
    self as ee,
    debugger::retired as edr,
    iteration as ei, parser as ep, retired as er,
    userfunc::{self as eu, retired as eur},
    vars as evv,
};
use crate::value::expression::{self as ex, text as et};
use crate::value::{Callback as Cb, Dict, List, Value as Tv};
use crate::value::{abi_types::Exarg, ex_command::ExCommand};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

macro_rules! e {
    (safe $n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $body
        }
    };
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        e!("C-unwind" $n, ($($a: $t),*) $(-> $r)?, $body);
    };
    // The Rust ABI is for a function that names a Rust type without a fixed layout, like `List`.
    ($abi:tt $n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern $abi fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 expr link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_v_event() -> crate::value::owned::OwnedDict {
    ee::vars::event_dict()
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_l4e_x_get_copy_id() -> N {
    ee::next_copy_id()
}

e!(safe reovim_upcall_l4e_x_isfilec_or_wc, (c: N) -> B, et::reovim_vim_isfilec_or_wc(c));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_tv_dict2list(args: &[Tv], result: &mut Tv, what: N) {
    ex::tv_dict2list(args, result, what);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_clear_function(function: &Function) {
    eu::clear_function(function);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_user_call_func(
    name: &[u8],
    args: &mut [Tv],
    count: usize,
    result: &mut Tv,
    execution: &mut FuncExec,
) -> B {
    eu::call_func(name, args, count, result, execution)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_call_func_retlist(
    name: &core::ffi::CStr,
    args: &mut [Tv],
) -> Option<crate::value::owned::OwnedList> {
    ee::parser::call_for_list(name, args)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_call_func_retstr(
    name: &core::ffi::CStr,
    args: &mut [Tv],
) -> Option<std::ffi::CString> {
    ee::parser::call_for_text(name, args)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_user_add_defer(name: &core::ffi::CStr, args: &[Tv]) {
    eu::add_defer(name, args);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_scriptlocal_function_name(
    name: &core::ffi::CStr,
) -> Option<std::ffi::CString> {
    eu::scriptlocal_function_name(name)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_get_current_funccal() -> Option<CallRef> {
    eu::current_call()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_string_of(value: &Tv) -> Vec<u8> {
    ee::encode::string(value)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_append_lines(list: &mut List, bytes: &[u8]) {
    ee::encode::append_lines(list, bytes);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_eval_condition(command: &mut ExCommand<'_>, skip: B) -> Option<B> {
    ee::command_condition(command, skip)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_eval_string(command: &mut ExCommand<'_>) -> Option<std::ffi::CString> {
    ee::command_string(command)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_eval_expr(text: &core::ffi::CStr) -> Option<Tv> {
    ee::text_value(text)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_eval_argument(command: &mut ExCommand<'_>) -> Option<Tv> {
    ee::command_value(command)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_e_eval_expr_tv(
    expr: &Tv,
    want_func: B,
    args: &mut [Tv],
    argc: usize,
    ret: &mut Tv,
) -> B {
    ee::eval_expr_value(expr, want_func, args, argc, ret)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_loop_items(
    command: &mut reovim_features::ex_command::ExCommand<'_>,
    skip: bool,
) -> Option<Box<dyn reovim_features::ex_eval::conditionals::LoopItems>> {
    ei::reovim_iteration_eval(command, skip).map(|items| items as Box<_>)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_do_return(
    stack: &mut reovim_features::ex_eval::conditionals::ConditionalStack,
    from: reovim_features::ex_eval::pending::Return,
) -> bool {
    eu::reovim_user_do_return(stack, from)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_get_user_func_name(
    ctx: &reovim_base::expand::Expand,
    idx: N,
) -> *mut u8 {
    eu::reovim_user_get_user_func_name(ctx, idx)
}
e!(safe reovim_upcall_l4e_x_set_vim_var_char, (c: N), evv::set_vim_char(c));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_get_user_var_name(
    expand: &reovim_base::expand::Expand,
    idx: N,
) -> *mut u8 {
    evv::variable_completion(expand, idx)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_ex_breakadd(command: &mut ExCommand<'_>) {
    ee::debugger::ex_breakadd(command.reborrow());
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_dbg_check_skipped(command: &mut ExCommand<'_>) -> bool {
    ee::debugger::reovim_debug_check_skipped(command)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_get_expr_name(xp: &reovim_base::expand::Expand, idx: N) -> *mut u8 {
    ee::funcs_retired::get_expr_name(xp, idx)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_x_get_function_name(xp: &reovim_base::expand::Expand, idx: N) -> *mut u8 {
    ee::remaining_builtins::remaining_builtins_funcs_retired::get_function_name(xp, idx)
}

/// `vim_is_fname_char()` for the spell checker.
#[unsafe(export_name = "reovim_upcall_l3_text_fname")]
pub extern "C-unwind" fn reovim_upcall_l3_text_fname(c: i32) -> bool {
    crate::value::expression::text::retired::vim_is_fname_char(c)
}

pub use c6b::*;

/// The C6b L4 shims into `value::expression`, moved from reovim-state's `upcall_exports_l4.rs`.
mod c6b {
    use crate::value::abi_types::{OptionValue, ScriptContext};
    use core::ffi::{CStr, c_void};
    type Cb = crate::value::Callback;
    type Tv = crate::value::Value;
    type B = bool;
    type N = i32;
    type V = *mut c_void;
    type CV = *const c_void;
    type U = *const u8;

    use crate::value::expression::text::{self as et, retired as etr};
    e!(safe reovim_upcall_l4e_t_vim_isprintc, (a: N) -> B, etr::vim_isprintc(a));
    e!(safe reovim_upcall_l4e_t_vim_iswordc, (a: N) -> B, et::is_word_char(a));
    e!(reovim_upcall_l4e_t_vim_iswordp_buf, (a: U, b: V) -> B, et::reovim_vim_iswordp_buf(a, b));
    #[unsafe(export_name = "reovim_upcall_l4e_t_char2cells")]
    pub extern "C-unwind" fn reovim_upcall_l4e_t_char2cells(c: N) -> N {
        et::reovim_char2cells(c)
    }
    #[unsafe(export_name = "reovim_upcall_l4e_t_transchar")]
    pub extern "C-unwind" fn reovim_upcall_l4e_t_transchar(c: N, text: &mut [u8; 11]) {
        *text = et::transchar(c, etr::curbuf_fileformat());
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_t_trans_characters(text: &mut [u8]) {
        et::trans_characters(text);
    }
    e!(safe reovim_upcall_l4e_t_getwhitecols_curline, () -> isize, et::cursor_line_white_columns());
    #[unsafe(no_mangle)]
    pub extern "C-unwind" fn reovim_upcall_l4e_t_buf_init_chartab(
        buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
        global: B,
    ) -> B {
        et::buf_init_chartab(buffer, global)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_t_valid_isopt(text: &[u8]) -> B {
        et::valid_isopt(text)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_t_shellescape(text: &[u8], special: B, newline: B) -> Vec<u8> {
        et::shellescape(text, special, newline)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_t_strcase_save(text: &[u8], upper: B) -> Vec<u8> {
        et::strcase_bytes(text, upper)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_t_transstr(text: &[u8], untab: B) -> Vec<u8> {
        et::transstr_vec(text, untab)
    }
    use crate::value::expression::evaluator::{parser as ep2, vars as ev};
    e!(safe reovim_upcall_l4e_v_get_nr, (a: N) -> i64, ev::reovim_vars_get_number(a));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_get_list(index: N) -> *mut crate::value::List {
        ev::get_vim_var_list(index)
    }
    e!(safe reovim_upcall_l4e_v_set_nr, (a: N, b: i64), ev::set_vim_var_nr(a, b));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_set_text(index: N, text: Option<&[u8]>) {
        ev::set_vim_string(index, text);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_get_text(index: N) -> std::ffi::CString {
        ev::vim_var_text(index)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_set_tv(index: N, value: &Tv) {
        ev::set_vim_value(index, value);
    }
    e!(safe reovim_upcall_l4e_v_set_type, (a: N, b: N), ev::set_vim_type(a, b));
    e!(safe reovim_upcall_l4e_v_set_char, (a: N), ev::set_vim_char(a));
    e!(reovim_upcall_l4e_v_diff, (a: U, b: U, c: U), ev::file_expression((!a.is_null()).then(|| CStr::from_ptr(a.cast())), (!b.is_null()).then(|| CStr::from_ptr(b.cast())), (!c.is_null()).then(|| CStr::from_ptr(c.cast())), false));
    e!(reovim_upcall_l4e_v_patch, (a: U, b: U, c: U), ev::file_expression((!a.is_null()).then(|| CStr::from_ptr(a.cast())), (!b.is_null()).then(|| CStr::from_ptr(b.cast())), (!c.is_null()).then(|| CStr::from_ptr(c.cast())), true));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_charconvert(
        from: &CStr,
        to: &CStr,
        input: &CStr,
        output: &CStr,
    ) -> B {
        ev::charconvert(from, to, input, output)
    }
    e!(reovim_upcall_l4e_v_get_var_value, (a: U) -> *mut u8, ev::variable_text(CStr::from_ptr(a.cast())));
    e!(
        safe reovim_upcall_l4e_v_reset_options,
        (),
        ev::reset_option_variables()
    );
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_heredoc(
        command: &mut reovim_features::ex_command::ExCommand<'_>,
        at: usize,
        script: bool,
    ) -> Option<crate::value::owned::OwnedList> {
        ev::heredoc(command, at, script)
    }
    e!(reovim_upcall_l4e_v_get_global_dict, () -> crate::value::DictHandle, crate::value::DictHandle::new(ev::reovim_vars_get_global_dict()));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_spell_expr(
        word: &core::ffi::CStr,
        expr: &core::ffi::CStr,
    ) -> Option<crate::value::owned::OwnedList> {
        ev::spell_expr(word, expr)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_spellword(
        pair: Option<&crate::value::List>,
        word: &mut Vec<u8>,
    ) -> Option<N> {
        ev::spellword(pair, word)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_variable_text(name: &core::ffi::CStr) -> Option<std::ffi::CString> {
        ev::variable_copy(name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_v_internal_str(name: &core::ffi::CStr, text: &core::ffi::CStr) {
        ev::set_variable_text(name, text);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_p_do_unlet(name: &core::ffi::CStr, force: B) -> B {
        ep2::unlet_variable(name, force)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_p_var_redir_str(text: &[u8]) {
        ep2::var_redir_append(text);
    }
    use crate::value::expression::{self as ex, evaluator as ee};
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_return_cmd(value: Option<&crate::value::Value>) -> Vec<u8> {
        ee::userfunc::reovim_user_get_return_cmd(value)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_copy(from: &Cb) -> Cb {
        ex::callback_duplicate(from)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_mark(callback: &Cb, copy_id: i32) -> bool {
        ee::gc::mark_callback(callback, copy_id);
        false
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_p_tv_tostring(value: &Tv, quotes: bool) -> std::ffi::CString {
        ep2::typval_text(Some(value), quotes)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eval_foldexpr(
        window: reovim_state::typed_refs::LiveWindow<'_>,
    ) -> (i32, i32) {
        ep2::eval_foldexpr(window)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_gc_item(value: &Tv, copy_id: i32) {
        ee::gc::mark(value, copy_id);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_free(callback: &mut Cb) {
        ex::callback_release(callback);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_put(callback: &Cb) -> Tv {
        let mut value = Tv::default();
        ex::callback_store(callback, &mut value);
        value
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_call(callback: &Cb, args: &mut [Tv], ret: &mut Tv) -> bool {
        ee::callback_call(callback, args, ret)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_cb_from_tv(value: &Tv) -> Option<Cb> {
        ee::callback_of_value(value)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_check_str_or_nr(a: &Tv) -> B {
        ex::check_str_or_nr_val(a)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_dict_watcher_notify(
        dict: &mut crate::value::Dict,
        key: &CStr,
        new: Option<&Tv>,
        old: Option<&Tv>,
    ) {
        ex::tell_watchers(dict, key, new, old);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_get_lnum(a: &Tv) -> N {
        ex::tv_get_lnum(a)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_get_lnum_buf(
        a: &Tv,
        b: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> N {
        ex::tv_get_lnum_buf(a, b)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_list2fpos(list: &Tv) -> Option<(crate::value::mbyte::Position, N)> {
        ee::cursor::list_position(list)
    }
    e!(reovim_upcall_l4e_e_optval_as_tv, (a: OptionValue, b: B) -> Tv, ee::reovim_optval_as_tv(a, b));
    e!(safe reovim_upcall_l4e_e_prepare_vimvar, (a: N) -> Tv, ee::prepare_vim_variable(a));
    e!(safe reovim_upcall_l4e_e_restore_vimvar, (a: N, b: Tv), ee::restore_vim_variable(a, b));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_set_vim_var(index: N, value: Tv) {
        ee::set_vim_var(index, value);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_expression_length(text: &core::ffi::CStr) -> usize {
        ee::expression_length(text.into())
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eval_foldtext(
        window: reovim_base::typed_refs::LiveWindow<'_>,
    ) -> Option<crate::script::api_own::OwnedObject> {
        ep2::reovim_eval_foldtext(window)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eval_has_provider(feature: &core::ffi::CStr, throw_fast: B) -> B {
        ee::provider::provider_has(feature.to_bytes(), throw_fast)
    }
    e!(
        safe reovim_upcall_l4e_e_eval_init,
        (),
        ee::lifecycle::eval_init()
    );
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eval_to_string(
        expression: &CStr,
        join: B,
        simple: B,
    ) -> Option<std::ffi::CString> {
        ee::lifecycle::eval_to_text(expression, join, simple)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eval_to_string_safe(
        expression: &CStr,
        sandbox: B,
        simple: B,
    ) -> Option<std::ffi::CString> {
        ep2::eval_text_safe(expression, sandbox, simple)
    }
    e!(safe reovim_upcall_l4e_e_get_echo_hl_id, () -> N, ee::message::get_echo_hl_id());
    e!(safe reovim_upcall_l4e_e_last_set_msg, (a: ScriptContext), ee::message::last_set_msg(a));
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_set_argv_var(args: &[std::ffi::CString]) {
        ee::lifecycle::set_argv_var(args);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_set_context_for_expr(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
        command: N,
    ) {
        ee::completion::reovim_expression_context(xp, argument, command);
    }
    e!(
        safe reovim_upcall_l4e_e_timer_teardown,
        (),
        ee::timer::reovim_timer_teardown()
    );
    e!(safe reovim_upcall_l4e_e_gc_collect, (a: B) -> B, ee::gc::collect(a));
    e!(safe reovim_upcall_l4e_e_set_reg_var, (a: N), ep2::direct::set_reg_var(a));
    e!(
        safe reovim_upcall_l4e_e_dump_userfunc_stats,
        (),
        ee::userfunc::dump_userfunc_stats()
    );
    e!(
        safe reovim_upcall_l4e_e_invoke_all_defer,
        (),
        ee::userfunc::invoke_all_defer_native()
    );
    e!(safe reovim_upcall_l4e_e_user_can_add_defer, () -> B, ee::userfunc::reovim_user_can_add_defer());

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_func_ref(name: &core::ffi::CStr) {
        ee::userfunc::func_ref(name);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_func_unref(name: &core::ffi::CStr) {
        ee::userfunc::func_unref(name);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_p_set_selfdict(value: &mut Tv, dict: &mut crate::value::Dict) {
        ep2::set_selfdict(value, dict);
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_eexe_mod_op(a: &mut Tv, b: &Tv, op: &core::ffi::CStr) -> N {
        ex::executor::mod_op_value(a, b, op)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_refuses_function(
        dict: &crate::value::Dict,
        name: &core::ffi::CStr,
    ) -> B {
        ee::refuses_function_name(dict, name)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_get_buf_arg(
        a: &Tv,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
        ee::buffer_builtins::buffer_builtins_funcs_retired::get_buf_arg(a)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_get_buf(
        a: &Tv,
        b: N,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
        ee::buffer_builtins::buffer_builtins_funcs_retired::tv_get_buf(a, b)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_tv_get_buf_from_arg(
        a: &Tv,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>> {
        ee::buffer_builtins::buffer_builtins_funcs_retired::tv_get_buf_from_arg(a)
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_execute(args: &mut [Tv], ret: &mut Tv) {
        ee::capture::reovim_f_execute(args, ret);
    }
}

// L3 regex shims into the expression text/evaluator code.
/// `vim_isIDc()` for the regexp engine.
#[unsafe(export_name = "reovim_upcall_l3_regex_is_ident")]
pub extern "C-unwind" fn reovim_upcall_l3_regex_is_ident(c: i32) -> bool {
    crate::value::expression::text::retired::is_id_char(c)
}

/// `vim_isfilec()` for the regexp engine.
#[unsafe(export_name = "reovim_upcall_l3_regex_is_file")]
pub extern "C-unwind" fn reovim_upcall_l3_regex_is_file(c: i32) -> bool {
    crate::value::expression::text::retired::vim_isfilec(c)
}

/// # Safety
/// Evaluates a substitute funcref/partial `expr` with the groups of `found`, a `TextMatch`, returning an
/// owned NUL-terminated string (or null).
#[unsafe(export_name = "reovim_upcall_l3_regex_sub_eval_expr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_sub_eval_expr(
    expr: *mut c_void,
    found: *const c_void,
) -> *mut u8 {
    use crate::value::{List, TypedPayload, Value};
    thread_local! {
        static ACTIVE_SINGLE_MATCH: core::cell::Cell<*const c_void> =
            const { core::cell::Cell::new(core::ptr::null()) };
    }
    struct ActiveMatchGuard(*const c_void);
    impl Drop for ActiveMatchGuard {
        fn drop(&mut self) {
            ACTIVE_SINGLE_MATCH.set(self.0);
        }
    }

    /// Puts the groups of the active match in the list that the function gets.
    fn fill_groups(argument: &mut Value) {
        // SAFETY: the caller of the function set the match, and it is live until the function returns.
        let found = unsafe {
            &*ACTIVE_SINGLE_MATCH
                .get()
                .cast::<crate::regex::TextMatch<'_>>()
        };
        if let Some(list) = argument.as_list_mut() {
            for i in 0..10 {
                let text = found
                    .group(i)
                    .map_or(core::ptr::null_mut(), crate::value::duplicate_bytes);
                list.append_owned(Value::new(TypedPayload::Text(text)));
            }
        }
    }

    // SAFETY: caller guarantees `expr` is a valid `*mut Value` and `found` is a live `TextMatch`.
    unsafe {
        let _guard = ActiveMatchGuard(ACTIVE_SINGLE_MATCH.replace(found));
        let expr = &*expr.cast::<Value>();
        let mut matched = crate::value::owned::OwnedList::share(List::alloc_new(10));
        matched.lock = 2;
        let mut ret = Value::new(TypedPayload::Text(core::ptr::null_mut()));
        let mut args = [matched.as_value(), Value::new(TypedPayload::Unknown)];
        let name = expr.as_partial().map_or_else(
            || reovim_features::safe_facade::TypvalRef::from_ref(expr).as_func_name(),
            |partial| Some(partial.name()),
        );
        if let Some(name) = name {
            let mut call = FuncExec {
                last_argument: Some(fill_groups),
                partial: expr.share_partial(),
                ..FuncExec::evaluated()
            };
            let name = name.to_bytes();
            eu::call_func(name, &mut args, 1, &mut ret, &mut call);
        }
        drop(_guard);
        drop(matched);
        let out = if ret.kind == 0 {
            core::ptr::null_mut()
        } else {
            let mut buf = [0u8; 65];
            let text = ret.text(&mut buf).map(core::ffi::CStr::to_bytes);
            text.map_or(core::ptr::null_mut(), crate::value::duplicate_bytes)
        };
        ret.clear();
        out
    }
}
