//! Link-time downcalls to higher layers (`R1b`).
//!
//! Every symbol declared here is already exported with `#[unsafe(no_mangle)]` by its
//! defining upper crate, so linking resolves a direct call (inlined under fat LTO)
//! with zero runtime hook tables, zero init-order hazards, and zero `nm -gU` diff.
//! Exact function signatures are checked at compile time in `crate::upcall_checks`.

use crate::allocation::Arena;
use crate::script::api_object::{ApiError, ApiObject};
use crate::script::{Call, LuaCommand};
use crate::value::Value;
use crate::value::abi_types::Exarg;
use crate::value::abi_types::ScriptContext;
use core::ffi::CStr;

// Defined in `reovim_lua`; an owned text comes back, hence the Rust ABI.
#[cfg(not(test))]
unsafe extern "Rust" {
    pub safe fn reovim_lua_free_ref(ref_: i32);
    pub safe fn reovim_lua_copy_ref(original: i32) -> i32;
    pub safe fn reovim_lua_ref_count() -> i32;
    pub safe fn reovim_lua_ref_is_function(ref_: i32) -> bool;
    /// Whether `value` was made from a Lua table.
    pub safe fn reovim_lua_is_table(value: &Value) -> bool;
    /// The name of a new function that calls the Lua table of `value`; null if it cannot be called.
    pub safe fn reovim_lua_table_callable(value: &Value) -> Option<std::ffi::CString>;
    /// `luaeval()`; `result` keeps its value after an error.
    pub safe fn reovim_lua_typval_eval(text: &[u8], arg: &mut Value, result: &mut Value);
    /// Calls what `v:lua` names; `result` keeps its value after an error.
    pub safe fn reovim_lua_typval_call(name: &[u8], args: &mut [Value], result: &mut Value);
    /// Calls a Lua function; false after an error, which is shown.
    pub safe fn reovim_lua_typval_callable(
        reference: i32,
        args: &mut [Value],
        result: &mut Value,
    ) -> bool;
    /// Gives a key to `vim.on_key()`; true if a callback discards it.
    pub safe fn reovim_lua_execute_on_key(key: i32, typed: &mut [u8]) -> bool;
    /// Gives `context` the place of the Lua script that runs, if one does.
    pub safe fn reovim_lua_set_sctx(context: &mut ScriptContext);
    /// Whether `v:lua.{name}` is a function.
    pub safe fn reovim_lua_func_exists(name: &CStr) -> bool;
    /// Runs a file, `-` for stdin; false after an error, which is shown.
    pub safe fn reovim_lua_exec_file(path: &CStr) -> bool;
    /// Runs the lines of a script `name`.
    pub safe fn reovim_lua_exec_lines(code: &[u8], name: &CStr);
    /// Starts Lua; `args` is for `_G.arg`.
    pub safe fn reovim_lua_init(args: &[&CStr]);
    /// Sets the default mappings and autocommands.
    pub safe fn reovim_lua_init_defaults();
    /// Runs a module of the runtime at startup; an error goes to stderr.
    pub safe fn reovim_lua_require(module: &CStr);
    /// Runs the script `args[0]` without an editor.
    pub safe fn reovim_lua_run_script(args: &[&CStr]) -> !;
    /// Runs the Lua function of a user command.
    pub safe fn reovim_lua_do_ucmd(user: &LuaCommand<'_>, command: &Exarg, preview: bool) -> i32;
    /// The version of LuaJIT, or of Lua if there is no `jit`.
    pub safe fn reovim_lua_version() -> std::ffi::CString;
    /// Calls the Lua function of a reference; without an `arena` the result belongs to the caller,
    /// without an `error` an error is shown.
    pub safe fn reovim_lua_call_ref(
        reference: i32,
        call: &Call<'_>,
        arena: Option<&mut Arena>,
        error: Option<&mut ApiError>,
    ) -> ApiObject;
    /// Runs a text as a Lua chunk; the result is as that of `reovim_lua_call_ref`.
    pub safe fn reovim_lua_exec(
        code: &[u8],
        call: &Call<'_>,
        arena: Option<&mut Arena>,
        error: &mut ApiError,
    ) -> ApiObject;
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
    // L7 reovim-lua (`lua/executor.rs` and `lua/executor_retired.rs`)
    pub safe fn api_free_luaref(ref_: i32);
    pub safe fn nlua_is_deferred_safe() -> bool;
}

pub use self::reovim_lua_copy_ref as api_new_luaref;

#[cfg(test)]
pub use test_stubs::*;

#[cfg(test)]
#[allow(dead_code, unused_variables, clippy::missing_safety_doc)]
mod test_stubs {
    use super::*;
    thread_local! {
        /// What [`reovim_lua_free_ref`] was called for.
        pub static FREED_LUA_REFS: core::cell::RefCell<Vec<i32>> = const { core::cell::RefCell::new(Vec::new()) };
    }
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
        FREED_LUA_REFS.with_borrow_mut(|freed| freed.push(ref_));
    }
    pub fn reovim_lua_copy_ref(original: i32) -> i32 {
        unreachable!("reovim_lua_copy_ref is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_ref_count() -> i32 {
        unreachable!("reovim_lua_ref_count is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_ref_is_function(_reference: i32) -> bool {
        unreachable!("reovim_lua_ref_is_function is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_is_table(value: &Value) -> bool {
        unreachable!("reovim_lua_is_table is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_table_callable(value: &Value) -> Option<std::ffi::CString> {
        unreachable!("reovim_lua_table_callable is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_typval_eval(text: &[u8], arg: &mut Value, result: &mut Value) {
        unreachable!("reovim_lua_typval_eval is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_typval_call(name: &[u8], args: &mut [Value], result: &mut Value) {
        unreachable!("reovim_lua_typval_call is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_typval_callable(
        reference: i32,
        args: &mut [Value],
        result: &mut Value,
    ) -> bool {
        unreachable!("reovim_lua_typval_callable is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_execute_on_key(key: i32, typed: &mut [u8]) -> bool {
        unreachable!("reovim_lua_execute_on_key is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_set_sctx(context: &mut ScriptContext) {
        unreachable!("reovim_lua_set_sctx is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_func_exists(name: &CStr) -> bool {
        unreachable!("reovim_lua_func_exists is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_exec_file(path: &CStr) -> bool {
        unreachable!("reovim_lua_exec_file is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_exec_lines(code: &[u8], name: &CStr) {
        unreachable!("reovim_lua_exec_lines is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_init(args: &[&CStr]) {
        unreachable!("reovim_lua_init is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_init_defaults() {
        unreachable!("reovim_lua_init_defaults is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_require(module: &CStr) {
        unreachable!("reovim_lua_require is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_run_script(args: &[&CStr]) -> ! {
        unreachable!("reovim_lua_run_script is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_do_ucmd(user: &LuaCommand<'_>, command: &Exarg, preview: bool) -> i32 {
        unreachable!("reovim_lua_do_ucmd is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_version() -> std::ffi::CString {
        unreachable!("reovim_lua_version is not linked in reovim-state --lib unit tests")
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
    pub fn reovim_lua_call_ref(
        reference: i32,
        call: &Call<'_>,
        arena: Option<&mut Arena>,
        error: Option<&mut ApiError>,
    ) -> ApiObject {
        unreachable!("reovim_lua_call_ref is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_exec(
        code: &[u8],
        call: &Call<'_>,
        arena: Option<&mut Arena>,
        error: &mut ApiError,
    ) -> ApiObject {
        unreachable!("reovim_lua_exec is not linked in reovim-state --lib unit tests")
    }
    pub fn reovim_lua_funcref_text(reference: i32) -> std::ffi::CString {
        unreachable!("reovim_lua_funcref_text is not linked in reovim-state --lib unit tests")
    }
    stub! {
        api_free_luaref(ref_: i32);
        nlua_is_deferred_safe() -> bool;
    }
}
