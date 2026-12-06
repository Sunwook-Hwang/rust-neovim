//! Retired `eval/userfunc.c` (REOVIM_RUST_CORE): its C entry points, file-scope
//! function tables/stacks, `reovim_user_host`, `reovim_user_function_host`, and
//! static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::*;
use crate::hashtab::HashHost;
use crate::startup::globals_retired;
use crate::value::expression::evaluator::EvalArg;
use crate::value::expression::evaluator::FuncExec;
use crate::value::expression::evaluator::parser::ScriptContext;

#[inline]
const fn reovim_hash_host() -> *const HashHost {
    (&raw const crate::foundations::hashtab_retired::REOVIM_HASH_HOST).cast()
}
#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
use crate::message::retired::msg::internal_error;
use crate::runtime::retired::exestack;
use crate::runtime::retired::script_items;
use crate::value::expression::evaluator::debugger::retired::entry_dbg_find_breakpoint as dbg_find_breakpoint;
use crate::value::expression::evaluator::debugger::retired::entry_has_profiling as has_profiling;
/// `get_sourced_lnum()`: the getter keeps the C ABI of the command line reader.
pub(super) unsafe fn get_sourced_lnum(
    fgetline: Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: "C" and "C-unwind" function pointers share one call ABI.
    unsafe {
        crate::runtime::retired::c_get_sourced_lnum(
            core::mem::transmute::<
                Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
                Option<crate::upcalls_l4_eval::Getter>,
            >(fgetline),
            cookie,
        )
    }
}
pub(super) use crate::message::retired::msg::trunc_string;
pub(super) use crate::message::retired::msg::verbose_enter_scroll;
pub(super) use crate::message::retired::msg::verbose_leave_scroll;
pub(super) use crate::runtime::retired::c_estack_push_ufunc as estack_push_ufunc;
pub(super) use crate::value::expression::evaluator::retired::last_set_msg;

use crate::value::expression::evaluator::debugger::retired::entry_dbg_breakpoint as dbg_breakpoint;

pub const IOSIZE: usize = 1025;
pub(crate) const DO_NOT_FREE_CNT: i32 = 1073741823;
pub(crate) const LUA_NOREF: i32 = -2;
const EVENT_FUNCUNDEFINED: i32 = 68;
pub(crate) const CMD_DEFER: i32 = 113;
pub(crate) const EXPAND_USER_FUNC: i32 = 19;
const DOCMD_FUNC_FLAGS: i32 = 7;
const UI_CMDLINE: i32 = 0;
const VV_TESTING: i32 = 76;

thread_local! {
    static FUNC_HASHTAB: core::cell::UnsafeCell<HashTable> = const {
        core::cell::UnsafeCell::new(HashTable {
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
        })
    };
    static PREVIOUS_FUNCCAL: core::cell::UnsafeCell<*mut Call> =
        const { core::cell::UnsafeCell::new(ptr::null_mut()) };
    static LAMBDA_NAME: core::cell::UnsafeCell<[u8; 73]> =
        const { core::cell::UnsafeCell::new([0; 73]) };
    static REOVIM_FUNCCAL_MADE_COPY: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(0) };
    static REOVIM_LAMBDA_COUNTER: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(0) };
    static REOVIM_USERFUNC_DEPTH: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(0) };
    static REOVIM_USERFUNC_NUMBER: core::cell::UnsafeCell<i32> =
        const { core::cell::UnsafeCell::new(0) };
    static REOVIM_USER_COMPLETION: core::cell::UnsafeCell<CompletionCursor> = const {
        core::cell::UnsafeCell::new(CompletionCursor {
            done: 0,
            changed: 0,
            item: ptr::null_mut(),
        })
    };
    static USER_RUNTIME_TLS: core::cell::UnsafeCell<UserRuntime> = const {
        core::cell::UnsafeCell::new(UserRuntime {
            depth: ptr::null_mut(),
            max_depth: (&raw const globals_retired::p_mfd).cast(),
            nesting: (&raw mut globals_retired::ex_nesting_level).cast(),
            redraw_disabled: (&raw mut globals_retired::RedrawingDisabled).cast(),
            try_level: (&raw const globals_retired::trylevel).cast(),
            no_wait: (&raw mut globals_retired::no_wait_return).cast(),
        })
    };
}

static mut funcargs: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};
static mut current_funccal: *mut Call = ptr::null_mut();
static mut funccal_stack: *mut SavedCall = ptr::null_mut();

pub(crate) unsafe extern "C" fn reovim_user_testing() -> bool {
    unsafe { super::super::vars::retired::entry_get_vim_var_nr(VV_TESTING) != 0 }
}

pub(super) unsafe extern "C" fn reovim_userfunc_fatal_unref() {
    unsafe {
        internal_error(c"func_unref()".as_ptr().cast());
        std::process::abort();
    }
}

pub(super) unsafe extern "C" fn reovim_userfunc_undefined(name: *mut u8) -> bool {
    unsafe {
        crate::autocmd::retired::apply_autocmds(
            EVENT_FUNCUNDEFINED,
            name,
            name,
            true,
            ptr::null_mut(),
        )
    }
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

pub(super) unsafe extern "C" fn reovim_userfunc_source_line() -> *mut i32 {
    unsafe { estack_top().cast::<i32>() }
}

pub(super) unsafe extern "C" fn reovim_userfunc_source_name() -> *const u8 {
    unsafe { *estack_top().add(8).cast::<*const u8>() }
}

pub(super) unsafe extern "C" fn reovim_userfunc_find_breakpoint(name: *mut u8, after: i32) -> i32 {
    unsafe { dbg_find_breakpoint(false, name, after) }
}

pub(super) unsafe extern "C" fn reovim_userfunc_breakpoint(name: *mut u8, lnum: i32) {
    unsafe { dbg_breakpoint(name, lnum) }
}

pub(super) unsafe extern "C" fn reovim_userfunc_stack_length() -> i32 {
    0
}

pub(super) unsafe extern "C" fn reovim_userfunc_stack_check(_before: i32) {}

pub(super) unsafe extern "C" fn reovim_userfunc_profile_match(name: *mut u8) -> bool {
    unsafe { has_profiling(false, name, ptr::null_mut()) }
}

pub unsafe extern "C-unwind" fn reovim_userfunc_get_func_line_unwind(
    c: i32,
    cookie: *mut c_void,
    indent: i32,
    do_concat: bool,
) -> *mut u8 {
    unsafe { entry_get_func_line(c, cookie, indent, do_concat) }
}

pub(super) unsafe extern "C" fn reovim_userfunc_run_lines(fc: *mut Call) {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline(
            ptr::null_mut(),
            Some(reovim_userfunc_get_func_line_unwind),
            fc.cast(),
            DOCMD_FUNC_FLAGS,
        );
    }
}

pub(super) unsafe extern "C" fn reovim_userfunc_print_message(
    code: i32,
    text: *const u8,
    number: i64,
) {
    unsafe {
        let name = reovim_userfunc_source_name();
        use crate::message::{FormatArg, smsg_fmt};
        match code {
            0 => {
                smsg_fmt(0, c"calling %s".as_ptr().cast(), &[FormatArg::Str(name)]);
            }
            1 => {
                smsg_fmt(0, c"%s aborted".as_ptr().cast(), &[FormatArg::Str(name)]);
            }
            2 => {
                smsg_fmt(
                    0,
                    c"%s returning #%lld".as_ptr().cast(),
                    &[FormatArg::Str(name), FormatArg::Signed(number)],
                );
            }
            3 => {
                smsg_fmt(
                    0,
                    c"%s returning %s".as_ptr().cast(),
                    &[FormatArg::Str(name), FormatArg::Str(text)],
                );
            }
            4 => {
                smsg_fmt(
                    0,
                    c"continuing in %s".as_ptr().cast(),
                    &[FormatArg::Str(name)],
                );
            }
            _ => {}
        }
    }
}

pub(crate) unsafe extern "C" fn reovim_userfunc_command_ui() -> bool {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_CMDLINE) }
}

pub(super) unsafe extern "C" fn reovim_userfunc_completion_context(context: *mut c_void) -> i32 {
    unsafe { *context.cast::<u8>().add(8).cast::<i32>() }
}

pub(super) use crate::completion::ex_getln_retired::{
    c_getcmdline as getcmdline, c_ui_ext_cmdline_block_append as ui_ext_cmdline_block_append,
};
pub(super) use crate::profile_retired::{
    prof_def_func, profile_end, profile_start, profile_sub_wait, script_prof_restore,
    script_prof_save,
};
pub(super) use crate::runtime::reovim_estack_pop as estack_pop;
pub(super) use crate::text::vim_strsize;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_compl_active as ins_compl_active;

pub(super) unsafe extern "C" fn saveRedobuff(save_redo: *mut SavedRedo) {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_redobuff(save_redo.cast()) }
}

pub(super) unsafe extern "C" fn restoreRedobuff(save_redo: *mut SavedRedo) {
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_redobuff(save_redo.cast()) }
}

pub(crate) unsafe extern "C" fn reovim_userfunc_lua_context(current: *mut ScriptContext) {
    unsafe { crate::upcalls::reovim_lua_set_sctx(current, crate::host_tables::lua_runtime()) }
}

pub(super) unsafe extern "C" fn aborted_in_try() -> bool {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_aborted_in_try() }
}

pub(super) unsafe extern "C" fn api_free_luaref(ref_id: i32) {
    unsafe { crate::upcalls::reovim_lua_free_ref(ref_id, crate::host_tables::lua_runtime()) }
}

pub(super) unsafe extern "C" fn exception_state_save(state: *mut ExceptionState) {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_exception_state_save(state.cast()) }
}

pub(super) unsafe extern "C" fn exception_state_clear() {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_exception_state_clear() }
}

pub(super) unsafe extern "C" fn exception_state_restore(state: *mut ExceptionState) {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_exception_state_restore(state.cast()) }
}

pub(super) unsafe extern "C-unwind" fn typval_exec_lua_callable(
    lua_ref: i32,
    argc: i32,
    argv: *mut Value,
    rettv: *mut Value,
) -> i32 {
    unsafe {
        crate::upcalls::reovim_lua_typval_callable(
            lua_ref,
            argc,
            argv,
            rettv,
            crate::host_tables::lua_runtime(),
        )
    }
}

pub(super) unsafe extern "C-unwind" fn nlua_typval_call(
    str_arg: *const u8,
    len: usize,
    args: *mut Value,
    argcount: i32,
    ret_tv: *mut Value,
) {
    unsafe {
        crate::upcalls::reovim_lua_typval_call(
            str_arg,
            len,
            args,
            argcount,
            ret_tv,
            crate::host_tables::lua_runtime(),
        )
    }
}

pub(super) unsafe extern "C" fn update_force_abort() {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_update_force_abort() }
}

pub(super) unsafe extern "C" fn report_make_pending(pending: i32, value: *mut c_void) {
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_report_make_pending(pending, value) }
}

#[repr(C)]
pub struct RetiredUserTable {
    arguments: *mut GArray,
}

/// `funcargs` (formerly reached through the removed `parser::UserHost`).
pub(crate) fn function_arguments() -> *mut GArray {
    &raw mut funcargs
}

unsafe impl Sync for RetiredUserTable {}
unsafe impl Sync for UserRuntime {}
unsafe impl Sync for DefinitionHost {}

#[unsafe(export_name = "reovim_user_host")]
pub static reovim_user_host: RetiredUserTable = RetiredUserTable {
    arguments: &raw mut funcargs,
};

static reovim_user_definition_host: DefinitionHost = DefinitionHost(0);

impl DefinitionHost {
    #[inline(always)]
    pub(super) fn command_row(&self) -> *mut i32 {
        (&raw mut globals_retired::cmdline_row).cast()
    }
    #[inline(always)]
    pub(super) fn message_row(&self) -> *const i32 {
        (&raw const globals_retired::msg_row).cast()
    }
    #[inline(always)]
    pub(super) fn number(&self) -> *mut i32 {
        REOVIM_USERFUNC_NUMBER.with(core::cell::UnsafeCell::get)
    }
}

#[unsafe(no_mangle)]
pub static reovim_user_function_host: UserFunctionHost = UserFunctionHost(0);

impl UserFunctionHost {
    #[inline(always)]
    pub(super) fn values(&self) -> *const ValueHost {
        &raw const crate::value::typval_retired::reovim_value_host
    }
    #[inline(always)]
    pub(super) fn hash(&self) -> *const crate::hashtab::HashHost {
        reovim_hash_host()
    }
    #[inline(always)]
    pub(super) fn table(&self) -> *mut HashTable {
        FUNC_HASHTAB.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(super) fn current(&self) -> *mut *mut Call {
        &raw mut current_funccal
    }
    #[inline(always)]
    pub(super) fn previous(&self) -> *mut *mut Call {
        PREVIOUS_FUNCCAL.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(super) fn stack(&self) -> *mut *mut SavedCall {
        &raw mut funccal_stack
    }
    #[inline(always)]
    pub(super) fn made_copy(&self) -> *mut i32 {
        REOVIM_FUNCCAL_MADE_COPY.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(super) fn want_gc(&self) -> *mut bool {
        (&raw mut globals_retired::want_garbage_collect).cast()
    }
    #[inline(always)]
    pub(super) fn backtrace(&self) -> *mut i32 {
        (&raw mut globals_retired::debug_backtrace_level).cast()
    }
    #[inline(always)]
    pub(super) fn did_emsg(&self) -> *const i32 {
        (&raw const globals_retired::did_emsg).cast()
    }
    #[inline(always)]
    pub(super) fn evaluator(&self) -> *const EvaluatorHost {
        &raw const super::super::vars::retired::reovim_evaluator_host
    }
    #[inline(always)]
    pub(super) fn funcargs(&self) -> *mut GArray {
        &raw mut funcargs
    }
    #[inline(always)]
    pub(super) fn gc(&self) -> *const gc::GcHost {
        reovim_gc_host()
    }
    #[inline(always)]
    pub(super) fn lambda_counter(&self) -> *mut i32 {
        REOVIM_LAMBDA_COUNTER.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(super) fn lambda_buffer(&self) -> *mut u8 {
        LAMBDA_NAME.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub(super) fn script_context(&self) -> *const parser::ScriptContext {
        (&raw const globals_retired::current_sctx).cast()
    }
    #[inline(always)]
    pub(super) fn modified_error(&self) -> *const u8 {
        c"E454: Function list was modified".as_ptr().cast()
    }
    #[inline(always)]
    pub(super) fn debug_tick(&self) -> *const i32 {
        (&raw const globals_retired::debug_tick).cast()
    }
    #[inline(always)]
    pub(crate) fn profiling(&self) -> *const i32 {
        (&raw const globals_retired::do_profiling).cast()
    }
    #[inline(always)]
    pub(super) fn script_id(&self) -> *const i32 {
        (&raw const globals_retired::current_sctx).cast()
    }
    #[inline(always)]
    pub(super) fn io_buffer(&self) -> *mut u8 {
        (&raw mut globals_retired::IObuff).cast()
    }
    #[inline(always)]
    pub(super) fn thrown(&self) -> *const bool {
        (&raw const globals_retired::did_throw).cast()
    }
    #[inline(always)]
    pub(super) fn severe(&self) -> *mut bool {
        (&raw mut globals_retired::emsg_severe).cast()
    }
    #[inline(always)]
    pub(super) fn key_typed(&self) -> *const bool {
        (&raw const globals_retired::KeyTyped).cast()
    }
    #[inline(always)]
    pub(super) fn wait_return(&self) -> *mut bool {
        (&raw mut globals_retired::need_wait_return).cast()
    }
    #[inline(always)]
    pub(super) fn message_scroll(&self) -> *mut i32 {
        (&raw mut globals_retired::msg_scroll).cast()
    }
    #[inline(always)]
    pub(super) fn lines_left(&self) -> *mut i32 {
        (&raw mut globals_retired::lines_left).cast()
    }
    #[inline(always)]
    pub(super) fn rows(&self) -> *const i32 {
        (&raw const globals_retired::Rows).cast()
    }
    #[inline(always)]
    pub(super) fn verbose(&self) -> *const i64 {
        (&raw const globals_retired::p_verbose).cast()
    }
    #[inline(always)]
    pub(super) fn script_count(&self) -> *const i32 {
        (&raw const script_items).cast()
    }
    #[inline(always)]
    pub(super) fn local_usage(&self) -> *mut *mut bool {
        super::super::retired::eval_lavars_used_ptr()
    }
    #[inline(always)]
    pub(super) fn text(&self) -> *const crate::value::expression::text::TextHost {
        &raw const crate::value::expression::text::retired::reovim_text_host
    }
    #[inline(always)]
    pub(super) fn runtime(&self) -> *const UserRuntime {
        USER_RUNTIME_TLS.with(|cell| {
            let rt = cell.get();
            // SAFETY: wire `depth` lazily to the current thread's `REOVIM_USERFUNC_DEPTH`.
            unsafe {
                if (*rt).depth.is_null() {
                    (*rt).depth = REOVIM_USERFUNC_DEPTH.with(core::cell::UnsafeCell::get);
                }
            }
            rt.cast_const()
        })
    }
    #[inline(always)]
    pub(super) fn definition(&self) -> *const DefinitionHost {
        &raw const reovim_user_definition_host
    }
    #[inline(always)]
    pub(super) fn completion(&self) -> *mut CompletionCursor {
        REOVIM_USER_COMPLETION.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub(super) fn lvalue(&self) -> *const lvalue::LValueHost {
        reovim_lvalue_host()
    }
}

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
    (internal $c:literal, $name:ident, $target:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Internal Rust entry point of the retired `eval/userfunc.c`.
        #[allow(clippy::too_many_arguments)]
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
            unsafe { $target(&raw const super::super::vars::retired::reovim_evaluator_host $(, $arg)*) }
        }
    };
    (internal $c:literal, $name:ident, $target:path, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Internal Rust entry point of the retired `eval/userfunc.c`.
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $target(&raw const super::super::vars::retired::reovim_evaluator_host $(, $arg)*) }
        }
    };
}

uf_entry!(internal "func_init", entry_func_init, reovim_user_func_init, () -> ());
uf_entry!(internal "func_tbl_get", entry_func_tbl_get, reovim_user_func_tbl_get, () -> *mut HashTable);
uf_entry!(internal "get_lambda_tv", entry_get_lambda_tv, reovim_user_get_lambda_tv, (cursor:*mut *mut u8, result:*mut Value, context:*mut EvalArg) -> i32);
ev_entry!(internal "deref_func_name", entry_deref_func_name, super::super::parser::reovim_deref_func_name, (name: *const u8, length: *mut i32, partial: *mut *mut Partial, no_autoload: bool, found: *mut bool) -> *mut u8);
uf_entry!(internal "emsg_funcname", entry_emsg_funcname, reovim_user_emsg_funcname, (message:*const u8, key:*const u8) -> ());
ev_entry!(internal "get_func_tv", entry_get_func_tv, super::super::parser::reovim_get_func_tv, (name: *const u8, length: i32, ret: *mut Value, arg: *mut *mut u8, context: *mut EvalArg, call: *mut FuncExec) -> i32);
ev_entry!(internal "get_func_arity", entry_get_func_arity, super::super::parser::reovim_get_func_arity, (name: *const u8, required: *mut i32, optional: *mut i32, varargs: *mut bool) -> i32);
uf_entry!(internal "find_func", entry_find_func, reovim_user_find_func, (key:*const u8) -> *mut Function);
uf_entry!(internal "create_funccal", entry_create_funccal, reovim_user_create_funccal, (fp:*mut Function, result:*mut Value) -> *mut Call);
uf_entry!(internal "remove_funccal", entry_remove_funccal, reovim_user_remove_funccal, () -> ());
uf_entry!(internal "call_user_func", entry_call_user_func, reovim_user_call_user_func, (fp:*mut Function, count:i32, args:*mut Value, result:*mut Value, firstline:i32, lastline:i32, selfdict:*mut Dict) -> ());
uf_entry!(internal "save_funccal", entry_save_funccal, reovim_user_save_funccal, (entry:*mut SavedCall) -> ());
uf_entry!(internal "restore_funccal", entry_restore_funccal, reovim_user_restore_funccal, () -> ());
uf_entry!(internal "get_current_funccal", entry_get_current_funccal, reovim_user_get_current_funccal, () -> *mut Call);
uf_entry!(internal "set_current_funccal", entry_set_current_funccal, reovim_user_set_current_funccal, (fc:*mut Call) -> ());
uf_entry!(internal "free_all_functions", entry_free_all_functions, reovim_user_free_all_functions, () -> ());
ev_entry!(internal "func_call", entry_func_call, super::super::parser::reovim_func_call, (name: *mut u8, args: *const Value, partial: *mut Partial, dict: *mut Dict, ret: *mut Value) -> i32);
uf_entry!(internal "callback_call_retnr", entry_callback_call_retnr, reovim_user_callback_call_retnr, (callback:*mut Callback, count:i32, args:*mut Value) -> i64);
uf_entry!(internal "call_func", entry_call_func, reovim_user_call_func, (key:*const u8, length:i32, result:*mut Value, input_count:i32, input:*mut Value, execution:*mut FuncExec) -> i32);
uf_entry!(internal "call_simple_luafunc", entry_call_simple_luafunc, reovim_user_call_simple_luafunc, (key:*const u8, length:usize, result:*mut Value) -> i32);
uf_entry!(internal "call_simple_func", entry_call_simple_func, reovim_user_call_simple_func, (key:*const u8, length:usize, result:*mut Value) -> i32);
uf_entry!(internal "printable_func_name", entry_printable_func_name, reovim_user_printable_func_name, (fp:*mut Function) -> *mut u8);
uf_entry!(internal "trans_function_name", entry_trans_function_name, reovim_user_trans_function_name, (cursor:*mut *mut u8, skip:bool, flags:i32, dict:*mut FunctionDict, partial:*mut *mut Partial) -> *mut u8);
uf_entry!(internal "get_scriptlocal_funcname", entry_get_scriptlocal_funcname, reovim_user_get_scriptlocal_funcname, (key:*mut u8) -> *mut u8);
uf_entry!(internal "save_function_name", entry_save_function_name, reovim_user_save_function_name, (cursor:*mut *mut u8, skip:bool, flags:i32, dict:*mut FunctionDict) -> *mut u8);
uf_entry!("ex_function", entry_ex_function, reovim_user_ex_function, (command:*mut ExCommand) -> ());
ev_entry!(internal "eval_fname_script", entry_eval_fname_script, super::super::parser::reovim_eval_fname_script, (name: *const u8) -> i32);
uf_entry!(internal "translated_function_exists", entry_translated_function_exists, reovim_user_translated_function_exists, (key:*const u8) -> bool);
uf_entry!(internal "function_exists", entry_function_exists, reovim_user_function_exists, (key:*const u8, no_deref:bool) -> bool);
uf_entry!(internal "get_user_func_name", entry_get_user_func_name, reovim_user_get_user_func_name, (context:*mut core::ffi::c_void, index:i32) -> *mut u8);
uf_entry!("ex_delfunction", entry_ex_delfunction, reovim_user_ex_delfunction, (command:*mut ExCommand) -> ());
uf_entry!(internal "func_unref", entry_func_unref, reovim_user_func_unref, (key:*mut u8) -> ());
uf_entry!(internal "func_ptr_unref", entry_func_ptr_unref, reovim_user_func_ptr_unref, (fp:*mut Function) -> ());
uf_entry!("func_ref", entry_func_ref, reovim_user_func_ref, (key:*mut u8) -> ());
uf_entry!(internal "func_ptr_ref", entry_func_ptr_ref, reovim_user_func_ptr_ref, (fp:*mut Function) -> ());
uf_entry!("ex_return", entry_ex_return, reovim_user_ex_return, (command:*mut ExCommand) -> ());
uf_entry!(internal "can_add_defer", entry_can_add_defer, reovim_user_can_add_defer, () -> bool);
uf_entry!(internal "add_defer", entry_add_defer, reovim_user_add_defer, (key:*mut u8, count:i32, args:*mut Value) -> ());
uf_entry!(internal "invoke_all_defer", entry_invoke_all_defer, reovim_user_invoke_all_defer, () -> ());
uf_entry!("ex_call", entry_ex_call, reovim_user_ex_call, (command:*mut ExCommand) -> ());
uf_entry!(internal "do_return", entry_do_return, reovim_user_do_return, (command:*mut core::ffi::c_void, reanimate:bool, is_cmd:bool, value:*mut core::ffi::c_void) -> bool);
uf_entry!(internal "get_return_cmd", entry_get_return_cmd, reovim_user_get_return_cmd, (value:*mut core::ffi::c_void) -> *mut u8);
uf_entry!(internal "get_func_line", entry_get_func_line, reovim_user_get_func_line, (c:i32, cookie:*mut core::ffi::c_void, indent:i32, do_concat:bool) -> *mut u8);
uf_entry!(internal "func_has_ended", entry_func_has_ended, reovim_user_func_has_ended, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!(internal "func_has_abort", entry_func_has_abort, reovim_user_func_has_abort, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!(internal "make_partial", entry_make_partial, reovim_user_make_partial, (selfdict:*mut Dict, result:*mut Value) -> ());
uf_entry!("func_name", entry_func_name, reovim_user_func_name, (cookie:*mut core::ffi::c_void) -> *mut u8);
uf_entry!("func_breakpoint", entry_func_breakpoint, reovim_user_func_breakpoint, (cookie:*mut core::ffi::c_void) -> *mut i32);
uf_entry!(internal "func_dbg_tick", entry_func_dbg_tick, reovim_user_func_dbg_tick, (cookie:*mut core::ffi::c_void) -> *mut i32);
uf_entry!("func_level", entry_func_level, reovim_user_func_level, (cookie:*mut core::ffi::c_void) -> i32);
uf_entry!(internal "current_func_returned", entry_current_func_returned, reovim_user_current_func_returned, () -> i32);
uf_entry!(internal "free_unref_funccal", entry_free_unref_funccal, reovim_user_free_unref_funccal, (id:i32, testing:i32) -> bool);
uf_entry!(internal "get_funccal", entry_get_funccal, reovim_user_get_funccal, () -> *mut Call);
uf_entry!(internal "get_funccal_local_dict", entry_get_funccal_local_dict, reovim_user_get_funccal_local_dict, () -> *mut Dict);
uf_entry!(internal "get_funccal_local_ht", entry_get_funccal_local_ht, reovim_user_get_funccal_local_ht, () -> *mut HashTable);
uf_entry!(internal "get_funccal_local_var", entry_get_funccal_local_var, reovim_user_get_funccal_local_var, () -> *mut DictItem);
uf_entry!(internal "get_funccal_args_dict", entry_get_funccal_args_dict, reovim_user_get_funccal_args_dict, () -> *mut Dict);
uf_entry!(internal "get_funccal_args_ht", entry_get_funccal_args_ht, reovim_user_get_funccal_args_ht, () -> *mut HashTable);
uf_entry!(internal "get_funccal_args_var", entry_get_funccal_args_var, reovim_user_get_funccal_args_var, () -> *mut DictItem);
uf_entry!(internal "list_func_vars", entry_list_func_vars, reovim_user_list_func_vars, (first:*mut i32) -> ());
uf_entry!(internal "get_current_funccal_dict", entry_get_current_funccal_dict, reovim_user_get_current_funccal_dict, (table:*mut HashTable) -> *mut Dict);
uf_entry!(internal "find_hi_in_scoped_ht", entry_find_hi_in_scoped_ht, reovim_user_find_hi_in_scoped_ht, (key:*const u8, out:*mut *mut HashTable) -> *mut HashItem);
uf_entry!(internal "find_var_in_scoped_ht", entry_find_var_in_scoped_ht, reovim_user_find_var_in_scoped_ht, (key:*const u8, length:usize, no_autoload:i32) -> *mut DictItem);
uf_entry!(internal "set_ref_in_previous_funccal", entry_set_ref_in_previous_funccal, reovim_user_set_ref_in_previous_funccal, (id:i32) -> bool);
uf_entry!(internal "set_ref_in_call_stack", entry_set_ref_in_call_stack, reovim_user_set_ref_in_call_stack, (id:i32) -> bool);
uf_entry!(internal "set_ref_in_functions", entry_set_ref_in_functions, reovim_user_set_ref_in_functions, (id:i32) -> bool);
uf_entry!(internal "set_ref_in_func_args", entry_set_ref_in_func_args, reovim_user_set_ref_in_func_args, (id:i32) -> bool);
uf_entry!(internal "set_ref_in_func", entry_set_ref_in_func, reovim_user_set_ref_in_func, (key:*mut u8, fp:*mut Function, id:i32) -> bool);
uf_entry!(internal "register_luafunc", entry_register_luafunc, reovim_user_register_luafunc, (lua:i32) -> *mut u8);
