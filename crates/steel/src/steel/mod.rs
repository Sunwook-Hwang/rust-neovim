//! Embedded Steel scripting core (feature `steel`, off by default).
//!
//! The functions below are the contract other workers build on. Owners: A (3면)
//! runtime/snapshot/refs/callbacks/commands, B (f4) api/convert/bridge, C (f1) loader.
//! Engine-neutral callback handles (`ScriptFn`, native callbacks) live in
//! `crate::script`, which builds without this feature.

#![allow(dead_code)]

pub mod api;
mod bridge;
pub(crate) mod buffer_lines;
mod cache_gc;
mod cache_rebuild;
mod callbacks;
pub(crate) mod commands;
mod config_cache;
pub(crate) mod convert;
pub(crate) mod core_bindings;
pub(crate) mod defaults;
mod defaults_autocmds;
mod embedded_images;
mod error_format;
pub(crate) mod ffi_bindings;
pub(crate) mod filetype;
pub(crate) mod provider;
mod refs;
mod runtime;
pub(crate) mod schedule;
mod snapshot;
pub mod theme_json;
pub(crate) mod ui_module;
pub(crate) mod wait_module;

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(crate) use cache_rebuild::{config_written, spawn_deferred_at_exit};
#[allow(unused_imports)]
pub use callbacks::{
    call_autocmd_ref, call_buf_update_ref, call_lua_ref_compat, call_ref_detaches,
    call_ref_discard, call_ref_object, call_ref_scalar, call_user_complete, object_to_steel,
    steel_to_object,
};
pub(crate) use config_cache::{BINDER_METHOD_GLOBAL, flush_pending_write};
#[allow(unused_imports)]
pub(crate) use runtime::{VmCoreGuard, call_value, eval, global, push_vm_core, shutdown};
#[allow(unused_imports)]
pub(crate) use steel::steel_vm::VmCore;
pub(crate) use steel::{SteelErr, SteelVal};

/// Link-time upcall target invoked once by `startup::entry` before sourcing `init.scm`.
#[unsafe(export_name = "reovim_upcall_l10_register_editor_hooks")]
pub unsafe extern "C-unwind" fn reovim_upcall_l10_register_editor_hooks() {
    register_editor_hooks();
}

/// Install the file dispatch hook and R1c Steel hook table before startup can source `init.scm`.
pub(crate) fn register_editor_hooks() {
    snapshot::register_editor_thread();
    crate::runtime::steel_loader::register_file_executor(source_file);
    register_script_hooks();
}

/// Install the R1c Steel hook table that `reovim-state`'s `script` layer calls through
/// (ref free/copy/call). Lib tests call this alone: they have no editor startup.
pub(crate) fn register_script_hooks() {
    crate::script::steel_hooks::register(crate::script::steel_hooks::SteelHooks {
        free_ref,
        copy_ref,
        ref_is_function: |id| ref_value(id).is_some_and(|v| v.is_function()),
        call_ref_discard,
        call_ref_detaches,
        call_buf_update_ref,
        call_ref_object,
        call_ref_scalar,
        call_autocmd_ref,
        call_lua_ref_compat,
        call_user_complete: |id, pattern, line, column| {
            call_user_complete(id, pattern, line, column).map_err(|e| error_text(&e))
        },
        call_notify_handler: commands::call_notify_handler,
        execute_on_key: schedule::execute_on_key,
        invoke_ui_event: core_bindings::invoke_ui_event,
        load_builtin_plugins,
        flush_pending_write,
        spawn_deferred_at_exit,
        config_written,
        enter_startup_cache_scope: config_cache::enter_startup_cache_scope,
        exit_startup_cache_scope: config_cache::exit_startup_cache_scope,
        init_defaults: defaults::init_defaults,
        dump_defaults_stats: defaults::dump_defaults_stats,
        eval_native_statusline_fn: defaults::eval_native_statusline_fn,
        intercept_runtime_filetype_lua: filetype::intercept_runtime_filetype_lua,
        intercept_runtime_vim_script: filetype::intercept_runtime_vim_script,
        provider_detect: |p, host_prog_set| provider::detect(p, host_prog_set),
        provider_define_script: provider::define_script,
        has_lua_override: |name| commands::lua_override_for(name).is_some(),
        call_lua_override: |name, args, argc, ret| {
            if let Some(function) = commands::lua_override_for(name) {
                // SAFETY: caller owns `argc` initialized arguments and writable `ret`.
                unsafe { commands::call_function(function, args, argc, ret) };
            }
        },
        call_named: commands::call_named,
        function_exists: commands::function_exists,
    });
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
pub fn free_ref(id: i32) {
    refs::remove(id);
}

/// A second handle to the same value (`-2`, `LUA_NOREF`, for unknown ids).
pub fn copy_ref(id: i32) -> i32 {
    match refs::get(id) {
        Some(val) => refs::insert(val.as_rooted()),
        None => -2,
    }
}

/// The value behind a handle, if live.
pub fn ref_value(id: i32) -> Option<SteelVal> {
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

/// Slice-based [`call_ref`] fast path (no `Vec` allocation at depth 0).
pub(crate) fn call_ref_slice(id: i32, args: &mut [SteelVal]) -> Result<SteelVal, SteelErr> {
    let func = refs::get(id).ok_or_else(|| runtime::generic(format!("invalid Steel ref {id}")))?;
    runtime::call_value_slice(func, args)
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
///
/// When `init.scm` already ran (`runtime::is_initialized()`), calls the register functions
/// compiled into `init.image`. When no `init.scm` ran (`--clean`, `-u NONE`, or empty config),
/// installs lightweight pure-Rust guards/autocmds without booting the Steel VM and defers both
/// `builtin_plugins` and `builtin_ftplugins` to first use (loading pre-compiled `rvim.image`).
pub(crate) fn load_builtin_plugins() {
    if !runtime::is_initialized() {
        PENDING_BUILTIN_PLUGINS.set(true);
        PENDING_BUILTIN_FTPLUGINS.set(true);
        register_lazy_builtin_plugin_stubs();
        return;
    }
    if let Ok(register) = runtime::global(BUILTIN_PLUGINS_ENTRY)
        && register.is_function()
    {
        if let Err(err) = call_value(register, Vec::new()) {
            report(&err);
        }
    } else {
        PENDING_BUILTIN_PLUGINS.set(true);
        ensure_builtin_plugins_loaded();
    }
    if let Ok(register) = runtime::global(BUILTIN_FTPLUGINS_ENTRY)
        && register.is_function()
    {
        if let Err(err) = call_value(register, Vec::new()) {
            report(&err);
        }
    } else {
        PENDING_BUILTIN_FTPLUGINS.set(true);
    }
    runtime::drop_compiler_state_after_init();
}

thread_local! {
    static PENDING_BUILTIN_PLUGINS: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    static PENDING_BUILTIN_FTPLUGINS: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    /// Bitmask of `g:loaded_*` vars set by `register_lazy_builtin_plugin_stubs()` so
    /// `ensure_builtin_plugins_loaded()` clears only its own placeholders before invoking
    /// `rvim/builtin-plugins-register!`, preserving any user-pre-set guards.
    static LAZY_GUARD_MASK: core::cell::Cell<u8> = const { core::cell::Cell::new(0) };
}

const GUARD_MAN: u8 = 1 << 0;
const GUARD_NET: u8 = 1 << 1;
const GUARD_SHADA: u8 = 1 << 2;
const GUARD_SPELLFILE: u8 = 1 << 3;

#[cold]
#[inline(never)]
fn ensure_runtime_image_for_builtins() {
    let _ = runtime::with_engine(|engine| {
        let bound = engine
            .extract_value(BUILTIN_PLUGINS_ENTRY)
            .is_ok_and(|v| v.is_function())
            || engine
                .extract_value(BUILTIN_FTPLUGINS_ENTRY)
                .is_ok_and(|v| v.is_function());
        if !bound {
            let _ = config_cache::try_apply_runtime_hot_image(engine);
        }
        Ok(())
    });
}

#[cold]
#[inline(never)]
fn invoke_or_compile_builtin(
    entry: &str,
    trace: &'static core::ffi::CStr,
    scm: &str,
    call_expr: &str,
) {
    ensure_runtime_image_for_builtins();
    let result = match runtime::global(entry) {
        Ok(register) if register.is_function() => call_value(register, Vec::new()).map(drop),
        _ => {
            let res = eval_str(&format!("{scm}\n{call_expr}")).map(drop);
            crate::startup::trace_steel_startup(trace);
            res
        }
    };
    if let Err(err) = result {
        report(&err);
    }
    if runtime::depth() == 0 {
        runtime::drop_compiler_state_after_init();
    }
}

#[cold]
#[inline(never)]
pub(crate) fn ensure_builtin_plugins_loaded() {
    if !PENDING_BUILTIN_PLUGINS.replace(false) {
        return;
    }
    let mask = LAZY_GUARD_MASK.replace(0);
    for (bit, name) in [
        (GUARD_MAN, "loaded_man"),
        (GUARD_NET, "loaded_nvim_net_plugin"),
        (GUARD_SHADA, "loaded_shada_plugin"),
        (GUARD_SPELLFILE, "loaded_spellfile_plugin"),
    ] {
        if mask & bit != 0 {
            let _ = crate::runtime_rs::lsp::api::call(
                "nvim_del_var",
                &[crate::script::Object::Str(name.to_owned())],
            );
        }
    }
    invoke_or_compile_builtin(
        BUILTIN_PLUGINS_ENTRY,
        c"Steel builtin plugins compile",
        BUILTIN_PLUGINS_SCM,
        "(rvim/builtin-plugins-register!)",
    );
}

#[cold]
#[inline(never)]
pub(crate) fn ensure_builtin_ftplugins_loaded() {
    if !PENDING_BUILTIN_FTPLUGINS.replace(false) {
        return;
    }
    invoke_or_compile_builtin(
        BUILTIN_FTPLUGINS_ENTRY,
        c"Steel builtin ftplugins compile",
        BUILTIN_FTPLUGINS_SCM,
        "(rvim/builtin-ftplugins-register!)",
    );
}

#[cold]
#[inline(never)]
fn global_var_exists(name: &str) -> bool {
    crate::runtime_rs::lsp::api::call(
        "nvim_get_var",
        &[crate::script::Object::Str(name.to_owned())],
    )
    .is_ok()
}

#[cold]
#[inline(never)]
fn global_var_truthy(name: &str) -> bool {
    match crate::runtime_rs::lsp::api::call(
        "nvim_get_var",
        &[crate::script::Object::Str(name.to_owned())],
    ) {
        Ok(crate::script::Object::Bool(b)) => b,
        Ok(crate::script::Object::Int(i)) => i != 0,
        Ok(crate::script::Object::Str(s)) => !s.is_empty(),
        Ok(crate::script::Object::Nil) | Err(_) => false,
        Ok(_) => true,
    }
}

#[cold]
#[inline(never)]
fn retrigger_lazy_group(group: &str, ev: &crate::script::AutocmdEvent) {
    ensure_builtin_plugins_loaded();
    let mut opts = vec![(
        "group".to_owned(),
        crate::script::Object::Str(group.to_owned()),
    )];
    if ev.buf > 0 {
        opts.push((
            "buffer".to_owned(),
            crate::script::Object::Int(ev.buf.into()),
        ));
    }
    let _ = crate::runtime_rs::lsp::api::call(
        "nvim_exec_autocmds",
        &[
            crate::script::Object::Str(ev.event.clone()),
            crate::script::Object::Dict(opts),
        ],
    );
}

#[cold]
#[inline(never)]
fn register_lazy_group(group_name: &'static str, specs: &[(&[&str], &[&str], &str)]) {
    use crate::api::autocmd::{AutocmdOptions, create_autocmd};
    use crate::script::{NativeEvent, NativeResult, Object, ScriptFn, native};

    let Ok(group) = crate::runtime_rs::lsp::api::call(
        "nvim_create_augroup",
        &[
            Object::Str(group_name.to_owned()),
            Object::Dict(vec![("clear".to_owned(), Object::Bool(true))]),
        ],
    ) else {
        return;
    };
    let cb = native::register(move |event| {
        if let NativeEvent::Autocmd(ev) = event {
            retrigger_lazy_group(group_name, ev);
        }
        NativeResult::Keep
    });
    for &(events, pattern, desc) in specs {
        let _ = create_autocmd(
            events,
            AutocmdOptions {
                group: Some(group.clone()),
                pattern,
                desc: if desc.is_empty() { None } else { Some(desc) },
                ..Default::default()
            },
            ScriptFn::native(cb),
        );
    }
}

#[cold]
#[inline(never)]
fn set_g_var(name: &str, val: crate::script::Object) {
    let _ = crate::runtime_rs::lsp::api::call(
        "nvim_set_var",
        &[crate::script::Object::Str(name.to_owned()), val],
    );
}

#[cold]
#[inline(never)]
fn register_lazy_builtin_plugin_stubs() {
    use crate::script::Object;

    let mut mask = 0u8;

    // 1. plugin/man.lua (already 100% native Rust via runtime_rs/man.rs)
    if !global_var_exists("loaded_man") {
        set_g_var("loaded_man", Object::Bool(true));
        let _ = crate::runtime_rs::lsp::api::call(
            "nvim_create_user_command",
            &[
                Object::Str("Man".to_owned()),
                Object::Str(
                    "call v:steel._rvim_man_cmd(<bang>0, <range> ? <count> : -1, <q-mods>, [<f-args>])"
                        .to_owned(),
                ),
                Object::Dict(vec![
                    ("bang".to_owned(), Object::Bool(true)),
                    ("bar".to_owned(), Object::Bool(true)),
                    ("range".to_owned(), Object::Bool(true)),
                    ("addr".to_owned(), Object::Str("other".to_owned())),
                    ("nargs".to_owned(), Object::Str("*".to_owned())),
                ]),
            ],
        );
        let _ = crate::runtime_rs::man::register_autocmds();
        mask |= GUARD_MAN;
    }

    // 2. plugin/osc52.lua (native Rust so UIEnter in `--clean` never boots Steel)
    crate::runtime_rs::plugins::osc52::register_live_autocmds();

    // 3. plugin/editorconfig.lua (native Rust so the first file under `.editorconfig`
    //    or a `:terminal` never boots Steel)
    crate::runtime_rs::plugins::editorconfig::register_native();

    type LazyAutocmdSpec = (
        &'static [&'static str],
        &'static [&'static str],
        &'static str,
    );
    type LazyGroupSpec = (
        &'static str,
        u8,
        &'static str,
        bool,
        &'static [LazyAutocmdSpec],
    );
    const SHADA_PATS: &[&str] = &["*.shada", "*.shada.tmp.[a-z]"];
    const URL_PATS: &[&str] = &["http://*", "https://*"];
    const GROUPS: &[LazyGroupSpec] = &[
        (
            "nvim.net.remotefile",
            GUARD_NET,
            "loaded_nvim_net_plugin",
            false,
            &[
                (
                    &["BufReadCmd"],
                    URL_PATS,
                    "Edit remote files (:edit https://example.com)",
                ),
                (
                    &["FileReadCmd"],
                    URL_PATS,
                    "Read remote files (:read https://example.com)",
                ),
            ],
        ),
        (
            "nvim.shada",
            GUARD_SHADA,
            "loaded_shada_plugin",
            true,
            &[
                (&["BufReadCmd"], SHADA_PATS, ""),
                (&["FileReadCmd"], SHADA_PATS, ""),
                (&["BufWriteCmd"], SHADA_PATS, ""),
                (&["FileWriteCmd", "FileAppendCmd"], SHADA_PATS, ""),
                (&["SourceCmd"], SHADA_PATS, ""),
            ],
        ),
        (
            "nvim.spellfile",
            GUARD_SPELLFILE,
            "loaded_spellfile_plugin",
            false,
            &[(
                &["SpellFileMissing"],
                &[],
                "Download missing spell files when setting spelllang",
            )],
        ),
    ];

    for &(group, bit, guard_var, int_guard, specs) in GROUPS {
        if !guard_var.is_empty() {
            let blocked = if int_guard {
                global_var_truthy(guard_var)
            } else {
                global_var_exists(guard_var)
            };
            if blocked {
                continue;
            }
            set_g_var(
                guard_var,
                if int_guard {
                    Object::Int(1)
                } else {
                    Object::Bool(true)
                },
            );
            mask |= bit;
        }
        register_lazy_group(group, specs);
    }

    LAZY_GUARD_MASK.set(mask);
}

/// Load and evaluate a `.scm` file; backs `:steelfile` and the rtp loader (C).
pub(crate) fn eval_file(path: &Path) -> Result<(), SteelErr> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| runtime::generic(format!("{}: {e}", path.display())))?;
    if config_cache::should_cache() {
        return config_cache::eval(path, src);
    }
    if let Some(res) = config_cache::eval_post_startup_requires(path, &src) {
        return res;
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
