//! R1c optional-feature hook table for the `#[cfg(feature = "steel")]` engine (L10).
//!
//! `reovim-steel` (L10) is an optional Cargo feature. Lower layers (`L0..L7`) call
//! through this table instead of importing `crate::steel::*` directly, so `L10` can
//! live in its own leaf crate above `reovim-state` without circular dependencies.
//! `crate::steel::register_editor_hooks()` populates the table once at startup.

#![allow(dead_code)]

#[cfg(feature = "steel")]
use std::sync::OnceLock;

#[cfg(feature = "steel")]
use crate::allocation::Arena;
#[cfg(feature = "steel")]
use crate::script::api_object::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString};
#[cfg(feature = "steel")]
use crate::script::{Object, ScriptError};
#[cfg(feature = "steel")]
use crate::value::Value;

/// Offset encoding for Steel UI event callbacks stored in `EventCallback.reference`.
/// Lua refs are `>= 1` (`LUA_NOREF = -2`, `LUA_REFNIL = -1`); Steel refs encode as
/// `-(steel_ref + 1000)` (`<= -1001`), keeping both namespaces completely disjoint.
pub const STEEL_UI_REF_OFFSET: i32 = 1000;

/// Decode a Steel UI callback reference from `EventCallback.reference`.
#[inline]
pub fn decode_steel_ui_ref(raw_ref: i32) -> Option<i32> {
    if raw_ref <= -STEEL_UI_REF_OFFSET {
        Some(-(raw_ref + STEEL_UI_REF_OFFSET))
    } else {
        None
    }
}

#[cfg(feature = "steel")]
type UserCompleteFn = fn(i32, &[u8], &[u8], i64) -> Result<Vec<Vec<u8>>, String>;

#[cfg(feature = "steel")]
type ProviderDetectFn = fn(&[u8], &dyn Fn(&str) -> bool) -> Option<String>;

#[cfg(feature = "steel")]
pub struct SteelHooks {
    pub free_ref: fn(i32),
    pub copy_ref: fn(i32) -> i32,
    pub ref_is_function: fn(i32) -> bool,
    pub call_ref_discard: fn(i32, &[Object]),
    pub call_ref_detaches: fn(i32, &[Object]) -> bool,
    pub call_buf_update_ref: unsafe fn(i32, *const u8, ApiArray, i32) -> bool,
    pub call_ref_scalar: fn(i32, &[Object]) -> Result<Object, ScriptError>,
    pub call_ref_object: fn(i32, &[Object]) -> Result<Object, ScriptError>,
    pub call_autocmd_ref: unsafe fn(i32, ApiDict) -> bool,
    pub call_lua_ref_compat:
        unsafe fn(bool, i32, *const u8, ApiArray, i32, *mut Arena, *mut ApiError) -> ApiObject,
    pub call_user_complete: UserCompleteFn,
    pub call_notify_handler: unsafe fn(ApiString, i64, ApiDict) -> Option<Result<(), String>>,
    pub execute_on_key: unsafe fn(i32, *mut u8) -> bool,
    pub invoke_ui_event: unsafe fn(bool, i32, *const u8, ApiArray, *mut ApiError) -> ApiObject,
    pub load_builtin_plugins: fn(),
    pub flush_pending_write: fn(),
    pub spawn_deferred_at_exit: fn(),
    pub config_written: fn(&std::path::Path),
    pub enter_startup_cache_scope: fn() -> bool,
    pub exit_startup_cache_scope: fn(bool),
    pub init_defaults: unsafe fn(),
    pub dump_defaults_stats: fn(),
    pub eval_native_statusline_fn: fn(&[u8]) -> Option<String>,
    pub intercept_runtime_filetype_lua: fn(&[u8]) -> bool,
    pub intercept_runtime_vim_script: fn(&[u8]) -> bool,
    pub provider_detect: ProviderDetectFn,
    pub provider_define_script: fn(&[u8], &str) -> Option<String>,
    pub has_lua_override: fn(&[u8]) -> bool,
    pub call_lua_override: unsafe fn(&[u8], *mut Value, i32, *mut Value),
    pub call_named: unsafe fn(&[u8], *mut Value, i32, *mut Value),
    pub function_exists: fn(&[u8]) -> bool,
}

#[cfg(feature = "steel")]
static STEEL_HOOKS: OnceLock<SteelHooks> = OnceLock::new();

#[cfg(feature = "steel")]
pub fn register(hooks: SteelHooks) {
    let _ = STEEL_HOOKS.set(hooks);
}

#[cfg(feature = "steel")]
pub struct StartupCacheScope(Option<bool>);

#[cfg(feature = "steel")]
impl Drop for StartupCacheScope {
    fn drop(&mut self) {
        if let Some(prev) = self.0.take()
            && let Some(hooks) = STEEL_HOOKS.get()
        {
            (hooks.exit_startup_cache_scope)(prev);
        }
    }
}

#[cfg(feature = "steel")]
pub fn startup_cache_scope() -> StartupCacheScope {
    StartupCacheScope(STEEL_HOOKS.get().map(|h| (h.enter_startup_cache_scope)()))
}

#[cfg(feature = "steel")]
pub fn free_ref(id: i32) {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.free_ref)(id);
    }
}

#[cfg(feature = "steel")]
pub fn copy_ref(id: i32) -> i32 {
    STEEL_HOOKS.get().map_or(-2, |h| (h.copy_ref)(id))
}

#[cfg(feature = "steel")]
pub fn ref_is_function(id: i32) -> bool {
    STEEL_HOOKS.get().is_some_and(|h| (h.ref_is_function)(id))
}

#[cfg(feature = "steel")]
pub fn call_ref_discard(id: i32, args: &[Object]) {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.call_ref_discard)(id, args);
    }
}

/// Call a Steel detach-style callback; `true` only when it returned exactly `#t`.
#[cfg(feature = "steel")]
pub fn call_ref_detaches(id: i32, args: &[Object]) -> bool {
    STEEL_HOOKS
        .get()
        .is_some_and(|h| (h.call_ref_detaches)(id, args))
}

/// Zero-allocation Steel `buf_updates` callback (`on_lines`/`on_bytes`/`on_changedtick`/etc.).
///
/// # Safety
/// `name` is a valid NUL-terminated static C string; `args.items` holds `args.size` live `ApiObject`s.
#[cfg(feature = "steel")]
pub unsafe fn call_buf_update_ref(id: i32, name: *const u8, args: ApiArray, mode: i32) -> bool {
    STEEL_HOOKS
        .get()
        .is_some_and(|h| unsafe { (h.call_buf_update_ref)(id, name, args, mode) })
}

#[cfg(feature = "steel")]
pub fn call_ref_scalar(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    match STEEL_HOOKS.get() {
        Some(h) => (h.call_ref_scalar)(id, args),
        None => Err(ScriptError::new("Steel hooks not registered")),
    }
}

#[cfg(feature = "steel")]
pub fn call_ref_object(id: i32, args: &[Object]) -> Result<Object, ScriptError> {
    match STEEL_HOOKS.get() {
        Some(h) => (h.call_ref_object)(id, args),
        None => Err(ScriptError::new("Steel hooks not registered")),
    }
}

#[cfg(feature = "steel")]
pub unsafe fn call_autocmd_ref(id: i32, args: ApiDict) -> bool {
    match STEEL_HOOKS.get() {
        // SAFETY: caller upholds `call_autocmd_ref` preconditions on `args`.
        Some(h) => unsafe { (h.call_autocmd_ref)(id, args) },
        None => false,
    }
}

#[cfg(feature = "steel")]
pub unsafe fn call_lua_ref_compat(
    fast: bool,
    id: i32,
    name: *const u8,
    args: ApiArray,
    mode: i32,
    arena: *mut Arena,
    error: *mut ApiError,
) -> ApiObject {
    match STEEL_HOOKS.get() {
        // SAFETY: caller upholds `call_lua_ref_compat` pointer and arena preconditions.
        Some(h) => unsafe { (h.call_lua_ref_compat)(fast, id, name, args, mode, arena, error) },
        None => ApiObject {
            kind: 0,
            data: ApiData { integer: 0 },
        },
    }
}

#[cfg(feature = "steel")]
pub fn call_user_complete(
    id: i32,
    pattern: &[u8],
    line: &[u8],
    column: i64,
) -> Result<Vec<Vec<u8>>, String> {
    match STEEL_HOOKS.get() {
        Some(h) => (h.call_user_complete)(id, pattern, line, column),
        None => Ok(Vec::new()),
    }
}

#[cfg(feature = "steel")]
pub unsafe fn call_notify_handler(
    msg: ApiString,
    level: i64,
    opts: ApiDict,
) -> Option<Result<(), String>> {
    let h = STEEL_HOOKS.get()?;
    // SAFETY: caller upholds live `msg` and `opts` API values.
    unsafe { (h.call_notify_handler)(msg, level, opts) }
}

#[cfg(feature = "steel")]
pub unsafe fn execute_on_key(key: i32, typed: *mut u8) -> bool {
    match STEEL_HOOKS.get() {
        // SAFETY: caller upholds `typed` pointer precondition.
        Some(h) => unsafe { (h.execute_on_key)(key, typed) },
        None => false,
    }
}

#[cfg(feature = "steel")]
pub unsafe fn invoke_ui_event(
    fast: bool,
    steel_ref: i32,
    name: *const u8,
    args: ApiArray,
    error: *mut ApiError,
) -> ApiObject {
    match STEEL_HOOKS.get() {
        // SAFETY: caller upholds `name` and `error` pointer preconditions.
        Some(h) => unsafe { (h.invoke_ui_event)(fast, steel_ref, name, args, error) },
        None => ApiObject {
            kind: 0,
            data: ApiData { integer: 0 },
        },
    }
}

#[cfg(feature = "steel")]
pub fn load_builtin_plugins() {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.load_builtin_plugins)();
    }
}

#[cfg(feature = "steel")]
pub fn flush_pending_write() {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.flush_pending_write)();
    }
}

#[cfg(feature = "steel")]
pub fn spawn_deferred_at_exit() {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.spawn_deferred_at_exit)();
    }
}

#[cfg(feature = "steel")]
pub fn config_written(path: &std::path::Path) {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.config_written)(path);
    }
}

#[cfg(feature = "steel")]
pub unsafe fn init_defaults() {
    if let Some(h) = STEEL_HOOKS.get() {
        // SAFETY: caller invokes on the editor main thread during startup.
        unsafe { (h.init_defaults)() };
    }
}

#[cfg(feature = "steel")]
pub fn dump_defaults_stats() {
    if let Some(h) = STEEL_HOOKS.get() {
        (h.dump_defaults_stats)();
    }
}

#[cfg(feature = "steel")]
pub fn eval_native_statusline_fn(name: &[u8]) -> Option<String> {
    STEEL_HOOKS
        .get()
        .and_then(|h| (h.eval_native_statusline_fn)(name))
}

#[cfg(feature = "steel")]
pub fn intercept_runtime_filetype_lua(path: &[u8]) -> bool {
    STEEL_HOOKS
        .get()
        .is_some_and(|h| (h.intercept_runtime_filetype_lua)(path))
}

#[cfg(feature = "steel")]
pub fn intercept_runtime_vim_script(path: &[u8]) -> bool {
    STEEL_HOOKS
        .get()
        .is_some_and(|h| (h.intercept_runtime_vim_script)(path))
}

#[cfg(feature = "steel")]
pub fn provider_detect(provider: &[u8], host_prog_set: &dyn Fn(&str) -> bool) -> Option<String> {
    STEEL_HOOKS
        .get()
        .and_then(|h| (h.provider_detect)(provider, host_prog_set))
}

#[cfg(feature = "steel")]
pub fn provider_define_script(provider: &[u8], prog: &str) -> Option<String> {
    STEEL_HOOKS
        .get()
        .and_then(|h| (h.provider_define_script)(provider, prog))
}

#[cfg(feature = "steel")]
pub fn has_lua_override(name: &[u8]) -> bool {
    STEEL_HOOKS
        .get()
        .is_some_and(|h| (h.has_lua_override)(name))
}

#[cfg(feature = "steel")]
pub unsafe fn call_lua_override(name: &[u8], args: *mut Value, argc: i32, ret: *mut Value) {
    if let Some(h) = STEEL_HOOKS.get() {
        // SAFETY: caller owns `argc` initialized arguments and writable `ret`.
        unsafe { (h.call_lua_override)(name, args, argc, ret) };
    }
}

#[cfg(feature = "steel")]
pub unsafe fn call_named(name: &[u8], args: *mut Value, argc: i32, ret: *mut Value) {
    if let Some(h) = STEEL_HOOKS.get() {
        // SAFETY: caller owns `argc` initialized arguments and writable `ret`.
        unsafe { (h.call_named)(name, args, argc, ret) };
    }
}

#[cfg(feature = "steel")]
pub fn function_exists(name: &[u8]) -> bool {
    STEEL_HOOKS.get().is_some_and(|h| (h.function_exists)(name))
}
