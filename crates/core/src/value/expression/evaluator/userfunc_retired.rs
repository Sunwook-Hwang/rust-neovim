//! Retired `eval/userfunc.c` (REOVIM_RUST_CORE): its C entry points, file-scope
//! function tables/stacks, `reovim_user_host`, `reovim_user_function_host`, and
//! static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case)]
use super::*;
use crate::hashtab::HashHost;
use crate::value::expression::evaluator::FuncExec;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::expression::evaluator::{EvalArg, EvaluatorHost};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: ValueHost;
    static reovim_hash_host: HashHost;
    static reovim_evaluator_host: EvaluatorHost;
    static reovim_gc_host: gc::GcHost;
    static reovim_text_host: crate::value::expression::text::TextHost;
    static reovim_lvalue_host: lvalue::LValueHost;
    static mut want_garbage_collect: bool;
    static mut debug_backtrace_level: i32;
    static did_emsg: i32;
    static mut current_sctx: ScriptContext;
    static debug_tick: i32;
    static do_profiling: i32;
    static mut IObuff: [u8; 1025];
    static did_throw: bool;
    static mut emsg_severe: bool;
    static KeyTyped: bool;
    static mut need_wait_return: bool;
    static mut msg_scroll: i32;
    static mut lines_left: i32;
    static Rows: i32;
    static p_verbose: i64;
    static script_items: GArray;
    static mut eval_lavars_used: *mut bool;
    static p_mfd: i64;
    static mut ex_nesting_level: i32;
    static mut RedrawingDisabled: i32;
    static trylevel: i32;
    static mut no_wait_return: i32;
    static mut cmdline_row: i32;
    static msg_row: i32;
    static exestack: GArray;

    fn aborted_in_try() -> bool;
    fn api_free_luaref(ref_id: i32);
    fn internal_error(where_str: *const u8);
    fn abort() -> !;
    fn exception_state_save(state: *mut ExceptionState);
    fn exception_state_clear();
    fn exception_state_restore(state: *mut ExceptionState);
    fn typval_exec_lua_callable(
        lua_ref: i32,
        argc: i32,
        argv: *mut Value,
        rettv: *mut Value,
    ) -> i32;
    fn nlua_typval_call(
        str_arg: *const u8,
        len: usize,
        args: *mut Value,
        argcount: i32,
        ret_tv: *mut Value,
    );
    fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn update_force_abort();
    fn dbg_find_breakpoint(file: bool, fname: *mut u8, after: i32) -> i32;
    fn has_profiling(file: bool, fname: *mut u8, fp: *mut bool) -> bool;
    fn report_make_pending(pending: i32, value: *mut c_void);
    fn getcmdline(firstc: i32, count: i32, indent: i32, do_concat: bool) -> *mut u8;
    fn get_sourced_lnum(
        fgetline: Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
        cookie: *mut c_void,
    ) -> i32;
    fn ui_ext_cmdline_block_append(indent: usize, line: *const u8);
    fn last_set_msg(script_ctx: ScriptContext);
    fn prof_def_func() -> bool;
    fn ins_compl_active() -> bool;
    fn saveRedobuff(save_redo: *mut SavedRedo);
    fn restoreRedobuff(save_redo: *mut SavedRedo);
    fn estack_push_ufunc(ufunc: *mut Function, lnum: i32);
    fn estack_pop();
    fn verbose_enter_scroll();
    fn verbose_leave_scroll();
    fn smsg(hl_id: i32, fmt: *const u8, ...) -> bool;
    fn vim_strsize(s: *const u8) -> i32;
    fn trunc_string(s: *const u8, buf: *mut u8, room_in: i32, buflen: i32);
    fn profile_start() -> u64;
    fn profile_end(tm: u64) -> u64;
    fn profile_sub_wait(tm: u64, tma: u64) -> u64;
    fn script_prof_save(tm: *mut u64);
    fn script_prof_restore(tm: *const u64);
    fn do_cmdline(
        cmdline: *mut u8,
        fgetline: unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8,
        cookie: *mut c_void,
        flags: i32,
    ) -> i32;
    fn ui_has(ext: i32) -> bool;
    fn ui_ext_cmdline_block_leave();
    fn nlua_set_sctx(current: *mut ScriptContext);
}

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn dbg_breakpoint(name: *mut u8, lnum: i32);
}

const IOSIZE: usize = 1025;
const DO_NOT_FREE_CNT: i32 = 1073741823;
const LUA_NOREF: i32 = -2;
const EVENT_FUNCUNDEFINED: i32 = 68;
const CMD_DEFER: i32 = 113;
const EXPAND_USER_FUNC: i32 = 19;
const DOCMD_FUNC_FLAGS: i32 = 7;
const UI_CMDLINE: i32 = 0;
const VV_TESTING: i32 = 76;

static mut func_hashtab: HashTable = HashTable {
    mask: 0,
    used: 0,
    filled: 0,
    changed: 0,
    locked: 0,
    array: ptr::null_mut(),
    smallarray: [const {
        HashItem {
            hash: 0,
            key: ptr::null_mut(),
        }
    }; 16],
};
static mut funcargs: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut current_funccal: *mut Call = ptr::null_mut();
static mut previous_funccal: *mut Call = ptr::null_mut();
static mut funccal_stack: *mut SavedCall = ptr::null_mut();
static mut lambda_name: [u8; 73] = [0; 73];
static mut reovim_funccal_made_copy: i32 = 0;
static mut reovim_lambda_counter: i32 = 0;
static mut reovim_userfunc_depth: i32 = 0;
static mut reovim_userfunc_number: i32 = 0;
static mut reovim_user_completion: CompletionCursor = CompletionCursor {
    done: 0,
    changed: 0,
    item: ptr::null_mut(),
};

unsafe extern "C" fn reovim_user_testing() -> bool {
    unsafe { super::super::vars::retired::entry_get_vim_var_nr(VV_TESTING) != 0 }
}

unsafe extern "C" fn reovim_userfunc_fatal_unref() {
    unsafe {
        internal_error(c"func_unref()".as_ptr().cast());
        abort();
    }
}

unsafe extern "C" fn reovim_userfunc_undefined(name: *mut u8) -> bool {
    unsafe { apply_autocmds(EVENT_FUNCUNDEFINED, name, name, true, ptr::null_mut()) }
}

#[inline]
unsafe fn estack_top() -> *mut u8 {
    unsafe {
        exestack
            .data
            .cast::<u8>()
            .add(((exestack.len - 1) as usize) * 32)
    }
}

unsafe extern "C" fn reovim_userfunc_source_line() -> *mut i32 {
    unsafe { estack_top().cast::<i32>() }
}

unsafe extern "C" fn reovim_userfunc_source_name() -> *const u8 {
    unsafe { *estack_top().add(8).cast::<*const u8>() }
}

unsafe extern "C" fn reovim_userfunc_find_breakpoint(name: *mut u8, after: i32) -> i32 {
    unsafe { dbg_find_breakpoint(false, name, after) }
}

unsafe extern "C" fn reovim_userfunc_breakpoint(name: *mut u8, lnum: i32) {
    unsafe { dbg_breakpoint(name, lnum) }
}

unsafe extern "C" fn reovim_userfunc_stack_length() -> i32 {
    0
}

unsafe extern "C" fn reovim_userfunc_stack_check(_before: i32) {}

unsafe extern "C" fn reovim_userfunc_profile_match(name: *mut u8) -> bool {
    unsafe { has_profiling(false, name, ptr::null_mut()) }
}

unsafe extern "C" fn reovim_userfunc_run_lines(fc: *mut Call) {
    unsafe {
        do_cmdline(
            ptr::null_mut(),
            entry_get_func_line,
            fc.cast(),
            DOCMD_FUNC_FLAGS,
        );
    }
}

unsafe extern "C" fn reovim_userfunc_print_message(code: i32, text: *const u8, number: i64) {
    unsafe {
        let name = reovim_userfunc_source_name();
        match code {
            0 => {
                smsg(0, c"calling %s".as_ptr().cast(), name);
            }
            1 => {
                smsg(0, c"%s aborted".as_ptr().cast(), name);
            }
            2 => {
                smsg(0, c"%s returning #%lld".as_ptr().cast(), name, number);
            }
            3 => {
                smsg(0, c"%s returning %s".as_ptr().cast(), name, text);
            }
            4 => {
                smsg(0, c"continuing in %s".as_ptr().cast(), name);
            }
            _ => {}
        }
    }
}

unsafe extern "C" fn reovim_userfunc_command_ui() -> bool {
    unsafe { ui_has(UI_CMDLINE) }
}

unsafe extern "C" fn reovim_userfunc_completion_context(context: *mut c_void) -> i32 {
    unsafe { *context.cast::<u8>().add(8).cast::<i32>() }
}

#[repr(C)]
pub struct RetiredUserTable {
    arguments: *mut GArray,
    testing: unsafe extern "C" fn() -> bool,
}

const _: () =
    assert!(core::mem::size_of::<RetiredUserTable>() == core::mem::size_of::<parser::UserHost>());

unsafe impl Sync for RetiredUserTable {}
unsafe impl Sync for UserRuntime {}
unsafe impl Sync for DefinitionHost {}
unsafe impl Sync for UserFunctionHost {}

#[unsafe(export_name = "reovim_user_host")]
pub static reovim_user_host: RetiredUserTable = RetiredUserTable {
    arguments: &raw mut funcargs,
    testing: reovim_user_testing,
};

static reovim_user_runtime: UserRuntime = UserRuntime {
    depth: &raw mut reovim_userfunc_depth,
    max_depth: &raw const p_mfd,
    nesting: &raw mut ex_nesting_level,
    redraw_disabled: &raw mut RedrawingDisabled,
    try_level: &raw const trylevel,
    no_wait: &raw mut no_wait_return,
    save_search: crate::search::patterns::retired::entry_save_search_patterns,
    restore_search: crate::search::patterns::retired::entry_restore_search_patterns,
    completion: ins_compl_active,
    save_redo: saveRedobuff,
    restore_redo: restoreRedobuff,
    stack_push: estack_push_ufunc,
    stack_pop: estack_pop,
    stack_length: reovim_userfunc_stack_length,
    stack_check: reovim_userfunc_stack_check,
    source_name: reovim_userfunc_source_name,
    verbose_enter: verbose_enter_scroll,
    verbose_leave: verbose_leave_scroll,
    print_message: reovim_userfunc_print_message,
    string_cells: vim_strsize,
    truncate: trunc_string,
    profile_match: reovim_userfunc_profile_match,
    profile_start,
    profile_end,
    profile_sub_wait,
    script_save: script_prof_save,
    script_restore: script_prof_restore,
    run_lines: reovim_userfunc_run_lines,
};

static reovim_user_definition_host: DefinitionHost = DefinitionHost {
    command_ui: reovim_userfunc_command_ui,
    block_leave: ui_ext_cmdline_block_leave,
    command_row: &raw mut cmdline_row,
    message_row: &raw const msg_row,
    number: &raw mut reovim_userfunc_number,
    path_compare: crate::paths::retired::entry_path_fnamecmp,
    lua_context: nlua_set_sctx,
};

#[unsafe(no_mangle)]
pub static reovim_user_function_host: UserFunctionHost = UserFunctionHost {
    values: &raw const reovim_value_host,
    hash: &raw const reovim_hash_host,
    table: &raw mut func_hashtab,
    current: &raw mut current_funccal,
    previous: &raw mut previous_funccal,
    stack: &raw mut funccal_stack,
    made_copy: &raw mut reovim_funccal_made_copy,
    want_gc: &raw mut want_garbage_collect,
    backtrace: &raw mut debug_backtrace_level,
    did_emsg: &raw const did_emsg,
    aborted_in_try,
    free_lua: api_free_luaref,
    evaluator: &raw const reovim_evaluator_host,
    fatal_unref: reovim_userfunc_fatal_unref,
    no_free_count: DO_NOT_FREE_CNT,
    lua_noref: LUA_NOREF,
    funcargs: &raw mut funcargs,
    gc: &raw const reovim_gc_host,
    exception_save: exception_state_save,
    exception_clear: exception_state_clear,
    exception_restore: exception_state_restore,
    lua_callable: typval_exec_lua_callable,
    lua_call: nlua_typval_call,
    undefined: reovim_userfunc_undefined,
    force_abort: update_force_abort,
    lambda_counter: &raw mut reovim_lambda_counter,
    lambda_buffer: (&raw mut lambda_name).cast(),
    script_context: &raw const current_sctx,
    modified_error: c"E454: Function list was modified".as_ptr().cast(),
    debug_tick: &raw const debug_tick,
    profiling: &raw const do_profiling,
    source_line: reovim_userfunc_source_line,
    find_breakpoint: reovim_userfunc_find_breakpoint,
    breakpoint: reovim_userfunc_breakpoint,
    script_id: (&raw const current_sctx).cast(),
    report_pending: report_make_pending,
    io_buffer: (&raw mut IObuff).cast(),
    io_capacity: IOSIZE,
    defer_command: CMD_DEFER,
    thrown: &raw const did_throw,
    severe: &raw mut emsg_severe,
    key_typed: &raw const KeyTyped,
    wait_return: &raw mut need_wait_return,
    message_scroll: &raw mut msg_scroll,
    lines_left: &raw mut lines_left,
    rows: &raw const Rows,
    verbose: &raw const p_verbose,
    get_command_line: getcmdline,
    sourced_line: get_sourced_lnum,
    block_append: ui_ext_cmdline_block_append,
    last_set: last_set_msg,
    script_count: (&raw const script_items).cast(),
    local_usage: &raw mut eval_lavars_used,
    profile_definition: prof_def_func,
    text: &raw const reovim_text_host,
    runtime: &raw const reovim_user_runtime,
    definition: &raw const reovim_user_definition_host,
    completion: &raw mut reovim_user_completion,
    completion_context: reovim_userfunc_completion_context,
    user_completion: EXPAND_USER_FUNC,
    lvalue: &raw const reovim_lvalue_host,
};

macro_rules! uf_entry {
    ($c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/userfunc.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$target(&raw const reovim_user_function_host $(, $arg)*) }
        }
    };
}

macro_rules! ev_entry {
    ($c:literal, $name:ident, $target:path, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains the C entry point of the retired `eval/userfunc.c`; same contract as the C function.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target(&raw const reovim_evaluator_host $(, $arg)*) }
        }
    };
}

uf_entry!("func_init", entry_func_init, reovim_user_func_init, () -> ());
uf_entry!("func_tbl_get", entry_func_tbl_get, reovim_user_func_tbl_get, () -> *mut HashTable);
uf_entry!("get_lambda_tv", entry_get_lambda_tv, reovim_user_get_lambda_tv, (cursor:*mut *mut u8, result:*mut Value, context:*mut EvalArg) -> i32);
ev_entry!("deref_func_name", entry_deref_func_name, super::super::parser::reovim_deref_func_name, (name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8);
uf_entry!("emsg_funcname", entry_emsg_funcname, reovim_user_emsg_funcname, (message:*const u8, key:*const u8) -> ());
ev_entry!("get_func_tv", entry_get_func_tv, super::super::parser::reovim_get_func_tv, (name: *const u8, length: i32, ret: *mut Value, arg: *mut *mut u8, context: *mut EvalArg, call: *mut FuncExec) -> i32);
ev_entry!("get_func_arity", entry_get_func_arity, super::super::parser::reovim_get_func_arity, (name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32);
uf_entry!("find_func", entry_find_func, reovim_user_find_func, (key:*const u8) -> *mut Function);
uf_entry!("create_funccal", entry_create_funccal, reovim_user_create_funccal, (fp:*mut Function, result:*mut Value) -> *mut Call);
uf_entry!("remove_funccal", entry_remove_funccal, reovim_user_remove_funccal, () -> ());
uf_entry!("call_user_func", entry_call_user_func, reovim_user_call_user_func, (fp:*mut Function, count:i32, args:*mut Value, result:*mut Value, firstline:i32, lastline:i32, selfdict:*mut Dict) -> ());
uf_entry!("save_funccal", entry_save_funccal, reovim_user_save_funccal, (entry:*mut SavedCall) -> ());
uf_entry!("restore_funccal", entry_restore_funccal, reovim_user_restore_funccal, () -> ());
uf_entry!("get_current_funccal", entry_get_current_funccal, reovim_user_get_current_funccal, () -> *mut Call);
uf_entry!("set_current_funccal", entry_set_current_funccal, reovim_user_set_current_funccal, (fc:*mut Call) -> ());
uf_entry!("free_all_functions", entry_free_all_functions, reovim_user_free_all_functions, () -> ());
ev_entry!("func_call", entry_func_call, super::super::parser::reovim_func_call, (name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32);
uf_entry!("callback_call_retnr", entry_callback_call_retnr, reovim_user_callback_call_retnr, (callback:*mut Callback, count:i32, args:*mut Value) -> i64);
uf_entry!("call_func", entry_call_func, reovim_user_call_func, (key:*const u8, length:i32, result:*mut Value, input_count:i32, input:*mut Value, execution:*mut FuncExec) -> i32);
uf_entry!("call_simple_luafunc", entry_call_simple_luafunc, reovim_user_call_simple_luafunc, (key:*const u8, length:usize, result:*mut Value) -> i32);
uf_entry!("call_simple_func", entry_call_simple_func, reovim_user_call_simple_func, (key:*const u8, length:usize, result:*mut Value) -> i32);
uf_entry!("printable_func_name", entry_printable_func_name, reovim_user_printable_func_name, (fp:*mut Function) -> *mut u8);
uf_entry!("trans_function_name", entry_trans_function_name, reovim_user_trans_function_name, (cursor:*mut *mut u8, skip:bool, flags:i32, dict:*mut FunctionDict, partial:*mut *mut Partial) -> *mut u8);
uf_entry!("get_scriptlocal_funcname", entry_get_scriptlocal_funcname, reovim_user_get_scriptlocal_funcname, (key:*mut u8) -> *mut u8);
uf_entry!("save_function_name", entry_save_function_name, reovim_user_save_function_name, (cursor:*mut *mut u8, skip:bool, flags:i32, dict:*mut FunctionDict) -> *mut u8);
uf_entry!("ex_function", entry_ex_function, reovim_user_ex_function, (command:*mut ExCommand) -> ());
ev_entry!("eval_fname_script", entry_eval_fname_script, super::super::parser::reovim_eval_fname_script, (name: *const u8) -> i32);
uf_entry!("translated_function_exists", entry_translated_function_exists, reovim_user_translated_function_exists, (key:*const u8) -> bool);
uf_entry!("function_exists", entry_function_exists, reovim_user_function_exists, (key:*const u8, no_deref:bool) -> bool);
uf_entry!("get_user_func_name", entry_get_user_func_name, reovim_user_get_user_func_name, (context:*mut core::ffi::c_void, index:i32) -> *mut u8);
uf_entry!("ex_delfunction", entry_ex_delfunction, reovim_user_ex_delfunction, (command:*mut ExCommand) -> ());
uf_entry!("func_unref", entry_func_unref, reovim_user_func_unref, (key:*mut u8) -> ());
uf_entry!("func_ptr_unref", entry_func_ptr_unref, reovim_user_func_ptr_unref, (fp:*mut Function) -> ());
uf_entry!("func_ref", entry_func_ref, reovim_user_func_ref, (key:*mut u8) -> ());
uf_entry!("func_ptr_ref", entry_func_ptr_ref, reovim_user_func_ptr_ref, (fp:*mut Function) -> ());
uf_entry!("ex_return", entry_ex_return, reovim_user_ex_return, (command:*mut ExCommand) -> ());
uf_entry!("can_add_defer", entry_can_add_defer, reovim_user_can_add_defer, () -> bool);
uf_entry!("add_defer", entry_add_defer, reovim_user_add_defer, (key:*mut u8, count:i32, args:*mut Value) -> ());
uf_entry!("invoke_all_defer", entry_invoke_all_defer, reovim_user_invoke_all_defer, () -> ());
uf_entry!("ex_call", entry_ex_call, reovim_user_ex_call, (command:*mut ExCommand) -> ());
uf_entry!("do_return", entry_do_return, reovim_user_do_return, (command:*mut core::ffi::c_void, reanimate:bool, is_cmd:bool, value:*mut core::ffi::c_void) -> bool);
uf_entry!("get_return_cmd", entry_get_return_cmd, reovim_user_get_return_cmd, (value:*mut core::ffi::c_void) -> *mut u8);
uf_entry!("get_func_line", entry_get_func_line, reovim_user_get_func_line, (c:i32, cookie:*mut core::ffi::c_void, indent:i32, do_concat:bool) -> *mut u8);
uf_entry!("func_has_ended", entry_func_has_ended, reovim_user_func_has_ended, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!("func_has_abort", entry_func_has_abort, reovim_user_func_has_abort, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!("make_partial", entry_make_partial, reovim_user_make_partial, (selfdict:*mut Dict, result:*mut Value) -> ());
uf_entry!("func_name", entry_func_name, reovim_user_func_name, (cookie:*mut core::ffi::c_void) -> *mut u8);
uf_entry!("func_breakpoint", entry_func_breakpoint, reovim_user_func_breakpoint, (cookie:*mut core::ffi::c_void) -> *mut i32);
uf_entry!("func_dbg_tick", entry_func_dbg_tick, reovim_user_func_dbg_tick, (cookie:*mut core::ffi::c_void) -> *mut i32);
uf_entry!("func_level", entry_func_level, reovim_user_func_level, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!("current_func_returned", entry_current_func_returned, reovim_user_current_func_returned, () -> i32);
uf_entry!("free_unref_funccal", entry_free_unref_funccal, reovim_user_free_unref_funccal, (id:i32, testing:i32) -> bool);
uf_entry!("get_funccal", entry_get_funccal, reovim_user_get_funccal, () -> *mut Call);
uf_entry!("get_funccal_local_dict", entry_get_funccal_local_dict, reovim_user_get_funccal_local_dict, () -> *mut Dict);
uf_entry!("get_funccal_local_ht", entry_get_funccal_local_ht, reovim_user_get_funccal_local_ht, () -> *mut HashTable);
uf_entry!("get_funccal_local_var", entry_get_funccal_local_var, reovim_user_get_funccal_local_var, () -> *mut DictItem);
uf_entry!("get_funccal_args_dict", entry_get_funccal_args_dict, reovim_user_get_funccal_args_dict, () -> *mut Dict);
uf_entry!("get_funccal_args_ht", entry_get_funccal_args_ht, reovim_user_get_funccal_args_ht, () -> *mut HashTable);
uf_entry!("get_funccal_args_var", entry_get_funccal_args_var, reovim_user_get_funccal_args_var, () -> *mut DictItem);
uf_entry!("list_func_vars", entry_list_func_vars, reovim_user_list_func_vars, (first:*mut i32) -> ());
uf_entry!("get_current_funccal_dict", entry_get_current_funccal_dict, reovim_user_get_current_funccal_dict, (table:*mut HashTable) -> *mut Dict);
uf_entry!("find_hi_in_scoped_ht", entry_find_hi_in_scoped_ht, reovim_user_find_hi_in_scoped_ht, (key:*const u8, out:*mut *mut HashTable) -> *mut HashItem);
uf_entry!("find_var_in_scoped_ht", entry_find_var_in_scoped_ht, reovim_user_find_var_in_scoped_ht, (key:*const u8, length:usize, no_autoload:i32) -> *mut DictItem);
uf_entry!("set_ref_in_previous_funccal", entry_set_ref_in_previous_funccal, reovim_user_set_ref_in_previous_funccal, (id:i32) -> bool);
uf_entry!("set_ref_in_call_stack", entry_set_ref_in_call_stack, reovim_user_set_ref_in_call_stack, (id:i32) -> bool);
uf_entry!("set_ref_in_functions", entry_set_ref_in_functions, reovim_user_set_ref_in_functions, (id:i32) -> bool);
uf_entry!("set_ref_in_func_args", entry_set_ref_in_func_args, reovim_user_set_ref_in_func_args, (id:i32) -> bool);
uf_entry!("set_ref_in_func", entry_set_ref_in_func, reovim_user_set_ref_in_func, (key:*mut u8, fp:*mut Function, id:i32) -> bool);
uf_entry!("register_luafunc", entry_register_luafunc, reovim_user_register_luafunc, (lua:i32) -> *mut u8);
