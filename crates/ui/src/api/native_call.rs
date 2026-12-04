//! `vim.api.*` for native Rust callers: any `nvim_*` method by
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

/// `LUA_INTERNAL_CALL`: the channel id Lua's `vim.api` calls use: these calls are
/// upstream `vim.lsp`'s own, which is Lua.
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

/// Name-dispatched calls made through [`call`] (RS-037 test hook).
static DISPATCHED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes the [`call`] total to `RVI_LSP_API_DISPATCH_STATS` at exit (test hook).
pub fn dump_dispatch_stats() {
    if let Ok(path) = std::env::var("RVI_LSP_API_DISPATCH_STATS")
        && !path.is_empty()
    {
        let count = DISPATCHED.load(core::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"dispatched\":{count}}}\n"));
    }
}

/// `vim.api[name](args...)`. Handles come back as integers.
#[cfg(not(test))]
pub fn call(name: &str, args: &[Object]) -> Result<Object, String> {
    DISPATCHED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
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

// The Rust unit-test binary has no editor runtime.
#[cfg(test)]
pub fn call(name: &str, _args: &[Object]) -> Result<Object, String> {
    Err(format!("{name}: editor API unavailable in Rust unit tests"))
}
