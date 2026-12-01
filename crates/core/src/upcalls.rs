//! Link-time downcalls to higher layers (`R1b`).
//!
//! Every symbol declared here is already exported with `#[unsafe(no_mangle)]` by its
//! defining upper crate, so linking resolves a direct call (inlined under fat LTO)
//! with zero runtime hook tables, zero init-order hazards, and zero `nm -gU` diff.
//! Exact function signatures are checked at compile time in `crate::upcall_checks`.

use crate::allocation::Arena;
use crate::ffi::luajit::State;
use crate::garray::GArray;
use crate::script::api_object::{ApiArray, ApiError, ApiObject, ApiString};
pub use crate::script::lua_abi::RuntimeHost;
use crate::script::lua_abi::reovim_lua_runtime_host;
use crate::value::Value;
use crate::value::expression::evaluator::parser::ScriptContext;
use crate::value::expression::evaluator::userfunc::ExCommand;
use core::ffi::c_void;

#[cfg(not(test))]
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // L7 reovim-lua (`lua/executor.rs` via `runtime!` macro + `lua/executor_retired.rs`)
    pub fn reovim_lua_get_global(host: *const RuntimeHost) -> *mut State;
    pub fn reovim_lua_free_ref(ref_: i32, host: *const RuntimeHost);
    pub fn reovim_lua_copy_ref(original: i32, host: *const RuntimeHost) -> i32;
    pub fn reovim_lua_is_table(value: *const Value, host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_table_callable(value: *const Value, host: *const RuntimeHost) -> *mut u8;
    pub fn reovim_lua_typval_eval(
        text: ApiString,
        arg: *mut Value,
        result: *mut Value,
        host: *const RuntimeHost,
    );
    pub fn reovim_lua_typval_call(
        text: *const u8,
        length: usize,
        args: *mut Value,
        count: i32,
        result: *mut Value,
        host: *const RuntimeHost,
    );
    pub fn reovim_lua_typval_callable(
        ref_: i32,
        count: i32,
        args: *mut Value,
        result: *mut Value,
        host: *const RuntimeHost,
    ) -> i32;
    pub fn reovim_lua_call_ref_ctx(
        fast: bool,
        ref_: i32,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
        host: *const RuntimeHost,
    ) -> ApiObject;
    pub fn reovim_lua_call_ref(
        ref_: i32,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
        host: *const RuntimeHost,
    ) -> ApiObject;
    pub fn reovim_lua_user_expand(
        expansion: *mut c_void,
        result: *mut Value,
        host: *const RuntimeHost,
    );
    pub fn reovim_lua_expand_pat(expansion: *mut c_void, host: *const RuntimeHost);
    pub fn reovim_lua_expand_get_matches(
        count: *mut i32,
        results: *mut *mut *mut u8,
        host: *const RuntimeHost,
    ) -> i32;
    pub fn reovim_lua_execute_on_key(key: i32, typed: *mut u8, host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_set_sctx(current: *mut ScriptContext, host: *const RuntimeHost);
    pub fn reovim_lua_func_exists(name: *const u8, host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_funcref_str(
        reference: i32,
        arena: *mut Arena,
        host: *const RuntimeHost,
    ) -> *mut u8;
    pub fn reovim_lua_do_ucmd(
        user: *mut c_void,
        command: *mut ExCommand,
        preview: bool,
        host: *const RuntimeHost,
    ) -> i32;
    pub fn api_free_luaref(ref_: i32);
    pub fn nlua_exec(
        text: ApiString,
        chunkname: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
    pub fn nlua_is_deferred_safe() -> bool;
    pub fn nlua_set_sctx(current: *mut ScriptContext);
    pub fn nlua_funcref_str(ref_: i32, arena: *mut Arena) -> *mut u8;
    pub fn reovim_lua_exec_file(path: *const u8, host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_exec_ga(array: *mut GArray, name: *const u8, host: *const RuntimeHost);
    pub fn reovim_lua_init(args: *mut *mut u8, count: i32, arg0: i32, host: *const RuntimeHost);
    pub fn reovim_lua_init_defaults(host: *const RuntimeHost);
    pub fn reovim_lua_pcall(
        state: *mut State,
        nargs: i32,
        nresults: i32,
        host: *const RuntimeHost,
    ) -> i32;
    pub fn reovim_lua_run_script(
        args: *mut *mut u8,
        count: i32,
        arg0: i32,
        host: *const RuntimeHost,
    ) -> !;
    pub fn reovim_lua_ref_count(host: *const RuntimeHost) -> i32;
    pub fn reovim_lua_deferred_safe(host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_ref_is_function(ref_: i32, host: *const RuntimeHost) -> bool;
    pub fn reovim_lua_exec(
        text: ApiString,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
        host: *const RuntimeHost,
    ) -> ApiObject;
    pub fn reovim_lua_ex_lua(
        command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
        host: *const RuntimeHost,
    );
    pub fn reovim_lua_ex_luado(
        command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
        host: *const RuntimeHost,
    );
    pub fn reovim_lua_ex_luafile(
        command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
        host: *const RuntimeHost,
    );
    #[link_name = "ex_trust"]
    pub fn reovim_lua_ex_trust(
        command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
    );
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[inline(always)]
pub unsafe extern "C-unwind" fn ex_lua(
    command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
) {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_ex_lua(command, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[inline(always)]
pub unsafe extern "C-unwind" fn ex_trust(
    command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
) {
    // SAFETY: Caller guarantees `command` is a valid `exarg_T` pointer.
    unsafe { reovim_lua_ex_trust(command) }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[inline(always)]
pub unsafe extern "C-unwind" fn ex_luado(
    command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
) {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_ex_luado(command, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// `command` must be a valid `exarg_T` pointer.
#[inline(always)]
pub unsafe extern "C-unwind" fn ex_luafile(
    command: *mut crate::value::expression::evaluator::userfunc::ExCommand,
) {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_ex_luafile(command, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_exec_file` upcall.
#[inline(always)]
pub unsafe fn nlua_exec_file(path: *const u8) -> bool {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_exec_file(path, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_exec_ga` upcall.
#[inline(always)]
pub unsafe fn nlua_exec_ga(array: *mut GArray, name: *const u8) {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_exec_ga(array, name, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_init` upcall.
#[inline(always)]
pub unsafe fn nlua_init(args: *mut *mut u8, count: i32, arg0: i32) {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_init(args, count, arg0, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_init_defaults` upcall.
#[inline(always)]
pub unsafe fn nlua_init_defaults() {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_init_defaults(&raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_pcall` upcall.
#[inline(always)]
pub unsafe fn nlua_pcall(state: *mut State, nargs: i32, nresults: i32) -> i32 {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_pcall(state, nargs, nresults, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_run_script` upcall.
#[inline(always)]
pub unsafe fn nlua_run_script(args: *mut *mut u8, count: i32, arg0: i32) -> ! {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_run_script(args, count, arg0, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_copy_ref` upcall.
#[inline(always)]
pub unsafe fn api_new_luaref(original: i32) -> i32 {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe { reovim_lua_copy_ref(original, &raw const reovim_lua_runtime_host) }
}

/// # Safety
/// Forwards directly to the link-time `reovim_lua_call_ref` upcall.
#[inline(always)]
pub unsafe fn nlua_call_ref(
    ref_: i32,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    // SAFETY: `reovim_lua_runtime_host` is a static marker valid for the program lifetime.
    unsafe {
        reovim_lua_call_ref(
            ref_,
            name,
            args,
            mode,
            arena,
            error,
            &raw const reovim_lua_runtime_host,
        )
    }
}

#[cfg(test)]
pub use test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod test_stubs {
    use super::*;
    macro_rules! stub {
        ($($name:ident($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)?;)*) => {
            $(
                pub unsafe extern "C-unwind" fn $name($($arg: $ty),*) $(-> $ret)? {
                    unreachable!(concat!(stringify!($name), " is not linked in reovim-state --lib unit tests"))
                }
            )*
        };
    }
    stub! {
        reovim_lua_get_global(host: *const RuntimeHost) -> *mut State;
        reovim_lua_free_ref(ref_: i32, host: *const RuntimeHost);
        reovim_lua_copy_ref(original: i32, host: *const RuntimeHost) -> i32;
        reovim_lua_is_table(value: *const Value, host: *const RuntimeHost) -> bool;
        reovim_lua_table_callable(value: *const Value, host: *const RuntimeHost) -> *mut u8;
        reovim_lua_typval_eval(text: ApiString, arg: *mut Value, result: *mut Value, host: *const RuntimeHost);
        reovim_lua_typval_call(text: *const u8, length: usize, args: *mut Value, count: i32, result: *mut Value, host: *const RuntimeHost);
        reovim_lua_typval_callable(ref_: i32, count: i32, args: *mut Value, result: *mut Value, host: *const RuntimeHost) -> i32;
        reovim_lua_call_ref_ctx(fast: bool, ref_: i32, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError, host: *const RuntimeHost) -> ApiObject;
        reovim_lua_call_ref(ref_: i32, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError, host: *const RuntimeHost) -> ApiObject;
        reovim_lua_user_expand(expansion: *mut c_void, result: *mut Value, host: *const RuntimeHost);
        reovim_lua_expand_pat(expansion: *mut c_void, host: *const RuntimeHost);
        reovim_lua_expand_get_matches(count: *mut i32, results: *mut *mut *mut u8, host: *const RuntimeHost) -> i32;
        reovim_lua_execute_on_key(key: i32, typed: *mut u8, host: *const RuntimeHost) -> bool;
        reovim_lua_set_sctx(current: *mut ScriptContext, host: *const RuntimeHost);
        reovim_lua_func_exists(name: *const u8, host: *const RuntimeHost) -> bool;
        reovim_lua_funcref_str(reference: i32, arena: *mut Arena, host: *const RuntimeHost) -> *mut u8;
        reovim_lua_do_ucmd(user: *mut c_void, command: *mut ExCommand, preview: bool, host: *const RuntimeHost) -> i32;
        api_free_luaref(ref_: i32);
        nlua_exec(text: ApiString, chunkname: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError) -> ApiObject;
        nlua_is_deferred_safe() -> bool;
        nlua_set_sctx(current: *mut ScriptContext);
        nlua_funcref_str(ref_: i32, arena: *mut Arena) -> *mut u8;
        reovim_lua_exec_file(path: *const u8, host: *const RuntimeHost) -> bool;
        reovim_lua_exec_ga(array: *mut GArray, name: *const u8, host: *const RuntimeHost);
        reovim_lua_init(args: *mut *mut u8, count: i32, arg0: i32, host: *const RuntimeHost);
        reovim_lua_init_defaults(host: *const RuntimeHost);
        reovim_lua_pcall(state: *mut State, nargs: i32, nresults: i32, host: *const RuntimeHost) -> i32;
        reovim_lua_run_script(args: *mut *mut u8, count: i32, arg0: i32, host: *const RuntimeHost) -> !;
        reovim_lua_ref_count(host: *const RuntimeHost) -> i32;
        reovim_lua_deferred_safe(host: *const RuntimeHost) -> bool;
        reovim_lua_ref_is_function(ref_: i32, host: *const RuntimeHost) -> bool;
        reovim_lua_exec(text: ApiString, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError, host: *const RuntimeHost) -> ApiObject;
        reovim_lua_ex_lua(command: *mut ExCommand, host: *const RuntimeHost);
        reovim_lua_ex_luado(command: *mut ExCommand, host: *const RuntimeHost);
        reovim_lua_ex_luafile(command: *mut ExCommand, host: *const RuntimeHost);
        reovim_lua_ex_trust(command: *mut ExCommand);
    }
}
