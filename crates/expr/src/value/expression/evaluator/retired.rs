//! Retired `eval.c` (`REOVIM_RUST_CORE`): the C file no longer compiles. Its 104 C entry
//! points (105 with `exitfree`), its file-scope state (`eval_lavars_used`, `echo_hl_id`, the
//! timer map and id, the parser recursion counters, the position result) and the fifteen host
//! tables it defined live here; `hosts.rs` holds the tables and the `static` C callbacks they
//! name. Every entry point forwards to the same Rust kernel the C wrapper called, with the same
//! host table. Checked by `tests/eval_retired_eval_verify.py`.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
pub mod hosts;
use crate::value::Value;
use crate::value::expression::evaluator::parser::ScriptContext;
use core::ffi::c_void;

/// `&reovim_evaluator_host` (the Rust table that replaced `eval/vars.c`'s).
/// Address of one of the host tables defined in `hosts.rs`, cast to the kernel's host type.
macro_rules! host {
    ($name:ident) => {
        (&raw const hosts::$name).cast()
    };
}

// C entry points of the retired file (same names and signatures as eval.h).
macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `eval.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
    };
    (safe $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// Safe C entry point of the retired `eval.c`.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
    };
    (internal $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Internal Rust entry point of the retired `eval.c`.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
    };
    (safe internal $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// Safe internal Rust entry point of the retired `eval.c`.
        #[allow(clippy::too_many_arguments)]
        pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
    };
}

thread_local! {
    /// `bool *eval_lavars_used = NULL;`
    static EVAL_LAVARS_USED: core::cell::UnsafeCell<*mut bool> =
        const { core::cell::UnsafeCell::new(core::ptr::null_mut()) };
    /// `int reovim_callback_depth = 0;` (named by `reovim_evaluator_host`).
    static REOVIM_CALLBACK_DEPTH: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(0) };
}

#[inline]
pub fn eval_lavars_used_ptr() -> *mut *mut bool {
    EVAL_LAVARS_USED.with(core::cell::UnsafeCell::get)
}

#[inline]
pub fn reovim_callback_depth_ptr() -> *mut i32 {
    REOVIM_CALLBACK_DEPTH.with(core::cell::UnsafeCell::get)
}

/// `void eval_clear(void)` (`#ifdef EXITFREE`).
///
/// # Safety
/// Same contract as the C function.
#[cfg(feature = "exitfree")]
pub extern "C-unwind" fn eval_clear() {
    crate::value::expression::evaluator::lifecycle::eval_clear();
}

/// `Object eval_foldtext(win_T *wp)`: the kernel writes the result through a pointer.
///
/// # Safety
/// Same contract as the C function.
#[allow(dead_code)]
pub unsafe extern "C-unwind" fn eval_foldtext(wp: *mut c_void) -> crate::decoration::ApiObject {
    let mut output = super::empty_api_object();
    // SAFETY: Caller guarantees `wp` is a valid `win_T*`; `output` is writable `ApiObject` storage.
    unsafe {
        crate::value::expression::evaluator::parser::reovim_eval_foldtext(
            wp.cast_const(),
            (&raw mut output).cast(),
        );
    }
    output
}

/// `static void timer_close_cb(TimeWatcher *tw, void *data)` (named by the timer host).
pub(crate) unsafe extern "C" fn timer_close_cb(watcher: *mut c_void, data: *mut c_void) {
    // SAFETY: `watcher` and `data` are the timer watcher and `TimerRecord*` from libuv close callback.
    unsafe { crate::value::expression::evaluator::timer::reovim_timer_closed(watcher, data) }
}

entry!(internal "get_v_event",get_v_event,(saved:*mut c_void)->*mut c_void,crate::value::expression::evaluator::parser::reovim_get_v_event(saved.cast()).cast());
entry!(internal "restore_v_event",restore_v_event,(event:*mut c_void, saved:*mut c_void)->(),crate::value::expression::evaluator::parser::reovim_restore_v_event(event.cast(), saved.cast()));
entry!("num_divide",num_divide,(a:i64, b:i64)->i64,crate::value::expression::reovim_num_divide(a, b));
entry!("num_modulus",num_modulus,(a:i64, b:i64)->i64,crate::value::expression::reovim_num_modulus(a, b));
entry!(safe internal "eval_init",eval_init,()->(),crate::value::expression::evaluator::lifecycle::eval_init());
entry!(internal "fill_evalarg_from_eap",fill_evalarg_from_eap,(arg:*mut c_void, command:*mut c_void, skip:bool)->(),crate::value::expression::evaluator::reovim_fill_evalarg_from_eap(arg.cast(), command.cast(), skip));
entry!(internal "eval_to_bool",eval_to_bool,(arg:*mut c_void, error:*mut c_void, command:*mut c_void, skip:bool, simple:bool)->bool,crate::value::expression::evaluator::reovim_eval_to_bool(arg.cast(), error.cast(), command.cast(), skip, simple));
entry!(internal "eval_expr_valid_arg",eval_expr_valid_arg,(tv:*const c_void)->bool,crate::value::expression::evaluator::reovim_eval_expr_valid_arg(tv.cast()));
entry!(internal "eval_expr_typval",eval_expr_typval,(expr:*const c_void, want_func:bool, argv:*mut c_void, argc:i32, ret:*mut c_void)->i32,crate::value::expression::evaluator::reovim_eval_expr_typval(expr.cast(), want_func, argv.cast(), argc, ret.cast()));
entry!(internal "eval_expr_to_bool",eval_expr_to_bool,(expr:*const c_void, error:*mut c_void)->bool,crate::value::expression::evaluator::reovim_eval_expr_to_bool(expr.cast(), error.cast()));
entry!(internal "eval_to_string_skip",eval_to_string_skip,(arg:*mut c_void, command:*mut c_void, skip:bool)->*mut c_void,crate::value::expression::evaluator::reovim_eval_to_string_skip(arg.cast(), command.cast(), skip).cast());
entry!("skip_expr",skip_expr,(arg:*mut c_void, context:*mut c_void)->i32,crate::value::expression::evaluator::reovim_skip_expr(arg.cast(), context.cast()));
entry!(internal "eval_to_string_eap",eval_to_string_eap,(arg:*mut c_void, join:bool, command:*mut c_void, simple:bool)->*mut c_void,crate::value::expression::evaluator::reovim_eval_to_string_eap(arg.cast(), join, command.cast(), simple).cast());
entry!(internal "eval_to_string",eval_to_string,(source:*mut c_void, join:bool, simple:bool)->*mut c_void,crate::value::expression::evaluator::lifecycle::eval_to_string(core::ffi::CStr::from_ptr(source.cast()), join, simple).cast());
entry!(internal "eval_to_string_safe",eval_to_string_safe,(source:*mut c_void, sandbox:bool, simple:bool)->*mut c_void,crate::value::expression::evaluator::parser::reovim_eval_to_string_safe(source.cast(), sandbox, simple).cast());
entry!(internal "eval_to_number",eval_to_number,(expr:*mut c_void, simple:bool)->i64,crate::value::expression::evaluator::reovim_eval_to_number(expr.cast(), simple));
entry!(internal "eval_expr",eval_expr,(source:*mut c_void, command:*mut c_void)->*mut c_void,crate::value::expression::evaluator::lifecycle::eval_expr(core::ffi::CStr::from_ptr(source.cast()), command.cast::<crate::value::abi_types::ExCommand>().as_mut()).cast());
entry!(internal "eval_expr_ext",eval_expr_ext,(source:*mut c_void, command:*mut c_void, simple:bool)->*mut c_void,crate::value::expression::evaluator::parser::reovim_eval_expr_ext(source.cast(), command.cast(), simple).cast());
entry!(internal "call_vim_function",call_vim_function,(name:*const c_void, argc:i32, argv:*mut c_void, ret:*mut c_void)->i32,crate::value::expression::evaluator::reovim_call_vim_function(name.cast(), argc, argv.cast(), ret.cast()));
entry!(internal "call_func_retstr",call_func_retstr,(name:*const c_void, argc:i32, args:*mut c_void)->*mut c_void,crate::value::expression::evaluator::parser::reovim_call_func_retstr(name.cast(), argc, args.cast()).cast());
entry!(internal "call_func_retlist",call_func_retlist,(name:*const c_void, argc:i32, args:*mut c_void)->*mut c_void,crate::value::expression::evaluator::parser::reovim_call_func_retlist(name.cast(), argc, args.cast()).cast());
entry!("eval_foldexpr",eval_foldexpr,(window:*const c_void, prefix:*mut c_void)->i32,crate::value::expression::evaluator::parser::reovim_eval_foldexpr(window.cast(), prefix.cast()));
entry!(internal "get_lval",get_lval,(name:*mut c_void, result:*mut c_void, lp:*mut c_void, unlet:bool, skip:bool, flags:i32, name_flags:i32)->*mut c_void,crate::value::expression::evaluator::lvalue::get_lval(name.cast(), result.cast(), lp.cast(), unlet, skip, flags, name_flags).cast());
entry!(internal "clear_lval",clear_lval,(lp:*mut c_void)->(),crate::value::expression::evaluator::lvalue::clear_lval(&mut *lp.cast()));
entry!(internal "set_var_lval",set_var_lval,(lp:*mut c_void, end:*mut c_void, result:*mut c_void, copy:bool, constant:bool, op:*const c_void)->(),crate::value::expression::evaluator::lvalue::set_var_lval(lp.cast(), end.cast(), result.cast(), copy, constant, op.cast()));
entry!(internal "eval_for_line",eval_for_line,(arg:*const c_void, error:*mut c_void, command:*mut c_void, context:*mut c_void)->*mut c_void,Box::into_raw(crate::value::expression::evaluator::iteration::reovim_iteration_eval(core::ffi::CStr::from_ptr(arg.cast()), &mut *error.cast(), command.cast::<crate::value::abi_types::ExCommand>().as_mut(), &mut *context.cast())).cast());
entry!(internal "next_for_item",next_for_item,(state:*mut c_void, arg:*mut c_void)->bool,crate::value::expression::evaluator::iteration::reovim_iteration_next(&mut *state.cast(), core::ffi::CStr::from_ptr(arg.cast())));
entry!(internal "free_for_info",free_for_info,(state:*mut c_void)->(),crate::value::expression::evaluator::iteration::reovim_iteration_free((!state.is_null()).then(|| Box::from_raw(state.cast()))));
entry!(internal "set_context_for_expression",set_context_for_expression,(xp:*mut c_void, arg:*mut c_void, command:i32)->(),crate::value::expression::evaluator::completion::reovim_expression_context(xp.cast(), arg.cast(), command));
entry!(internal "pattern_match",pattern_match,(pattern:*const c_void, text:*const c_void, ic:bool)->i32,crate::value::expression::evaluator::reovim_pattern_match(pattern.cast(), text.cast(), ic));
entry!(internal "clear_evalarg",clear_evalarg,(arg:*mut c_void, command:*mut c_void)->(),crate::value::expression::evaluator::reovim_clear_evalarg(arg.cast(), command.cast()));
entry!(internal "eval0",eval0,(arg:*mut c_void, ret:*mut c_void, command:*mut c_void, context:*mut c_void)->i32,crate::value::expression::evaluator::reovim_eval0(arg.cast(), ret.cast(), command.cast(), context.cast()));
entry!(internal "may_call_simple_func",may_call_simple_func,(arg:*const c_void, ret:*mut c_void)->i32,crate::value::expression::evaluator::reovim_may_call_simple_func(arg.cast(), ret.cast()));
entry!(internal "eval1",eval1,(arg:*mut c_void, ret:*mut c_void, context:*mut c_void)->i32,crate::value::expression::evaluator::reovim_eval1(arg.cast(), ret.cast(), context.cast()));
entry!(internal "grow_string_tv",grow_string_tv,(a:*mut c_void, s:*const c_void)->i32,crate::value::expression::reovim_grow_string_tv(a.cast(), s.cast()));
entry!("f_slice",f_slice,(args:*mut c_void, ret:*mut c_void)->(),crate::value::expression::evaluator::parser::reovim_f_slice(args.cast(), ret.cast()));
entry!(internal "eval_option",eval_option,(arg:*mut c_void, ret:*mut c_void, evaluate:bool)->i32,crate::value::expression::evaluator::parser::reovim_eval_option(arg.cast(), ret.cast(), evaluate));
entry!(internal "eval_interp_string",eval_interp_string,(arg:*mut c_void, ret:*mut c_void, evaluate:bool)->i32,crate::value::expression::evaluator::reovim_eval_interp_string(arg.cast(), ret.cast(), evaluate));
entry!(internal "partial_name",partial_name,(partial:*mut c_void)->*mut c_void,crate::value::expression::evaluator::reovim_partial_name(partial.cast()).cast());
entry!(internal "partial_unref",partial_unref,(partial:*mut c_void)->(),crate::value::expression::evaluator::reovim_partial_unref(partial.cast()));
entry!(internal "func_equal",func_equal,(a:*mut c_void, b:*mut c_void, ic:bool)->bool,crate::value::expression::evaluator::reovim_func_equal(a.cast(), b.cast(), ic));
entry!("get_copyID",get_copyID,()->i32,crate::value::expression::evaluator::reovim_get_copyID());
entry!(internal "garbage_collect",garbage_collect,(testing:bool)->bool,crate::value::expression::evaluator::gc::reovim_gc_collect(host!(reovim_gc_host), testing));
entry!(internal "set_ref_in_ht",set_ref_in_ht,(table:*mut c_void, id:i32, list:*mut c_void)->bool,crate::value::expression::evaluator::gc::reovim_gc_hash(table.cast(), id, list.cast()));
entry!(internal "set_ref_in_list_items",set_ref_in_list_items,(list:*mut c_void, id:i32, hash:*mut c_void)->bool,crate::value::expression::evaluator::gc::reovim_gc_list(list.cast(), id, hash.cast()));
entry!(internal "set_ref_in_item",set_ref_in_item,(tv:*mut c_void, id:i32, hash:*mut c_void, list:*mut c_void)->bool,crate::value::expression::evaluator::gc::reovim_gc_item(&*tv.cast(), id, hash.cast::<*mut crate::value::expression::evaluator::gc::HashStack>().as_mut(), list.cast::<*mut crate::value::expression::evaluator::gc::ListStack>().as_mut()));
entry!(internal "string2float",string2float,(s:*const c_void, output:*mut c_void)->usize,crate::value::expression::reovim_string2float(s.cast(), output.cast()));
entry!(internal "tv_to_argv",tv_to_argv,(tv:*mut c_void, command:*mut c_void, executable:*mut c_void)->*mut c_void,crate::value::expression::evaluator::system::reovim_system_argv(&*tv.cast(), command.cast::<*const u8>().as_mut(), executable.cast::<bool>().as_mut()).cast());
entry!("f_system",f_system,(args:*mut c_void, ret:*mut c_void)->(),{
    let args = args.cast::<crate::value::Value>();
    let mut argc = 0usize;
    while argc < 20 && (*args.add(argc)).kind != crate::value::UNKNOWN { argc += 1; }
    crate::value::expression::evaluator::system::reovim_system_output(core::slice::from_raw_parts_mut(args, argc), &mut *ret.cast(), false)
});
entry!("f_systemlist",f_systemlist,(args:*mut c_void, ret:*mut c_void)->(),{
    let args = args.cast::<crate::value::Value>();
    let mut argc = 0usize;
    while argc < 20 && (*args.add(argc)).kind != crate::value::UNKNOWN { argc += 1; }
    crate::value::expression::evaluator::system::reovim_system_output(core::slice::from_raw_parts_mut(args, argc), &mut *ret.cast(), true)
});
entry!(internal "callback_from_typval",callback_from_typval,(callback:*mut c_void, arg:*const c_void)->bool,crate::value::expression::evaluator::reovim_callback_from_typval(callback.cast(), arg.cast()));
entry!(safe internal "get_callback_depth",get_callback_depth,()->i32,crate::value::expression::evaluator::lifecycle::get_callback_depth());
entry!(internal "callback_call",callback_call,(callback:*mut c_void, argc:i32, argv:*mut c_void, ret:*mut c_void)->bool,crate::value::expression::evaluator::reovim_callback_call(callback.cast(), argc, argv.cast(), ret.cast()));
entry!(internal "set_ref_in_callback",set_ref_in_callback,(callback:*mut c_void, copy_id:i32, hash_stack:*mut c_void, list_stack:*mut c_void)->bool,crate::value::expression::evaluator::reovim_set_ref_in_callback(callback.cast(), copy_id, hash_stack.cast(), list_stack.cast()));
entry!(safe internal "find_timer_by_nr",find_timer_by_nr,(number:i64)->*mut c_void,crate::value::expression::evaluator::timer::reovim_timer_find(number).cast());
entry!(internal "add_timer_info",add_timer_info,(ret:*mut c_void, t:*mut c_void)->(),crate::value::expression::evaluator::timer::reovim_timer_info(&mut *ret.cast(), &mut *t.cast()));
entry!(internal "add_timer_info_all",add_timer_info_all,(ret:*mut c_void)->(),crate::value::expression::evaluator::timer::reovim_timer_info_all(&mut *ret.cast()));
entry!(internal "timer_due_cb",timer_due_cb,(watcher:*mut c_void, data:*mut c_void)->(),crate::value::expression::evaluator::timer::reovim_timer_due(watcher.cast(), data.cast()));
entry!(internal "timer_start",timer_start,(timeout:i64, repeat:i32, callback:*const c_void)->u64,crate::value::expression::evaluator::timer::reovim_timer_start(timeout, repeat, &*callback.cast()));
entry!(internal "timer_stop",timer_stop,(t:*mut c_void)->(),crate::value::expression::evaluator::timer::reovim_timer_stop(&mut *t.cast()));
entry!(safe internal "timer_stop_all",timer_stop_all,()->(),crate::value::expression::evaluator::timer::reovim_timer_stop_all());
entry!(safe "timer_teardown",timer_teardown,()->(),crate::value::expression::evaluator::timer::reovim_timer_teardown());
entry!(internal "save_tv_as_string",save_tv_as_string,(tv:*mut c_void, length:*mut c_void, endnl:bool, crlf:bool)->*mut c_void,crate::value::expression::evaluator::system::reovim_system_save_string(&*tv.cast(), &mut *length.cast(), endnl, crlf).cast());
entry!(internal "buf_byteidx_to_charidx",buf_byteidx_to_charidx,(buffer:*mut c_void, line:i32, byte:i32)->i32,crate::value::expression::evaluator::parser::reovim_buf_byteidx_to_charidx(buffer.cast(), line, byte));
entry!(internal "buf_charidx_to_byteidx",buf_charidx_to_byteidx,(buffer:*mut c_void, line:i32, character:i32)->i32,crate::value::expression::evaluator::parser::reovim_buf_charidx_to_byteidx(buffer.cast(), line, character));
entry!(internal "var2fpos",var2fpos,(tv:*const c_void, dollar:bool, number:*mut c_void, charcol:bool, window:*mut c_void)->*mut c_void,crate::value::expression::evaluator::position::reovim_var2fpos(tv.cast(), dollar, number.cast(), charcol, window.cast()).cast());
entry!(internal "list2fpos",list2fpos,(arg:*mut c_void, position:*mut c_void, number:*mut c_void, wanted:*mut c_void, charcol:bool)->i32,crate::value::expression::evaluator::reovim_list2fpos(arg.cast(), position.cast(), number.cast(), wanted.cast(), charcol));
entry!(internal "get_env_len",get_env_len,(arg:*mut c_void)->i32,crate::value::expression::reovim_get_env_len(arg.cast()));
entry!(internal "get_id_len",get_id_len,(arg:*mut c_void)->i32,crate::value::expression::reovim_get_id_len(arg.cast()));
entry!(internal "get_name_len",get_name_len,(arg:*mut c_void, alias:*mut c_void, evaluate:bool, verbose:bool)->i32,crate::value::expression::evaluator::reovim_get_name_len(arg.cast(), alias.cast(), evaluate, verbose));
entry!(internal "find_name_end",find_name_end,(arg:*const c_void, expr_start:*mut c_void, expr_end:*mut c_void, flags:i32)->*const c_void,crate::value::expression::evaluator::reovim_find_name_end(arg.cast(), expr_start.cast(), expr_end.cast(), flags).cast());
entry!(safe internal "eval_isnamec",eval_isnamec,(c:i32)->bool,crate::value::expression::reovim_eval_isnamec(c));
entry!(safe internal "eval_isnamec1",eval_isnamec1,(c:i32)->bool,crate::value::expression::reovim_eval_isnamec1(c));
entry!(safe internal "eval_isdictc",eval_isdictc,(c:i32)->bool,crate::value::expression::reovim_eval_isdictc(c));
entry!(internal "set_argv_var",set_argv_var,(argv:*mut c_void, count:i32)->(),{
    let slice = if argv.is_null() || count <= 0 { &[] } else { core::slice::from_raw_parts(argv.cast::<*mut u8>(), count as usize) };
    crate::value::expression::evaluator::lifecycle::set_argv_var(slice)
});
entry!(safe internal "is_luafunc",is_luafunc,(partial:*mut c_void)->bool,crate::value::expression::evaluator::lifecycle::is_luafunc(partial.cast()));
entry!(internal "skip_luafunc_name",skip_luafunc_name,(source:*const c_void)->*const c_void,crate::value::expression::evaluator::parser::reovim_skip_luafunc_name(source.cast()).cast());
entry!(internal "check_luafunc_name",check_luafunc_name,(source:*const c_void, paren:bool)->i32,crate::value::expression::evaluator::parser::reovim_check_luafunc_name(source.cast(), paren));
entry!(internal "char_from_string",char_from_string,(s:*const c_void, idx:i64)->*mut c_void,crate::value::expression::reovim_char_from_string(s.cast(), idx).cast());
entry!(internal "string_slice",string_slice,(s:*const c_void, first:i64, last:i64, exclusive:bool)->*mut c_void,crate::value::expression::reovim_string_slice(s.cast(), first, last, exclusive).cast());
entry!(internal "handle_subscript",handle_subscript,(arg:*mut c_void, ret:*mut c_void, context:*mut c_void, verbose:bool)->i32,crate::value::expression::evaluator::parser::reovim_handle_subscript(arg.cast(), ret.cast(), context.cast(), verbose));
entry!(internal "set_selfdict",set_selfdict,(ret:*mut c_void, dict:*mut c_void)->(),crate::value::expression::evaluator::parser::reovim_set_selfdict(ret.cast(), dict.cast()));
entry!(internal "var_item_copy",var_item_copy,(conversion:*const c_void, source:*const c_void, target:*mut c_void, deep:bool, copy_id:i32)->i32,crate::value::expression::evaluator::parser::reovim_var_item_copy(conversion.cast(), source.cast(), target.cast(), deep, copy_id));
entry!("ex_echo",ex_echo,(command:*mut c_void)->(),crate::value::expression::evaluator::message::reovim_message_echo(&mut *command.cast()));
entry!("ex_echohl",ex_echohl,(command:*mut c_void)->(),crate::value::expression::evaluator::message::reovim_message_highlight(&*command.cast()));
entry!(safe internal "get_echo_hl_id",get_echo_hl_id,()->i32,crate::value::expression::evaluator::message::get_echo_hl_id());
entry!("ex_execute",ex_execute,(command:*mut c_void)->(),crate::value::expression::evaluator::message::reovim_message_execute(&mut *command.cast()));
entry!(internal "find_option_var_end",find_option_var_end,(arg:*mut c_void, index:*mut c_void, flags:*mut c_void)->*const c_void,crate::value::expression::evaluator::parser::reovim_find_option_var_end(arg.cast(), index.cast(), flags.cast()).cast());
entry!(internal "var_flavour",var_flavour,(source:*const c_void)->i32,crate::value::expression::evaluator::parser::reovim_var_flavour(source.cast()));
entry!(internal "var_set_global",var_set_global,(name:*const c_void, value:Value)->(),crate::value::expression::evaluator::parser::reovim_var_set_global(name.cast(), value));
entry!(safe internal "last_set_msg",last_set_msg,(context:ScriptContext)->(),crate::value::expression::evaluator::message::last_set_msg(context));
entry!(internal "do_string_sub",do_string_sub,(source:*mut c_void, length:usize, pattern:*mut c_void, replacement:*mut c_void, expression:*mut c_void, flags:*const c_void, result_len:*mut c_void)->*mut c_void,crate::value::expression::evaluator::parser::reovim_do_string_sub(source.cast(), length, pattern.cast(), replacement.cast(), expression.cast(), flags.cast(), result_len.cast()).cast());
entry!(internal "common_job_callbacks",common_job_callbacks,(options:*mut c_void, stdout:*mut c_void, stderr:*mut c_void, exit:*mut c_void)->bool,crate::value::expression::evaluator::system::reovim_system_job_callbacks(&mut *options.cast(), &mut *stdout.cast(), &mut *stderr.cast(), &mut *exit.cast()));
entry!(safe internal "find_job",find_job,(id:u64, show:bool)->*mut c_void,crate::value::expression::evaluator::system::reovim_system_find_job(id, show).cast());
entry!(internal "script_host_eval",script_host_eval,(key:*mut c_void, args:*mut c_void, ret:*mut c_void)->(),crate::value::expression::evaluator::provider::script_host_eval(core::ffi::CStr::from_ptr(key.cast()), &*args.cast(), &mut *ret.cast()));
entry!("eval_call_provider",eval_call_provider,(key:*mut c_void, method:*mut c_void, arguments:*mut c_void, discard:bool)->Value,crate::value::expression::evaluator::provider::reovim_provider_call(host!(reovim_provider_host), key.cast(), method.cast(), arguments.cast(), discard));
entry!("eval_has_provider",eval_has_provider,(feature:*const c_void, throw_fast:bool)->bool,crate::value::expression::evaluator::provider::reovim_provider_has(host!(reovim_provider_host), feature.cast(), throw_fast));
entry!(internal "eval_fmt_source_name_line",eval_fmt_source_name_line,(buffer:*mut c_void, capacity:usize)->(),crate::value::expression::evaluator::lifecycle::eval_fmt_source_name_line(if capacity == 0 { &mut [] } else { core::slice::from_raw_parts_mut(buffer.cast(), capacity) }));
entry!(internal "prompt_get_input",prompt_get_input,(b:*mut c_void)->*mut c_void,crate::value::expression::evaluator::prompt::prompt_get_input(b.cast()).cast());
entry!(safe internal "prompt_invoke_callback",prompt_invoke_callback,()->(),crate::value::expression::evaluator::prompt::prompt_invoke_callback());
entry!(safe internal "invoke_prompt_interrupt",invoke_prompt_interrupt,()->bool,crate::value::expression::evaluator::prompt::invoke_prompt_interrupt());
entry!(internal "typval_compare",typval_compare,(a:*mut c_void, b:*mut c_void, kind:i32, ic:bool)->i32,crate::value::expression::evaluator::reovim_typval_compare(a.cast(), b.cast(), kind, ic));
entry!(internal "typval_tostring",typval_tostring,(tv:*mut c_void, quotes:bool)->*mut c_void,crate::value::expression::evaluator::parser::reovim_typval_tostring(tv.cast(), quotes).cast());

use crate::value::abi_types::EvalFuncData as Data;
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_join(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_join(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_list2str(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_list2str(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_items(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_items(args, ret);
}
/// # Safety
/// Retains the C entry point of the retired `eval/typval.c`; same contract as the C function.
pub unsafe extern "C" fn f_has_key(argvars: *mut Value, rettv: *mut Value, _fptr: Data) {
    // SAFETY: Caller guarantees `argvars` is UNKNOWN-terminated and `rettv` is writable.
    let (args, ret) = unsafe {
        (
            crate::value::expression::safe_tv::argvars_slice_mut(argvars),
            &mut *rettv,
        )
    };
    crate::value::expression::reovim_f_has_key(args, ret);
}
