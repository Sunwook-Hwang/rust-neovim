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

/// Name-dispatched calls made through [`call`] (RS-037 test hook).
static DISPATCHED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Writes the [`call`] total to `RVI_LSP_API_DISPATCH_STATS` at exit (test hook).
pub(crate) fn dump_dispatch_stats() {
    if let Ok(path) = std::env::var("RVI_LSP_API_DISPATCH_STATS")
        && !path.is_empty()
    {
        let count = DISPATCHED.load(core::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"dispatched\":{count}}}\n"));
    }
}

/// `vim.api[name](args...)`. Handles come back as integers.
#[cfg(not(test))]
pub(crate) fn call(name: &str, args: &[Object]) -> Result<Object, String> {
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

// The Rust unit-test binary has no editor runtime. The Steel wire test runs
// the native dispatch path in an editor process.
#[cfg(test)]
pub(crate) fn call(name: &str, _args: &[Object]) -> Result<Object, String> {
    Err(format!("{name}: editor API unavailable in Rust unit tests"))
}

/// Buffer facts and edits the LSP glue needs on every edit, read from the
/// editor directly instead of through name dispatch and `Object` boxing (RS-037).
#[cfg(not(test))]
pub(crate) mod buf {
    use core::ffi::c_void;
    use core::ptr;

    use crate::api::buffer as kernel;
    use crate::decoration::ApiError;
    use crate::script::Object;
    use crate::script::api_object::ApiArena;

    fn no_error() -> ApiError {
        ApiError {
            kind: -1,
            message: ptr::null_mut(),
        }
    }

    /// The `buf_T` of handle `id` (0 = current), or null.
    fn find(id: i64) -> *mut c_void {
        let mut err = no_error();
        // SAFETY: the helpers host is process-lifetime; we run on the main thread.
        let b = unsafe {
            crate::api::helpers::reovim_api_find_buffer_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                id as i32,
                (&raw mut err).cast(),
            )
        };
        if err.kind != -1 {
            super::take_error(&mut err);
        }
        b
    }

    pub(crate) fn current() -> i64 {
        // SAFETY: plain read of the current buffer handle on the main thread.
        i64::from(unsafe { crate::api::vim::nvim_get_current_buf() })
    }

    pub(crate) fn current_win() -> i64 {
        // SAFETY: plain read of the current window handle on the main thread.
        i64::from(unsafe { crate::api::vim::nvim_get_current_win() })
    }

    pub(crate) fn is_valid(id: i64) -> bool {
        // SAFETY: the kernel only looks the handle up.
        unsafe { kernel::entry_nvim_buf_is_valid(id as i32) }
    }

    pub(crate) fn is_loaded(id: i64) -> bool {
        // SAFETY: the kernel only looks the handle up.
        unsafe { kernel::entry_nvim_buf_is_loaded(id as i32) }
    }

    pub(crate) fn line_count(id: i64) -> Result<i64, String> {
        let mut err = no_error();
        // SAFETY: `err` is local.
        let n = unsafe { kernel::entry_nvim_buf_line_count(id as i32, &mut err) };
        if err.kind != -1 {
            return Err(super::take_error(&mut err));
        }
        Ok(n)
    }

    /// `nvim_buf_get_name`: "" for an unnamed or invalid buffer.
    pub(crate) fn name(id: i64) -> String {
        let mut err = no_error();
        // SAFETY: the kernel returns a view of `b_ffname` (not owned); copied out at once.
        let name = unsafe { kernel::entry_nvim_buf_get_name(id as i32, &mut err) };
        if err.kind != -1 {
            super::take_error(&mut err);
            return String::new();
        }
        if name.data.is_null() || name.size == 0 {
            return String::new();
        }
        // SAFETY: `data` holds `size` readable bytes.
        String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(name.data, name.size) })
            .into_owned()
    }

    /// `'fileformat'` line ending of the buffer: "\n", "\r\n" or "\r".
    pub(crate) fn line_ending(id: i64) -> &'static str {
        let b = find(id);
        if b.is_null() {
            return "\n";
        }
        // SAFETY: `b` is a live `buf_T`; `b_p_ff` is a NUL-terminated option string.
        match unsafe {
            *b.byte_add(crate::options::BUFFER_FORMAT)
                .cast::<*const u8>()
                .read()
        } {
            b'd' => "\r\n",
            b'm' => "\r",
            _ => "\n",
        }
    }

    /// `'eol'` of the buffer.
    pub(crate) fn eol(id: i64) -> bool {
        let b = find(id);
        // SAFETY: `b` is a live `buf_T`; `b_p_eol` is an int option.
        !b.is_null()
            && unsafe {
                b.byte_add(crate::value::window::BUFFER_EOL)
                    .cast::<i32>()
                    .read()
            } != 0
    }

    /// One line, 0-based; "" past the end.
    pub(crate) fn line(id: i64, row: i64) -> String {
        let id = if id == 0 { current() } else { id };
        let row = row.max(0) as usize;
        super::super::editor::read_memline_range(
            super::super::state::Bufnr(id as i32),
            row,
            row + 1,
        )
        .and_then(|mut v| v.pop())
        .unwrap_or_default()
    }

    /// `nvim_buf_set_text`, called directly.
    pub(crate) fn set_text(
        id: i64,
        start: (i64, i64),
        end: (i64, i64),
        text: &[&str],
    ) -> Result<(), String> {
        let items: Vec<Object> = text.iter().map(|l| Object::Str((*l).to_owned())).collect();
        let mut arena = ApiArena::new();
        let array = arena.array(&items);
        let mut err = no_error();
        // SAFETY: the replacement lives in `arena` for the call; `err` is local.
        unsafe {
            kernel::entry_nvim_buf_set_text(
                super::LUA_INTERNAL_CALL,
                id as i32,
                start.0,
                start.1,
                end.0,
                end.1,
                array,
                arena.as_mut_ptr(),
                &mut err,
            );
        }
        if err.kind != -1 {
            return Err(super::take_error(&mut err));
        }
        Ok(())
    }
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
    buf::current()
}

pub(crate) fn current_win() -> i64 {
    buf::current_win()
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
    #[cfg(not(test))]
    {
        crate::api::window::cursor(win as i32)
    }
    #[cfg(test)]
    {
        Err(format!(
            "nvim_win_get_cursor({win}): editor API unavailable in Rust unit tests"
        ))
    }
}

/// `nvim_get_mode().mode`.
pub(crate) fn current_mode() -> String {
    #[cfg(not(test))]
    {
        crate::api::vim::current_mode()
    }
    #[cfg(test)]
    {
        String::new()
    }
}

/// `match(text, '\k*$')`: byte start of the trailing run of keyword
/// characters ('iskeyword' of the current buffer).
pub(crate) fn keyword_start(text: &str) -> usize {
    let mut start = text.len();
    for (i, c) in text.char_indices().rev() {
        #[cfg(not(test))]
        // SAFETY: reads the current buffer's character table.
        let word = unsafe { crate::options::retired::vim_iswordc(c as i32) };
        #[cfg(test)]
        let word = c.is_alphanumeric() || c == '_';
        if !word {
            break;
        }
        start = i;
    }
    start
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

// The Rust unit-test binary has no editor; same shapes as the real module.
#[cfg(test)]
pub(crate) mod buf {
    pub(crate) fn current() -> i64 {
        0
    }
    pub(crate) fn current_win() -> i64 {
        0
    }
    pub(crate) fn is_valid(_id: i64) -> bool {
        false
    }
    pub(crate) fn is_loaded(_id: i64) -> bool {
        false
    }
    pub(crate) fn line_count(_id: i64) -> Result<i64, String> {
        Err("nvim_buf_line_count: editor API unavailable in Rust unit tests".into())
    }
    pub(crate) fn name(_id: i64) -> String {
        String::new()
    }
    pub(crate) fn line_ending(_id: i64) -> &'static str {
        "\n"
    }
    pub(crate) fn eol(_id: i64) -> bool {
        true
    }
    pub(crate) fn line(_id: i64, _row: i64) -> String {
        String::new()
    }
    pub(crate) fn set_text(
        _id: i64,
        _start: (i64, i64),
        _end: (i64, i64),
        _text: &[&str],
    ) -> Result<(), String> {
        Err("nvim_buf_set_text: editor API unavailable in Rust unit tests".into())
    }
}
