//! Test-only Lua entry `vim._rvi_selftest(cmd)` (feature `selftest`): drives the Rust
//! native-callback API from headless test scripts. Not part of any release build.
//!
//! Commands (space separated) and results:
//! - `native_autocmd EVENT PATTERN` / `native_autocmd_panic EVENT PATTERN` -> autocmd id
//! - `native_attach BUF` / `native_attach_panic BUF` -> `true` / `false`
//! - `log` -> recorded events, one per line (cleared)
//! - `live` -> live native handle count

use core::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::native::{self, NativeAttach, NativeEvent, NativeResult};
use super::{BufUpdateEvent, ScriptFn};
use crate::ffi::luajit::{lua_error, lua_pushlstring, lua_tolstring};
use crate::lua::converter::State;

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn log(line: String) {
    LOG.with_borrow_mut(|l| l.push(line));
}

fn describe(event: &NativeEvent<'_>) -> String {
    match event {
        NativeEvent::Autocmd(a) => format!(
            "autocmd {} match={} buf={} data={:?}",
            a.event, a.r#match, a.buf, a.data
        ),
        NativeEvent::Buf(BufUpdateEvent::Lines {
            buf,
            first,
            last_old,
            last_new,
            ..
        }) => format!("lines buf={buf} {first} {last_old} {last_new}"),
        NativeEvent::Buf(BufUpdateEvent::Bytes {
            buf,
            start_row,
            new_end_row,
            ..
        }) => format!("bytes buf={buf} {start_row} {new_end_row}"),
        NativeEvent::Buf(BufUpdateEvent::ChangedTick { buf, .. }) => format!("tick buf={buf}"),
        NativeEvent::Buf(BufUpdateEvent::Reload { buf }) => format!("reload buf={buf}"),
        NativeEvent::Buf(BufUpdateEvent::Detach { buf }) => format!("detach buf={buf}"),
        NativeEvent::Call(args) => format!("call {args:?}"),
    }
}

fn recorder(panics: bool) -> native::NativeRef {
    native::register(move |event| {
        log(describe(event));
        if panics {
            panic!("selftest panic");
        }
        NativeResult::Keep
    })
}

fn run(cmd: &str) -> Result<String, String> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    match words.as_slice() {
        [
            verb @ ("native_autocmd" | "native_autocmd_panic"),
            event,
            pattern,
        ] => {
            let f = ScriptFn::native(recorder(*verb == "native_autocmd_panic"));
            let opts = crate::api::autocmd::AutocmdOptions {
                pattern: &[pattern],
                ..Default::default()
            };
            crate::api::autocmd::create_autocmd(&[event], opts, f).map(|id| id.to_string())
        }
        [verb @ ("native_attach" | "native_attach_panic"), buf] => {
            let buf = buf.parse::<i32>().map_err(|e| e.to_string())?;
            let opts = NativeAttach {
                lines: true,
                bytes: true,
                changedtick: true,
                reload: true,
                detach: true,
                ..Default::default()
            };
            let f = recorder(*verb == "native_attach_panic");
            Ok(native::buf_attach_native(buf, opts, f).to_string())
        }
        ["log"] => Ok(LOG.with_borrow_mut(core::mem::take).join("\n")),
        ["live"] => Ok(native::live_count().to_string()),
        _ => Err(format!("unknown selftest command: {cmd}")),
    }
}

/// `vim._rvi_selftest(cmd)`.
///
/// # Safety
/// Called by Lua with a valid state.
pub(crate) unsafe extern "C-unwind" fn nlua_rvi_selftest(l: *mut State) -> i32 {
    let mut n = 0usize;
    // SAFETY: argument 1 is read as a string and copied before any Lua call.
    let cmd = unsafe {
        let s = lua_tolstring(l, 1, &mut n);
        if s.is_null() {
            String::new()
        } else {
            String::from_utf8_lossy(core::slice::from_raw_parts(s, n)).into_owned()
        }
    };
    let (ok, text) = match catch_unwind(AssertUnwindSafe(|| run(&cmd))) {
        Ok(Ok(text)) => (true, text),
        Ok(Err(text)) => (false, text),
        Err(_) => (false, "selftest panicked".to_owned()),
    };
    // SAFETY: Lua copies the bytes; `text` is dropped before a possible `lua_error`.
    unsafe { lua_pushlstring(l, text.as_ptr(), text.len()) };
    drop(text);
    if ok {
        1
    } else {
        // SAFETY: no Rust value with a destructor is live in this frame.
        unsafe { lua_error(l) }
    }
}
