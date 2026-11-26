//! `vim.api.*` and `vim.fn.*` for the LSP glue: any `nvim_*` method by
//! name, through the same dispatch table RPC and Lua use, on the Lua
//! internal channel.

#[cfg(not(test))]
use core::ptr;
#[cfg(not(test))]
use std::ffi::CStr;

#[cfg(not(test))]
use crate::api::dispatch::reovim_api_dispatch_native;
#[cfg(not(test))]
use crate::api::helpers::{api_clear_error, api_free_object};
#[cfg(not(test))]
use crate::decoration::ApiError;
use crate::script::Object;
#[cfg(not(test))]
use crate::script::api_object::{ApiArena, from_api};

/// `LUA_INTERNAL_CALL`: the channel id Lua's `vim.api` calls use. Not B's
/// Steel channel: these calls are upstream `vim.lsp`'s own, which is Lua.
#[cfg(not(test))]
const LUA_INTERNAL_CALL: u64 = (1 << 63) + 1;

#[cfg(not(test))]
fn take_error(err: &mut ApiError) -> String {
    // SAFETY: a set error carries a NUL-terminated message or null.
    let message = unsafe {
        if err.message.is_null() {
            String::from("API call failed")
        } else {
            CStr::from_ptr(err.message.cast())
                .to_string_lossy()
                .into_owned()
        }
    };
    // SAFETY: `err` was set by the API and is owned here.
    unsafe { api_clear_error(err) };
    message
}

/// `vim.api[name](args...)`. Handles come back as integers.
#[cfg(not(test))]
pub(crate) fn call(name: &str, args: &[Object]) -> Result<Object, String> {
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `name` is `len` readable bytes; `err` is local.
    let handler = unsafe { reovim_api_dispatch_native(name.as_ptr(), name.len(), &mut err) };
    if err.kind != -1 {
        return Err(take_error(&mut err));
    }
    let Some(function) = handler.function else {
        return Err(format!("Invalid method: {name}"));
    };
    let mut arena = ApiArena::new();
    let array = arena.array(args);
    // SAFETY: the arguments live in `arena` until after the call; `err` is local.
    let result = unsafe { function(LUA_INTERNAL_CALL, array, arena.as_mut_ptr(), &mut err) };
    let out = if err.kind != -1 {
        Err(take_error(&mut err))
    } else {
        // SAFETY: a successful call returns a well-formed object.
        Ok(unsafe { from_api(&result) })
    };
    if handler.allocated {
        // SAFETY: the handler says the result is heap-owned by the caller.
        unsafe { api_free_object(result) };
    }
    out
}

// The Rust unit-test binary has no editor runtime. The Steel wire test runs
// the native dispatch path in an editor process.
#[cfg(test)]
pub(crate) fn call(name: &str, _args: &[Object]) -> Result<Object, String> {
    Err(format!("{name}: editor API unavailable in Rust unit tests"))
}

pub(crate) fn executable(name: &str) -> bool {
    call_function("executable", vec![Object::Str(name.to_owned())])
        .is_ok_and(|value| int(&value) == 1)
}

pub(crate) fn buf_call<T>(buf: i32, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    #[cfg(not(test))]
    {
        crate::api::buffer::buf_call(buf, f)
    }
    #[cfg(test)]
    {
        let _ = (buf, f);
        Err("nvim_buf_call requires a running editor".into())
    }
}

pub(crate) fn win_call<T>(win: i32, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    #[cfg(not(test))]
    {
        crate::api::window::win_call(win, f)
    }
    #[cfg(test)]
    {
        let _ = (win, f);
        Err("nvim_win_call requires a running editor".into())
    }
}

/// `vim.fn[name](args...)`.
pub(crate) fn call_function(name: &str, args: Vec<Object>) -> Result<Object, String> {
    call(
        "nvim_call_function",
        &[Object::Str(name.to_owned()), Object::Array(args)],
    )
}

/// `vim.cmd(cmd)`.
pub(crate) fn command(cmd: &str) -> Result<(), String> {
    call("nvim_command", &[Object::Str(cmd.to_owned())]).map(drop)
}

pub(crate) fn int(value: &Object) -> i64 {
    match value {
        Object::Int(n) => *n,
        Object::Float(f) => *f as i64,
        Object::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

pub(crate) fn int_of(name: &str, args: &[Object]) -> Result<i64, String> {
    call(name, args).map(|v| int(&v))
}

pub(crate) fn str_of(name: &str, args: &[Object]) -> Result<String, String> {
    call(name, args).map(|v| match v {
        Object::Str(s) => s,
        _ => String::new(),
    })
}

fn scope(kind: &str, id: i64) -> Object {
    Object::Dict(vec![(kind.to_owned(), Object::Int(id))])
}

/// `nvim_get_option_value(name, {buf = buf})`; `buf` 0 is the current one.
pub(crate) fn buf_option(buf: i64, name: &str) -> Result<Object, String> {
    call(
        "nvim_get_option_value",
        &[Object::Str(name.to_owned()), scope("buf", buf)],
    )
}

pub(crate) fn set_buf_option(buf: i64, name: &str, value: Object) -> Result<(), String> {
    call(
        "nvim_set_option_value",
        &[Object::Str(name.to_owned()), value, scope("buf", buf)],
    )
    .map(drop)
}

/// `vim.wo[win][name] = value` (window-local, like `nvim_set_option_value`
/// with `{win = win}`).
pub(crate) fn set_win_option(win: i64, name: &str, value: Object) -> Result<(), String> {
    call(
        "nvim_set_option_value",
        &[Object::Str(name.to_owned()), value, scope("win", win)],
    )
    .map(drop)
}

/// `vim.o[name]`.
pub(crate) fn global_option(name: &str) -> Result<Object, String> {
    call(
        "nvim_get_option_value",
        &[Object::Str(name.to_owned()), Object::Dict(Vec::new())],
    )
}

/// `vim.b[buf][name]`, `nil` when unset.
pub(crate) fn buf_var(buf: i64, name: &str) -> Object {
    call(
        "nvim_buf_get_var",
        &[Object::Int(buf), Object::Str(name.to_owned())],
    )
    .unwrap_or(Object::Nil)
}

/// `vim.w[win][name]`, `nil` when unset.
pub(crate) fn win_var(win: i64, name: &str) -> Object {
    call(
        "nvim_win_get_var",
        &[Object::Int(win), Object::Str(name.to_owned())],
    )
    .unwrap_or(Object::Nil)
}

/// `vim.g[name]`, `nil` when unset.
pub(crate) fn global_var(name: &str) -> Object {
    call("nvim_get_var", &[Object::Str(name.to_owned())]).unwrap_or(Object::Nil)
}

pub(crate) fn current_buf() -> i64 {
    int_of("nvim_get_current_buf", &[]).unwrap_or(0)
}

pub(crate) fn current_win() -> i64 {
    int_of("nvim_get_current_win", &[]).unwrap_or(0)
}

/// `vim._resolve_bufnr`: 0 and nil mean the current buffer.
pub(crate) fn resolve_buf(buf: Option<i64>) -> i64 {
    match buf {
        None | Some(0) => current_buf(),
        Some(b) => b,
    }
}

pub(crate) fn buf_lines(buf: i64, start: i64, end: i64) -> Result<Vec<String>, String> {
    let lines = call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf),
            Object::Int(start),
            Object::Int(end),
            Object::Bool(false),
        ],
    )?;
    Ok(match lines {
        Object::Array(items) => items
            .into_iter()
            .map(|l| match l {
                Object::Str(s) => s,
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// `nvim_win_get_cursor(win)`: `(row 1-based, col 0-based byte)`.
pub(crate) fn win_cursor(win: i64) -> Result<(i64, i64), String> {
    match call("nvim_win_get_cursor", &[Object::Int(win)])? {
        Object::Array(pos) if pos.len() == 2 => Ok((int(&pos[0]), int(&pos[1]))),
        _ => Err("nvim_win_get_cursor: bad result".into()),
    }
}

/// `vim.notify(msg, level)`: through `nvim_notify`, which forwards to the
/// script-level `vim.notify`.
pub(crate) fn notify(msg: &str, level: i64) {
    let _ = call(
        "nvim_notify",
        &[
            Object::Str(msg.to_owned()),
            Object::Int(level),
            Object::Dict(Vec::new()),
        ],
    );
}

pub(crate) const LOG_WARN: i64 = 3;
pub(crate) const LOG_INFO: i64 = 2;
