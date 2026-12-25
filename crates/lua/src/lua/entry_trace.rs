//! Opt-in runtime Lua-entry tracer for Lua-entry audits.
//!
//! Disabled by default (single `OnceLock` load). When `RVI_LUA_ENTRY_TRACE=<path>`
//! is set in the environment, appends one JSONL record per Lua entry point
//! (`nlua_init`, `nlua_init_defaults`, `nlua_exec`, `nlua_exec_file`, `nlua_pcall`,
//! `nlua_call_ref`, `ex_lua`, etc.) with caller detail.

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
            for ch in trimmed.chars().take(160) {
                match ch {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' | '\r' | '\t' => out.push(' '),
                    c if (c as u32) < 0x20 => {}
                    c => out.push(c),
                }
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

/// Whether `RVI_LUA_ENTRY_TRACE` is active in this process.
#[inline]
pub(crate) fn is_enabled() -> bool {
    sink().is_some()
}

/// Record a Lua entry event with an optional NUL-terminated C string detail.
#[inline]
pub(crate) fn record_cstr(entry: &'static str, detail: Option<&CStr>) {
    if sink().is_none() {
        return;
    }
    let text = detail.map(|c| String::from_utf8_lossy(c.to_bytes()));
    record(entry, text.as_deref());
}

/// Record a Lua entry event with an optional byte slice detail.
#[inline]
pub(crate) fn record_bytes(entry: &'static str, detail: Option<&[u8]>) {
    if sink().is_none() {
        return;
    }
    let text = detail
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| String::from_utf8_lossy(&bytes[..bytes.len().min(256)]));
    record(entry, text.as_deref());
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
