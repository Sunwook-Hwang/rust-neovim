//! Owner B (f4): generated `steel_api_*` bindings, `nvim_exec_steel`, and
//! builtin module registry (`register_builtin_modules`).

#![allow(
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    clippy::missing_safety_doc
)]

use core::ffi::c_void;
use core::ptr;
use core::slice;

use steel::rerrs::ErrorKind;
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::steel_vm::engine::Engine;
use steel::{SteelErr, SteelVal};

use crate::allocation::Arena;
use crate::api::dispatch_retired::*;
use crate::api::helpers::{
    Key, api_free_dict, api_free_object, api_free_string, entry_api_set_error as api_set_error,
};
use crate::command::ex_docmd_retired::expr_map_locked;
use crate::completion::ex_getln_retired::{
    c_get_text_locked_msg as get_text_locked_msg, c_text_locked as text_locked,
};
use crate::decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString};
use crate::ffi::luajit::State;
use crate::startup::globals_retired::{e_textlock, textlock};

use super::convert::{
    ArenaGuard, api_error_to_steel, array_to_steel, bool_to_steel, dict_to_steel, float_to_steel,
    handle_to_steel, integer_to_steel, keydict_to_steel, object_to_steel, steel_to_array,
    steel_to_bool, steel_to_buf_attach_keydict, steel_to_callback_ref, steel_to_dict,
    steel_to_float, steel_to_handle, steel_to_integer, steel_to_keydict, steel_to_keymap_keydict,
    steel_to_object, steel_to_string, string_to_steel,
};

const LUA_INTERNAL_CALL: u64 = u64::MAX - 1;

#[path = "codecs.rs"]
mod codecs;
#[path = "explorer.rs"]
pub(crate) mod explorer;
#[path = "fast_facades.rs"]
pub(crate) mod fast_facades;
#[path = "lpeg.rs"]
pub(crate) mod lpeg;
#[path = "lua_string.rs"]
pub(crate) mod lua_string;
#[path = "picker.rs"]
pub(crate) mod picker;
#[path = "text_diff.rs"]
mod text_diff;
#[path = "util.rs"]
pub(crate) mod util;

mod generated {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/steel_api_bindings.rs"));
}
pub(crate) use generated::build_api_module;

/// Native Steel implementation of `nvim_buf_call(buffer, fun)`.
///
/// Switches the current buffer context to `buf_id`, invokes `fun` directly in
/// Steel (preserving arbitrary `SteelVal` return values without LuaJIT), and
/// restores buffer context on return, error, or panic.
pub(crate) fn buf_call_steel(buf_id: i32, fun: &SteelVal) -> Result<SteelVal, SteelErr> {
    if !fun.is_function() {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "Invalid 'fun': expected function".into(),
        ));
    }
    crate::api::buffer::buf_call(buf_id, || {
        crate::steel::call_value(fun.clone(), Vec::new()).map_err(|e| crate::steel::error_text(&e))
    })
    .map_err(|msg| SteelErr::new(ErrorKind::Generic, msg))
}

/// Native Steel implementation of `nvim_win_call(window, fun)`.
///
/// Switches the current window context to `win_id`, invokes `fun` directly in
/// Steel (preserving arbitrary `SteelVal` return values without LuaJIT), and
/// restores window context on return, error, or panic.
pub(crate) fn win_call_steel(win_id: i32, fun: &SteelVal) -> Result<SteelVal, SteelErr> {
    if !fun.is_function() {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "Invalid 'fun': expected function".into(),
        ));
    }
    crate::api::window::win_call(win_id, || {
        crate::steel::call_value(fun.clone(), Vec::new()).map_err(|e| crate::steel::error_text(&e))
    })
    .map_err(|msg| SteelErr::new(ErrorKind::Generic, msg))
}

/// Implementation backing the `nvim_exec_steel(code, args)` API method across
/// RPC, Lua, and Steel.
///
/// # Safety
/// `code`, `args`, `arena`, and `err` obey the Neovim API dispatch contract.
pub unsafe extern "C-unwind" fn nvim_exec_steel(
    code: ApiString,
    args: ApiArray,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiObject {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `code` and `args` are valid per Neovim API contract for this call.
        let code_bytes = if code.data.is_null() || code.size == 0 {
            &[][..]
        } else {
            unsafe { slice::from_raw_parts(code.data, code.size) }
        };
        // SAFETY: `args` holds `args.size` initialized `ApiObject` values.
        let steel_args: Vec<SteelVal> = if args.items.is_null() || args.size == 0 {
            Vec::new()
        } else {
            let items = unsafe { slice::from_raw_parts(args.items, args.size) };
            items
                .iter()
                .map(|obj| unsafe { object_to_steel(obj) })
                .collect()
        };
        match crate::steel::eval_api_chunk(code_bytes, &steel_args) {
            Ok(val) => {
                // SAFETY: `arena` and `err` are caller-owned.
                unsafe { steel_to_object(&val, arena, err) }
            }
            Err(e) => {
                let mut msg = crate::steel::error_text(&e);
                msg.push('\0');
                // SAFETY: `err` is caller-owned; `msg` is NUL-terminated.
                unsafe {
                    api_set_error(err, 0, c"%s".as_ptr().cast(), msg.as_ptr());
                }
                ApiObject {
                    kind: 0,
                    data: ApiData { integer: 0 },
                }
            }
        }
    }));
    match result {
        Ok(obj) => obj,
        Err(_) => {
            // SAFETY: `err` is caller-owned.
            unsafe {
                api_set_error(
                    err,
                    0,
                    c"%s".as_ptr().cast(),
                    c"internal panic in nvim_exec_steel".as_ptr().cast::<u8>(),
                );
            }
            ApiObject {
                kind: 0,
                data: ApiData { integer: 0 },
            }
        }
    }
}

/// `(apply-theme-json ns json-str)` -> bulk-applies JSON theme highlights via
/// `crate::steel::theme_json::apply_theme_json`.
fn theme_apply_json(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "Expected 2 arguments (ns, json-str)".into(),
        ));
    }
    let SteelVal::IntV(ns) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "apply-theme-json: first argument (ns) must be an integer".into(),
        ));
    };
    let SteelVal::StringV(json) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "apply-theme-json: second argument (json-str) must be a string".into(),
        ));
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: Runs on the main editor thread after highlight tables are initialized.
        let count = unsafe { crate::steel::theme_json::apply_theme_json(ns as i64, json) }
            .map_err(|e| SteelErr::new(ErrorKind::Generic, format!("apply-theme-json: {e}")))?;
        Ok(SteelVal::IntV(count as isize))
    }))
    .unwrap_or_else(|_| {
        Err(SteelErr::new(
            ErrorKind::Generic,
            "internal panic in apply-theme-json".into(),
        ))
    })
}

/// `(apply-theme-json-file ns path)` -> parses a theme JSON file and bulk-applies
/// highlights via `crate::highlight::theme_json`.
fn theme_apply_json_file(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "Expected 2 arguments (ns, path)".into(),
        ));
    }
    let SteelVal::IntV(ns) = args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "apply-theme-json-file: first argument (ns) must be an integer".into(),
        ));
    };
    let SteelVal::StringV(path) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "apply-theme-json-file: second argument (path) must be a string".into(),
        ));
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let snapshot =
            crate::steel::theme_json::parse_theme_json_file(std::path::Path::new(path.as_str()))
                .map_err(|e| {
                    SteelErr::new(ErrorKind::Generic, format!("apply-theme-json-file: {e}"))
                })?;
        // SAFETY: Runs on the main editor thread after highlight tables are initialized.
        let count = unsafe { crate::steel::theme_json::apply_theme_snapshot(ns as i64, &snapshot) }
            .map_err(|e| {
                SteelErr::new(ErrorKind::Generic, format!("apply-theme-json-file: {e}"))
            })?;
        Ok(SteelVal::IntV(count as isize))
    }))
    .unwrap_or_else(|_| {
        Err(SteelErr::new(
            ErrorKind::Generic,
            "internal panic in apply-theme-json-file".into(),
        ))
    })
}

/// Builds the `"rvim/theme"` Steel module backed by `highlight::theme_json`.
pub(crate) fn build_theme_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/theme");
    register_native_rows(
        &mut module,
        &[
            (
                "apply-theme-json",
                &[],
                BuiltInFunctionType::Reference(theme_apply_json),
                Arity::Exact(2),
            ),
            (
                "apply-theme-json-file",
                &[],
                BuiltInFunctionType::Reference(theme_apply_json_file),
                Arity::Exact(2),
            ),
        ],
    );
    module
}

/// Builtin `rvim/*` module names registered lazily on first `(require-builtin ...)`
/// so an empty Steel VM does not construct 24 unused `BuiltInModule`s at startup.
pub(crate) const LAZY_RVIM_MODULE_NAMES: &[&str] = &[
    "rvim/api",
    "rvim/bridge",
    "rvim/string",
    "rvim/lpeg",
    "rvim/theme",
    "rvim/util",
    "rvim/fast",
    "rvim/picker",
    "rvim/explorer",
    "rvim/diff",
    "rvim/codecs",
    "rvim/ui",
    "rvim/wait",
    "rvim/uv",
    "rvim/system",
    "rvim/diagnostic",
    "rvim/filetype-native",
    "rvim/stdlib-native",
    "rvim/treesitter",
    "rvim/treesitter-nodes",
    "rvim/breadcrumbs",
    "rvim/statusline",
    "rvim/core-native",
    "rvim/ffi",
    "rvim/lsp",
];

/// Constructs a single `rvim/*` builtin module on demand for `ModuleResolver`.
pub(crate) fn resolve_lazy_builtin_module(name: &str) -> Option<BuiltInModule> {
    match name {
        "rvim/api" => Some(build_api_module()),
        "rvim/bridge" => Some(super::bridge::build_bridge_module()),
        "rvim/string" => Some(lua_string::build_string_module()),
        "rvim/lpeg" => Some(lpeg::build_lpeg_module()),
        "rvim/theme" => Some(build_theme_module()),
        "rvim/util" => Some(util::build_util_module()),
        "rvim/fast" => Some(fast_facades::build_fast_module()),
        "rvim/picker" => Some(picker::build_picker_module()),
        "rvim/explorer" => Some(explorer::build_explorer_module()),
        "rvim/diff" => Some(text_diff::module()),
        "rvim/codecs" => Some(codecs::build_codecs_module()),
        "rvim/ui" => Some(crate::steel::ui_module::build_ui_module()),
        "rvim/wait" => Some(crate::steel::wait_module::build_wait_module()),
        "rvim/uv" => Some(crate::runtime_rs::uv::steel::build_uv_module()),
        "rvim/system" => Some(crate::runtime_rs::process::steel::build_system_module()),
        "rvim/diagnostic" => Some(crate::runtime_rs::diagnostic::steel::module()),
        "rvim/filetype-native" => Some(crate::runtime_rs::filetype::steel::module()),
        "rvim/stdlib-native" => Some(crate::runtime_rs::plugins::steel::module()),
        "rvim/treesitter" => Some(crate::runtime_rs::treesitter::steel::module()),
        "rvim/treesitter-nodes" => Some(crate::runtime_rs::treesitter::steel_nodes::module()),
        "rvim/breadcrumbs" => Some(crate::runtime_rs::breadcrumbs::module()),
        "rvim/statusline" => Some(crate::runtime_rs::statusline::module()),
        "rvim/core-native" => Some(super::core_bindings::build_core_native_module()),
        "rvim/ffi" => Some(super::ffi_bindings::build_ffi_module()),
        "rvim/lsp" => Some(crate::runtime_rs::lsp::steel::module()),
        _ => None,
    }
}

/// One plain native function row: name, implementation, arity.
pub(crate) type ReferenceFnRow = (
    &'static str,
    fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
    Arity,
);

/// Validates runtime argument count for native functions registered via `register_reference_fns`.
pub(crate) fn check_arity(name: &str, got: usize, min: usize, max: usize) -> Result<(), SteelErr> {
    if got < min || got > max {
        let msg = if min == max {
            format!("{name}: expected {min} argument(s), found {got}")
        } else {
            format!("{name}: expected {min} to {max} arguments, found {got}")
        };
        return Err(SteelErr::new(ErrorKind::ArityMismatch, msg));
    }
    Ok(())
}

/// Registers `(name, function, arity)` rows with one shared loop (see `register_native_rows`).
#[inline(never)]
pub(crate) fn register_reference_fns(module: &mut BuiltInModule, fns: &[ReferenceFnRow]) {
    for &(name, func, arity) in fns {
        module.register_native_fn(name, func, arity);
    }
}

/// One native function row: name, aliases, implementation, arity (no doc, not const).
pub(crate) type NativeFnRow = (
    &'static str,
    &'static [&'static str],
    BuiltInFunctionType,
    Arity,
);

/// Registers a builder's function table with one shared loop, so each module keeps its
/// functions as data instead of an unrolled registration call per function.
#[inline(never)]
pub(crate) fn register_native_rows(module: &mut BuiltInModule, rows: &[NativeFnRow]) {
    for &(name, aliases, func, arity) in rows {
        module.register_native_fn_definition(NativeFunctionDefinition {
            name,
            aliases,
            func,
            arity,
            doc: None,
            is_const: false,
            signature: None,
        });
    }
}
