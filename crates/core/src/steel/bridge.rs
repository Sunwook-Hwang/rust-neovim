//! Owner B (f4): Transitional Steel <-> Lua bridge (`BuiltInModule "rvim/bridge"`).
//!
//! Every call site using `rvim/bridge` is tracked in `docs/steel/lua-ledger.md`.
//! All Lua invocations go through `nvim_exec_lua` (which wraps `lua_pcall`) and
//! `catch_unwind` so no Lua error or panic can cross an `extern "C"` boundary.
//! Removed in M7 when the Lua ledger reaches zero.

#![allow(dead_code)]

use core::ptr;

use steel::rerrs::ErrorKind;
use steel::steel_vm::builtin::{Arity, BuiltInFunctionType, BuiltInModule};
use steel::{SteelErr, SteelVal};

use crate::decoration::{ApiError, ApiString};

use super::convert::{ArenaGuard, api_error_to_steel, object_to_steel, steel_to_array};

fn record_bridge_entry(code: &str) {
    let Some(path) = std::env::var_os("RVI_LUA_ENTRY_TRACE").filter(|p| !p.is_empty()) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write as _;
        let mut detail = String::new();
        for ch in code.trim().chars().take(160) {
            match ch {
                '"' => detail.push_str("\\\""),
                '\\' => detail.push_str("\\\\"),
                '\n' | '\r' | '\t' => detail.push(' '),
                c if (c as u32) < 0x20 => {}
                c => detail.push(c),
            }
        }
        let _ = writeln!(
            file,
            "{{\"entry\":\"steel_bridge\",\"detail\":\"{detail}\"}}"
        );
    }
}

/// Runs a Lua chunk with an array of arguments via `nvim_exec_lua` (under `lua_pcall`).
fn run_lua_chunk(code: &str, args_val: &SteelVal) -> Result<SteelVal, SteelErr> {
    record_bridge_entry(code);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut arena = ArenaGuard::new();
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: `arena` and `err` are locally owned and valid for the call; `code` lives
        // across `nvim_exec_lua`.
        unsafe {
            let api_args = steel_to_array(args_val, arena.as_mut_ptr(), &raw mut err);
            if err.kind != -1 {
                return Err(api_error_to_steel(&raw mut err, c"args".as_ptr().cast()));
            }
            let code_nul = format!("{code}\0");
            let api_code = ApiString {
                data: code_nul.as_ptr().cast_mut(),
                size: code.len(),
            };
            let ret = crate::api::vim::nvim_exec_lua(
                api_code,
                api_args,
                arena.as_mut_ptr(),
                &raw mut err,
            );
            if err.kind != -1 {
                return Err(api_error_to_steel(&raw mut err, ptr::null()));
            }
            Ok(object_to_steel(&ret))
        }
    }))
    .unwrap_or_else(|_| {
        Err(SteelErr::new(
            ErrorKind::Generic,
            "internal panic in rvim/bridge".into(),
        ))
    })
}

/// `(lua/eval code args-vec)` -> evaluates Lua `code` with `...` bound to `args-vec`.
fn bridge_lua_eval(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(SteelErr::new(
            ErrorKind::ArityMismatch,
            "Expected 2 arguments (code, args-vec)".into(),
        ));
    }
    let SteelVal::StringV(code) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "lua/eval: first argument must be a string".into(),
        ));
    };
    run_lua_chunk(code.as_str(), &args[1])
}

/// `(lua/call dotted-path args-vec)` or `(lua/call mod-path fn-name args-vec)`.
fn bridge_lua_call(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let (dotted, call_args) = match args {
        [SteelVal::StringV(path), args_val] => (path.as_str().to_owned(), args_val),
        [
            SteelVal::StringV(mod_path),
            SteelVal::StringV(fn_name),
            args_val,
        ] => (
            format!("{}.{}", mod_path.as_str(), fn_name.as_str()),
            args_val,
        ),
        _ if args.len() != 2 && args.len() != 3 => {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "Expected 2 or 3 arguments ((path, args-vec) or (mod, fn, args-vec))".into(),
            ));
        }
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "lua/call: path arguments must be strings".into(),
            ));
        }
    };
    let chunk = format!(
        "local t = _G; for part in string.gmatch({dotted:?}, '[^.]+') do t = t[part] end; return t(...)"
    );
    run_lua_chunk(&chunk, call_args)
}

/// `(lua/get dotted-path)` or `(lua/get mod-path field)` -> reads a Lua value by dotted path.
fn bridge_lua_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let dotted = match args {
        [SteelVal::StringV(path)] => path.as_str().to_owned(),
        [SteelVal::StringV(mod_path), SteelVal::StringV(field)] => {
            format!("{}.{}", mod_path.as_str(), field.as_str())
        }
        _ if args.len() != 1 && args.len() != 2 => {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "Expected 1 or 2 arguments ((path) or (mod, field))".into(),
            ));
        }
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "lua/get: path arguments must be strings".into(),
            ));
        }
    };
    let chunk = format!(
        "local t = _G; for part in string.gmatch({dotted:?}, '[^.]+') do t = t[part] end; return t"
    );
    run_lua_chunk(
        &chunk,
        &SteelVal::VectorV(steel::rvals::SteelVector::from_iter(core::iter::empty())),
    )
}

/// Builds the transitional `"rvim/bridge"` Steel module.
pub(crate) fn build_bridge_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/bridge");
    crate::steel::api::register_native_rows(
        &mut module,
        &[
            (
                "lua/eval",
                &[],
                BuiltInFunctionType::Reference(bridge_lua_eval),
                Arity::Exact(2),
            ),
            (
                "lua/call",
                &[],
                BuiltInFunctionType::Reference(bridge_lua_call),
                Arity::Range(2, 3),
            ),
            (
                "lua/get",
                &[],
                BuiltInFunctionType::Reference(bridge_lua_get),
                Arity::Range(1, 2),
            ),
        ],
    );
    module
}
