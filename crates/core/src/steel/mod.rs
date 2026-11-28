//! Embedded Steel scripting core (feature `steel`, off by default).
//!
//! The functions below are the contract other workers build on. Owners: A (3면)
//! runtime/snapshot/refs/callbacks/commands, B (f4) api/convert/bridge, C (f1) loader.
//! Engine-neutral callback handles (`ScriptFn`, native callbacks) live in
//! `crate::script`, which builds without this feature.

#![allow(dead_code)]

pub(crate) mod api;
mod bridge;
mod callbacks;
pub(crate) mod commands;
mod config_cache;
pub(crate) mod convert;
pub(crate) mod core_bindings;
pub(crate) mod defaults;
mod defaults_autocmds;
mod error_format;
pub(crate) mod ffi_bindings;
pub(crate) mod filetype;
mod loader;
pub(crate) mod provider;
mod refs;
mod runtime;
pub(crate) mod schedule;
mod snapshot;

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[allow(unused_imports)]
pub(crate) use callbacks::{
    call_autocmd_ref, call_lua_ref_compat, call_ref_discard, call_ref_object, call_user_complete,
    object_to_steel, steel_to_object,
};
pub(crate) use config_cache::{BINDER_METHOD_GLOBAL, flush_pending_write, startup_cache_scope};
#[allow(unused_imports)]
pub(crate) use runtime::{VmCoreGuard, call_value, eval, global, push_vm_core, shutdown};
#[allow(unused_imports)]
pub(crate) use steel::steel_vm::VmCore;
pub(crate) use steel::{SteelErr, SteelVal};

/// Install the file dispatch hook before startup can source `init.scm`.
pub(crate) fn register_editor_hooks() {
    snapshot::register_editor_thread();
    crate::runtime::steel_loader::register_file_executor(source_file);
}

// SAFETY: the source dispatcher gives the editor thread a live C path string.
unsafe fn source_file(path: *const u8) -> bool {
    // SAFETY: the dispatcher checked the pointer and keeps the path live.
    let path = unsafe { CStr::from_ptr(path.cast()) }.to_bytes();
    match eval_file(Path::new(OsStr::from_bytes(path))) {
        Ok(()) => true,
        Err(err) => {
            report(&err);
            false
        }
    }
}

/// Whether deferred-unsafe work may run now (false inside any fast callback). Same
/// counter as Lua's `in_fast_callback`; see `crate::script::FastCallbackGuard`.
pub(crate) fn is_deferred_safe() -> bool {
    crate::script::is_deferred_safe()
}

/// Root `val` in the ref table and return its handle (`>= 1`). The caller owns the
/// handle and releases it with [`free_ref`].
pub(crate) fn register_ref(val: SteelVal) -> Result<i32, SteelErr> {
    Ok(refs::insert(val.as_rooted()))
}

/// Release a handle. Unknown ids are ignored.
pub(crate) fn free_ref(id: i32) {
    refs::remove(id);
}

/// A second handle to the same value (`-2`, `LUA_NOREF`, for unknown ids).
pub(crate) fn copy_ref(id: i32) -> i32 {
    match refs::get(id) {
        Some(val) => refs::insert(val.as_rooted()),
        None => -2,
    }
}

/// The value behind a handle, if live.
pub(crate) fn ref_value(id: i32) -> Option<SteelVal> {
    refs::get(id)
}

/// Number of live handles (leak checks).
pub(crate) fn live_ref_count() -> usize {
    refs::live_count()
}

/// Call the value rooted at `id`. Re-enters the running VM when called from inside a
/// Steel builtin. Errors and panics come back as `Err`; the caller reports them.
pub(crate) fn call_ref(id: i32, args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    call_ref_vec(id, args.to_vec())
}

/// [`call_ref`] taking ownership of the argument vector (no copy).
pub(crate) fn call_ref_vec(id: i32, args: Vec<SteelVal>) -> Result<SteelVal, SteelErr> {
    let func = refs::get(id).ok_or_else(|| runtime::generic(format!("invalid Steel ref {id}")))?;
    runtime::call_value(func, args)
}

/// Zero-argument [`call_ref`] fast path (no `Vec` allocation at depth 0).
pub(crate) fn call_ref_0(id: i32) -> Result<SteelVal, SteelErr> {
    let func = refs::get(id).ok_or_else(|| runtime::generic(format!("invalid Steel ref {id}")))?;
    runtime::call_value_0(func)
}

/// [`call_ref`] from a fast (uv) callback: marks the fast context for its duration
/// (so `is_deferred_safe()` / `vim.in_fast_event()` are false), and on error queues
/// the report to the main loop instead of emitting it. The error is also returned.
pub(crate) fn call_ref_fast(id: i32, args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let result = {
        let _fast = crate::script::FastCallbackGuard::enter();
        call_ref(id, args)
    };
    if let Err(err) = &result {
        crate::script::queue_error("Steel callback", &runtime::error_text(err));
    }
    result
}

/// Evaluate an API chunk; backs `nvim_exec_steel(code, args, arena, err)`. `args` are
/// bound to `...` as the list `rvim/args` while the chunk runs.
pub(crate) fn eval_api_chunk(code: &[u8], args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let code = core::str::from_utf8(code)
        .map_err(|_| runtime::generic("Steel source is not valid UTF-8"))?;
    if !args.is_empty() {
        runtime::with_engine(|engine| {
            engine.register_value("rvim/args", SteelVal::ListV(args.iter().cloned().collect()));
            Ok(())
        })?;
    }
    runtime::eval(code, None)
}

/// Evaluate Steel source and return the last value; backs `:steel` and `steeleval()`.
pub(crate) fn eval_str(src: &str) -> Result<SteelVal, SteelErr> {
    runtime::eval(src, None)
}

/// Module the user `init.scm` compile unit requires so its startup image caches the built-in
/// plugin definitions.
const BUILTIN_PLUGINS_MODULE: &str = "rvim/builtin_plugins";
/// Global the `init.scm` compile unit binds to the module's register function.
const BUILTIN_PLUGINS_ENTRY: &str = "rvim/%builtin-plugins-register!";
/// The module source this binary was built with.
const BUILTIN_PLUGINS_SCM: &str = include_str!("../../../../runtime/scm/rvim/builtin_plugins.scm");

/// Module the user `init.scm` compile unit requires so its startup image caches the built-in
/// ftplugin callbacks.
const BUILTIN_FTPLUGINS_MODULE: &str = "rvim/builtin_ftplugins";
/// Global the `init.scm` compile unit binds to the ftplugin register function.
const BUILTIN_FTPLUGINS_ENTRY: &str = "rvim/%builtin-ftplugins-register!";
/// The ftplugin module source this binary was built with.
const BUILTIN_FTPLUGINS_SCM: &str =
    include_str!("../../../../runtime/scm/rvim/builtin_ftplugins.scm");

/// Register native Steel built-in runtime plugins (`man`, `net`, `osc52`, `shada`, `spellfile`,
/// `editorconfig`) and `v:steel.*` ftplugin callbacks in Steel startup mode without executing Lua.
/// Calls the register functions `init.scm` already compiled; compiles the embedded source only
/// when `init.scm` did not bind them (`-u file.scm`, the module on runtimepath missing or not this
/// build's, or an error).
pub(crate) fn load_builtin_plugins() {
    // The compiler reserves the global's slot, so it reads as void when `init.scm` failed
    // before the define ran.
    let result = match runtime::global(BUILTIN_PLUGINS_ENTRY) {
        Ok(register) if register.is_function() => call_value(register, Vec::new()).map(drop),
        _ => {
            crate::startup::trace_steel_startup(c"Steel builtin plugins compile");
            eval_str(&format!(
                "{BUILTIN_PLUGINS_SCM}\n(rvim/builtin-plugins-register!)"
            ))
            .map(drop)
        }
    };
    if let Err(err) = result {
        report(&err);
    }
    let ft_result = match runtime::global(BUILTIN_FTPLUGINS_ENTRY) {
        Ok(register) if register.is_function() => call_value(register, Vec::new()).map(drop),
        _ => {
            crate::startup::trace_steel_startup(c"Steel builtin ftplugins compile");
            eval_str(&format!(
                "{BUILTIN_FTPLUGINS_SCM}\n(rvim/builtin-ftplugins-register!)"
            ))
            .map(drop)
        }
    };
    if let Err(err) = ft_result {
        report(&err);
    }
}

/// Load and evaluate a `.scm` file; backs `:steelfile` and the rtp loader (C).
pub(crate) fn eval_file(path: &Path) -> Result<(), SteelErr> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| runtime::generic(format!("{}: {e}", path.display())))?;
    if config_cache::should_cache() {
        return config_cache::eval(path, src);
    }
    if path.parent().and_then(|p| p.file_name()) == Some(OsStr::new("colors")) {
        return runtime::eval_cached_file(path, &src).map(drop);
    }
    runtime::eval(&src, Some(path)).map(drop)
}

/// Human-readable error text with source spans (for messages).
pub(crate) fn error_text(err: &SteelErr) -> String {
    runtime::error_text(err)
}

/// Report a Steel error through the Lua error message path, prefix `Steel: `.
pub(crate) fn report(err: &SteelErr) {
    crate::script::report_error("Steel", &runtime::error_text(err));
}
