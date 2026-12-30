//! Test-only Lua entry `vim._rvi_selftest(cmd)` (feature `selftest`): drives the Rust
//! native-callback API from headless test scripts. Not part of any release build.
//!
//! Commands (space separated) and results:
//! - `native_autocmd EVENT PATTERN` / `native_autocmd_panic EVENT PATTERN` -> autocmd id
//! - `native_attach BUF` / `native_attach_panic BUF` -> `true` / `false`
//! - `log` -> recorded events, one per line (cleared)
//! - `live` -> live native handle count
//! - `snapshot_take` -> takes a snapshot of the current buffer and keeps it: `NANOSECONDS BYTES`, or `none`
//! - `snapshot_renew` -> takes one in the place of the last that is kept
//! - `snapshot_read INDEX` -> `TICK COUNT FORMAT NEWLINE NANOSECONDS` and the lines of a kept one, all
//!   behind a NUL, read by another thread; a character U+0000 to U+00FF for each byte
//! - `snapshot_drop` -> drops all that are kept: `NANOSECONDS`

use core::cell::RefCell;
use std::time::Instant;

use crate::script::native::{self, NativeAttach, NativeEvent, NativeResult};
use crate::script::{BufUpdateEvent, ScriptFn};
use crate::storage::text_view::BufferSnapshot;

thread_local! {
    static SNAPSHOTS: RefCell<Vec<BufferSnapshot>> = const { RefCell::new(Vec::new()) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn current_snapshot() -> Option<BufferSnapshot> {
    BufferSnapshot::of(reovim_base::live_state::current_buffer()?)
}

/// What `snapshot_read` returns.
fn read(snapshot: &BufferSnapshot) -> String {
    let start = Instant::now();
    let lines: Vec<_> = (1..=snapshot.line_count())
        .map(|n| snapshot.line(n))
        .collect();
    let took = start.elapsed().as_nanos();
    let mut out = format!(
        "{} {} {:?} {} {took}",
        snapshot.changedtick(),
        snapshot.line_count(),
        snapshot.file_format(),
        snapshot.ends_with_newline(),
    );
    for line in lines {
        out.push('\0');
        out.extend(line.unwrap_or(b"LOST").iter().map(|&byte| char::from(byte)));
    }
    out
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

/// Executes one `vim._rvi_selftest(cmd)` command.
pub fn run_command(cmd: &str) -> Result<String, String> {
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
        ["snapshot_take"] => {
            let start = Instant::now();
            let snapshot = current_snapshot();
            let took = start.elapsed().as_nanos();
            Ok(snapshot.map_or("none".to_owned(), |snapshot| {
                let bytes = snapshot.held_bytes();
                SNAPSHOTS.with_borrow_mut(|kept| kept.push(snapshot));
                format!("{took} {bytes}")
            }))
        }
        ["snapshot_renew"] => {
            let snapshot = current_snapshot();
            SNAPSHOTS.with_borrow_mut(|kept| {
                let old = kept.pop();
                kept.extend(snapshot);
                drop(old);
            });
            Ok(String::new())
        }
        ["snapshot_read", index] => {
            let index = index.parse::<usize>().map_err(|e| e.to_string())?;
            SNAPSHOTS.with_borrow(|kept| {
                let snapshot = kept.get(index).ok_or("no such snapshot")?;
                let read = std::thread::scope(|scope| scope.spawn(|| read(snapshot)).join());
                read.map_err(|_| "the reader panicked".to_owned())
            })
        }
        ["snapshot_drop"] => {
            let kept = SNAPSHOTS.take();
            let start = Instant::now();
            drop(kept);
            Ok(start.elapsed().as_nanos().to_string())
        }
        _ => Err(format!("unknown selftest command: {cmd}")),
    }
}
