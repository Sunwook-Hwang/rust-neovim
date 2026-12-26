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
use crate::value::Value;
use crate::value::abi_types::Exarg;
use crate::value::abi_types::ScriptContext;
use core::ffi::c_void;

// Defined in `reovim_lua`; an owned text comes back, hence the Rust ABI.
#[cfg(not(test))]
unsafe extern "Rust" {
    /// Runs the Lua function of a user command.
    pub fn reovim_lua_do_ucmd(user: *mut c_void, command: &Exarg, preview: bool) -> i32;
    pub safe fn reovim_lua_funcref_text(reference: i32) -> std::ffi::CString;
    /// Calls the Lua completion function of a user command; `result` gets what it returns.
    pub safe fn reovim_lua_user_expand(xp: &reovim_base::expand::Expand, result: &mut Value);
    /// Lets `vim._expand_pat` find the matches of a Lua command and where they start.
    pub safe fn reovim_lua_expand_pat(xp: &reovim_base::expand::Expand);
    /// The names the last `reovim_lua_expand_pat` found.
    pub safe fn reovim_lua_expand_get_matches() -> Option<reovim_base::found_names::FoundNames>;
}

#[cfg(not(test))]
#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    // L7 reovim-lua (`lua/executor.rs` via `runtime!` macro + `lua/executor_retired.rs`)
    pub fn reovim_lua_get_global() -> *mut State;
    pub safe fn reovim_lua_free_ref(ref_: i32);
    pub safe fn reovim_lua_copy_ref(original: i32) -> i32;
    pub fn reovim_lua_is_table(value: *const Value) -> bool;
    pub fn reovim_lua_table_callable(value: *const Value) -> *mut u8;
    pub fn reovim_lua_typval_eval(text: ApiString, arg: *mut Value, result: *mut Value);
    pub fn reovim_lua_typval_call(
        text: *const u8,
        length: usize,
        args: *mut Value,
        count: i32,
        result: *mut Value,
    );
    pub fn reovim_lua_typval_callable(
        ref_: i32,
        count: i32,
        args: *mut Value,
        result: *mut Value,
    ) -> i32;
    pub fn reovim_lua_call_ref_ctx(
        fast: bool,
        ref_: i32,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
    pub fn reovim_lua_call_ref(
        ref_: i32,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
    pub fn reovim_lua_execute_on_key(key: i32, typed: *mut u8) -> bool;
    pub fn reovim_lua_set_sctx(current: *mut ScriptContext);
    pub fn reovim_lua_func_exists(name: *const u8) -> bool;
    pub fn api_free_luaref(ref_: i32);
    pub fn nlua_exec(
        text: ApiString,
        chunkname: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
    pub safe fn nlua_is_deferred_safe() -> bool;
    pub fn nlua_set_sctx(current: *mut ScriptContext);
    pub fn reovim_lua_exec_file(path: *const u8) -> bool;
    pub fn reovim_lua_exec_ga(array: *mut GArray, name: *const u8);
    pub fn reovim_lua_init(args: *mut *mut u8, count: i32, arg0: i32);
    pub fn reovim_lua_init_defaults();
    pub fn reovim_lua_pcall(state: *mut State, nargs: i32, nresults: i32) -> i32;
    pub fn reovim_lua_run_script(args: *mut *mut u8, count: i32, arg0: i32) -> !;
    pub fn reovim_lua_ref_count() -> i32;
    pub fn reovim_lua_ref_is_function(ref_: i32) -> bool;
    pub fn reovim_lua_exec(
        text: ApiString,
        name: *const u8,
        args: ApiArray,
        mode: i32,
        arena: *mut Arena,
        error: *mut ApiError,
    ) -> ApiObject;
}

pub use self::{
    reovim_lua_call_ref as nlua_call_ref, reovim_lua_copy_ref as api_new_luaref,
    reovim_lua_exec_file as nlua_exec_file, reovim_lua_exec_ga as nlua_exec_ga,
    reovim_lua_init as nlua_init, reovim_lua_init_defaults as nlua_init_defaults,
    reovim_lua_pcall as nlua_pcall, reovim_lua_run_script as nlua_run_script,
};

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
    pub fn reovim_lua_free_ref(ref_: i32) {
        unreachable!("reovim_lua_free_ref is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_copy_ref(original: i32) -> i32 {
        unreachable!("reovim_lua_copy_ref is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_user_expand(xp: &reovim_base::expand::Expand, result: &mut Value) {
        unreachable!("reovim_lua_user_expand is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_expand_pat(xp: &reovim_base::expand::Expand) {
        unreachable!("reovim_lua_expand_pat is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_expand_get_matches() -> Option<reovim_base::found_names::FoundNames> {
        unreachable!("reovim_lua_expand_get_matches is not linked in reovim-state --lib unit tests")
    }
    pub unsafe fn reovim_lua_do_ucmd(_: *mut c_void, _: &Exarg, _: bool) -> i32 {
        unreachable!("reovim_lua_do_ucmd is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_funcref_text(reference: i32) -> std::ffi::CString {
        unreachable!("reovim_lua_funcref_text is not linked in reovim-state --lib unit tests")
    }
    stub! {
        reovim_lua_get_global() -> *mut State;
        reovim_lua_is_table(value: *const Value) -> bool;
        reovim_lua_table_callable(value: *const Value) -> *mut u8;
        reovim_lua_typval_eval(text: ApiString, arg: *mut Value, result: *mut Value);
        reovim_lua_typval_call(text: *const u8, length: usize, args: *mut Value, count: i32, result: *mut Value);
        reovim_lua_typval_callable(ref_: i32, count: i32, args: *mut Value, result: *mut Value) -> i32;
        reovim_lua_call_ref_ctx(fast: bool, ref_: i32, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError) -> ApiObject;
        reovim_lua_call_ref(ref_: i32, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError) -> ApiObject;
        reovim_lua_execute_on_key(key: i32, typed: *mut u8) -> bool;
        reovim_lua_set_sctx(current: *mut ScriptContext);
        reovim_lua_func_exists(name: *const u8) -> bool;
        api_free_luaref(ref_: i32);
        nlua_exec(text: ApiString, chunkname: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError) -> ApiObject;
        nlua_is_deferred_safe() -> bool;
        nlua_set_sctx(current: *mut ScriptContext);
        reovim_lua_exec_file(path: *const u8) -> bool;
        reovim_lua_exec_ga(array: *mut GArray, name: *const u8);
        reovim_lua_init(args: *mut *mut u8, count: i32, arg0: i32);
        reovim_lua_init_defaults();
        reovim_lua_pcall(state: *mut State, nargs: i32, nresults: i32) -> i32;
        reovim_lua_run_script(args: *mut *mut u8, count: i32, arg0: i32) -> !;
        reovim_lua_ref_count() -> i32;
        reovim_lua_ref_is_function(ref_: i32) -> bool;
        reovim_lua_exec(text: ApiString, name: *const u8, args: ApiArray, mode: i32, arena: *mut Arena, error: *mut ApiError) -> ApiObject;
    }
}
