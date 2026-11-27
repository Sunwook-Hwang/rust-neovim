//! Opt-in runtime Lua-entry tracer for Steel-mode LuaJIT removal audits.
//!
//! Disabled by default (single `OnceLock` load). When `RVI_LUA_ENTRY_TRACE=<path>`
//! is set in the environment, appends one JSONL record per Lua entry point
//! (`nlua_init`, `nlua_init_defaults`, `nlua_exec`, `nlua_exec_file`, `nlua_pcall`,
//! `nlua_call_ref`, `ex_lua`, `steel_bridge`, etc.) with caller detail.

use core::ffi::CStr;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::sync::{Mutex, OnceLock};

static TRACE_SINK: OnceLock<Option<Mutex<BufWriter<File>>>> = OnceLock::new();

fn sink() -> Option<&'static Mutex<BufWriter<File>>> {
    TRACE_SINK
        .get_or_init(|| {
            let path = std::env::var_os("RVI_LUA_ENTRY_TRACE")?;
            if path.is_empty() {
                return None;
            }
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()?;
            Some(Mutex::new(BufWriter::new(file)))
        })
        .as_ref()
}

fn format_record(entry: &str, detail: Option<&str>) -> String {
    let mut out = String::with_capacity(64 + detail.map_or(0, str::len));
    out.push_str("{\"entry\":\"");
    push_escaped(&mut out, entry);
    out.push('"');
    if let Some(d) = detail {
        let trimmed = d.trim();
        if !trimmed.is_empty() {
            out.push_str(",\"detail\":\"");
            let mut count = 0usize;
            for ch in trimmed.chars() {
                if count >= 160 {
                    break;
                }
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' | '\r' | '\t' => out.push(' '),
                    c if (c as u32) < 0x20 => {}
                    c => out.push(c),
                }
                count += 1;
            }
            out.push('"');
        }
    }
    out.push_str("}\n");
    out
}

fn push_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
}

/// Record a Lua entry event when `RVI_LUA_ENTRY_TRACE` is configured.
#[inline]
pub(crate) fn record(entry: &'static str, detail: Option<&str>) {
    let Some(lock) = sink() else {
        return;
    };
    if let Ok(mut w) = lock.lock() {
        let line = format_record(entry, detail);
        let _ = w.write_all(line.as_bytes());
        let _ = w.flush();
    }
}

/// Record a Lua entry event with an optional NUL-terminated C string detail.
///
/// # Safety
/// If `ptr` is non-null, it must point to a valid NUL-terminated C string for the
/// duration of this call.
#[inline]
pub(crate) unsafe fn record_cstr(entry: &'static str, ptr: *const u8) {
    if sink().is_none() {
        return;
    }
    let detail = if ptr.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `ptr` is a valid NUL-terminated C string.
        let bytes = unsafe { CStr::from_ptr(ptr.cast()) }.to_bytes();
        Some(String::from_utf8_lossy(bytes))
    };
    record(entry, detail.as_deref());
}

/// Record a Lua entry event with an optional `(ptr, len)` byte slice detail.
///
/// # Safety
/// If `ptr` is non-null and `len > 0`, `ptr` must be valid for reads of `len` bytes.
#[inline]
pub(crate) unsafe fn record_slice(entry: &'static str, ptr: *const u8, len: usize) {
    if sink().is_none() {
        return;
    }
    let detail = if ptr.is_null() || len == 0 {
        None
    } else {
        // SAFETY: Caller guarantees `ptr` is readable for `len` bytes.
        let bytes = unsafe { core::slice::from_raw_parts(ptr, len.min(256)) };
        Some(String::from_utf8_lossy(bytes))
    };
    record(entry, detail.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_record_escapes_and_truncates() {
        let line = format_record("nlua_exec", Some("return \"a\\b\"\nnext"));
        assert_eq!(
            line,
            "{\"entry\":\"nlua_exec\",\"detail\":\"return \\\"a\\\\b\\\" next\"}\n"
        );
        let plain = format_record("nlua_init", None);
        assert_eq!(plain, "{\"entry\":\"nlua_init\"}\n");
    }
}
