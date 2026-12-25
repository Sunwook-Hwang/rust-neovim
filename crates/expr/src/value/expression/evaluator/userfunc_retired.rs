//! Retired `eval/userfunc.c` (REOVIM_RUST_CORE): its C entry points, file-scope
//! function tables/stacks, `reovim_user_host`, `reovim_user_function_host`, and
//! static callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::*;
use crate::startup::globals_retired;
use crate::value::expression::evaluator::EvalArg;
use crate::value::expression::evaluator::FuncExec;
use crate::value::expression::evaluator::parser::ScriptContext;

#[inline]
const fn reovim_gc_host() -> *const gc::GcHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_gc_host).cast()
}
#[inline]
const fn reovim_lvalue_host() -> *const lvalue::LValueHost {
    (&raw const crate::value::expression::evaluator::retired::hosts::reovim_lvalue_host).cast()
}
use crate::message::internal_error;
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
pub(super) use crate::message::reovim_verbose_enter_scroll as verbose_enter_scroll;
pub(super) use crate::message::reovim_verbose_leave_scroll as verbose_leave_scroll;
pub(super) use crate::runtime::retired::c_estack_push_ufunc as estack_push_ufunc;
pub(super) use crate::value::expression::evaluator::message::last_set_msg;

use crate::value::expression::evaluator::debugger::retired::entry_dbg_breakpoint as dbg_breakpoint;

pub const IOSIZE: usize = 1025;
pub(crate) const DO_NOT_FREE_CNT: i32 = 1073741823;
pub(crate) const LUA_NOREF: i32 = -2;
pub(super) const EVENT_FUNCUNDEFINED: i32 = 68;
pub(crate) const CMD_DEFER: i32 = 113;
pub(super) const DOCMD_FUNC_FLAGS: i32 = 7;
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
    static PREVIOUS_FUNCCAL: core::cell::Cell<*mut Call> =
        const { core::cell::Cell::new(ptr::null_mut()) };
    static LAMBDA_NAME: core::cell::UnsafeCell<[u8; 73]> =
        const { core::cell::UnsafeCell::new([0; 73]) };
    static REOVIM_FUNCCAL_MADE_COPY: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
    static REOVIM_LAMBDA_COUNTER: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
    static REOVIM_USERFUNC_DEPTH: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
    static REOVIM_USERFUNC_NUMBER: core::cell::Cell<i32> =
        const { core::cell::Cell::new(0) };
    static REOVIM_USER_COMPLETION: core::cell::Cell<CompletionCursor> = const {
        core::cell::Cell::new(CompletionCursor {
            done: 0,
            changed: 0,
            item: ptr::null_mut(),
        })
    };
    static FUNCARGS: core::cell::UnsafeCell<GArray> =
        const { core::cell::UnsafeCell::new(crate::value::expression::empty_zeroed_garray()) };
    static CURRENT_FUNCCAL: core::cell::Cell<*mut Call> =
        const { core::cell::Cell::new(ptr::null_mut()) };
    static FUNCCAL_STACK: core::cell::Cell<*mut SavedCall> =
        const { core::cell::Cell::new(ptr::null_mut()) };
}

pub(crate) fn reovim_user_testing() -> bool {
    super::super::vars::vim_var_number(VV_TESTING) != 0
}

#[inline]
fn estack_top() -> *mut u8 {
    // SAFETY: `exestack` holds at least one active frame during user-function execution.
    unsafe {
        (*exestack.get())
            .data
            .cast::<u8>()
            .add((((*exestack.get()).len - 1) as usize) * 32)
    }
}

pub(super) fn reovim_userfunc_source_line() -> *mut i32 {
    estack_top().cast::<i32>()
}

pub(super) fn reovim_userfunc_source_name() -> *const u8 {
    // SAFETY: Top `estack` entry stores name pointer at byte offset 8.
    unsafe { *estack_top().add(8).cast::<*const u8>() }
}

pub(super) use super::super::debugger::retired::entry_dbg_breakpoint as reovim_userfunc_breakpoint;

pub use super::reovim_user_get_func_line as reovim_userfunc_get_func_line_unwind;

pub(super) fn print_message(code: i32, text: Option<&core::ffi::CStr>, number: i64) {
    // SAFETY: Formats a verbose user-function trace message with valid NUL-terminated strings on the main thread.
    unsafe {
        let name = reovim_userfunc_source_name();
        use crate::message::{FormatArg, smsg_fmt};
        match code {
            0 => {
                smsg_fmt(0, c"calling %s", &[FormatArg::from_ptr(name)]);
            }
            1 => {
                smsg_fmt(0, c"%s aborted", &[FormatArg::from_ptr(name)]);
            }
            2 => {
                smsg_fmt(
                    0,
                    c"%s returning #%lld",
                    &[FormatArg::from_ptr(name), FormatArg::Signed(number)],
                );
            }
            3 => {
                smsg_fmt(
                    0,
                    c"%s returning %s",
                    &[FormatArg::from_ptr(name), text.into()],
                );
            }
            4 => {
                smsg_fmt(0, c"continuing in %s", &[FormatArg::from_ptr(name)]);
            }
            _ => {}
        }
    }
}

pub(crate) fn reovim_userfunc_command_ui() -> bool {
    crate::upcalls_l6_ui::reovim_upcall_l6u_has(UI_CMDLINE)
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

pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_save_redobuff as saveRedobuff;

pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_buf_restore_redobuff as restoreRedobuff;

pub(super) use crate::upcalls::reovim_lua_free_ref as api_free_luaref;
pub(crate) use crate::upcalls::reovim_lua_set_sctx as reovim_userfunc_lua_context;
pub(super) use crate::upcalls_features::reovim_upcall_feat_ex_aborted_in_try as aborted_in_try;

pub(super) use crate::upcalls_features::reovim_upcall_feat_ex_exception_state_save as exception_state_save;

pub(super) use crate::upcalls_features::reovim_upcall_feat_ex_exception_state_clear as exception_state_clear;

pub(super) use crate::upcalls_features::reovim_upcall_feat_ex_exception_state_restore as exception_state_restore;

pub(super) use crate::upcalls::reovim_lua_typval_call as nlua_typval_call;
pub(super) use crate::upcalls::reovim_lua_typval_callable as typval_exec_lua_callable;
pub(super) use crate::upcalls_features::reovim_upcall_feat_ex_update_force_abort as update_force_abort;

/// `funcargs` (formerly reached through the removed `parser::UserHost`).
pub(crate) fn function_arguments() -> *mut GArray {
    FUNCARGS.with(core::cell::UnsafeCell::get)
}

pub mod def_host_fns {
    use super::*;

    #[inline(always)]
    pub fn number() -> *mut i32 {
        REOVIM_USERFUNC_NUMBER.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn next_number() -> i32 {
        REOVIM_USERFUNC_NUMBER.with(|c| {
            let next = c.get().wrapping_add(1);
            c.set(next);
            next
        })
    }
}

pub mod user_host {
    use super::*;

    #[inline(always)]
    pub fn table() -> *mut HashTable {
        FUNC_HASHTAB.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub fn current() -> *mut *mut Call {
        CURRENT_FUNCCAL.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn current_call() -> *mut Call {
        CURRENT_FUNCCAL.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn set_current_call(fc: *mut Call) {
        CURRENT_FUNCCAL.with(|c| c.set(fc));
    }
    #[inline(always)]
    pub(in super::super) fn has_current_call() -> bool {
        !current_call().is_null()
    }
    #[inline(always)]
    pub fn previous() -> *mut *mut Call {
        PREVIOUS_FUNCCAL.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn previous_call() -> *mut Call {
        PREVIOUS_FUNCCAL.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn set_previous_call(fc: *mut Call) {
        PREVIOUS_FUNCCAL.with(|c| c.set(fc));
    }
    #[inline(always)]
    pub fn stack() -> *mut *mut SavedCall {
        FUNCCAL_STACK.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn stack_ptr() -> *mut SavedCall {
        FUNCCAL_STACK.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn set_stack_ptr(s: *mut SavedCall) {
        FUNCCAL_STACK.with(|c| c.set(s));
    }
    #[inline(always)]
    pub fn made_copy() -> *mut i32 {
        REOVIM_FUNCCAL_MADE_COPY.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn made_copy_val() -> i32 {
        REOVIM_FUNCCAL_MADE_COPY.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn set_made_copy_val(v: i32) {
        REOVIM_FUNCCAL_MADE_COPY.with(|c| c.set(v));
    }
    #[inline(always)]
    pub fn funcargs() -> *mut GArray {
        FUNCARGS.with(core::cell::UnsafeCell::get)
    }
    #[inline(always)]
    pub fn gc() -> *const gc::GcHost {
        reovim_gc_host()
    }
    #[inline(always)]
    pub fn lambda_counter() -> *mut i32 {
        REOVIM_LAMBDA_COUNTER.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn next_lambda_counter() -> i32 {
        REOVIM_LAMBDA_COUNTER.with(|c| {
            let next = c.get().wrapping_add(1);
            c.set(next);
            next
        })
    }
    #[inline(always)]
    pub(in super::super) fn depth() -> i32 {
        REOVIM_USERFUNC_DEPTH.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn set_depth(v: i32) {
        REOVIM_USERFUNC_DEPTH.with(|c| c.set(v));
    }
    #[inline(always)]
    pub fn lambda_buffer() -> *mut u8 {
        LAMBDA_NAME.with(core::cell::UnsafeCell::get).cast()
    }
    #[inline(always)]
    pub fn script_context() -> *const parser::ScriptContext {
        globals_retired::current_sctx.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn modified_error() -> *const u8 {
        c"E454: Function list was modified".as_ptr().cast()
    }
    #[inline(always)]
    pub fn script_id() -> *const i32 {
        globals_retired::current_sctx.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn io_buffer() -> *mut u8 {
        globals_retired::IObuff.get().cast()
    }
    #[inline(always)]
    pub fn rows() -> *const i32 {
        globals_retired::Rows.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn script_count() -> *const i32 {
        script_items.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn local_usage() -> *mut *mut bool {
        super::super::super::retired::eval_lavars_used_ptr()
    }
    #[inline(always)]
    pub fn completion() -> *mut CompletionCursor {
        REOVIM_USER_COMPLETION.with(core::cell::Cell::as_ptr)
    }
    #[inline(always)]
    pub(in super::super) fn completion_get() -> CompletionCursor {
        REOVIM_USER_COMPLETION.with(core::cell::Cell::get)
    }
    #[inline(always)]
    pub(in super::super) fn completion_set(cursor: CompletionCursor) {
        REOVIM_USER_COMPLETION.with(|c| c.set(cursor));
    }
    #[inline(always)]
    pub fn lvalue() -> *const lvalue::LValueHost {
        reovim_lvalue_host()
    }
}
