//! Opt-in per-key stage timestamp tracer for typing-tail attribution (W3#2).
//!
//! Disabled by default. Enable by setting `REOVIM_KEY_TRACE=<output.jsonl>` before
//! launching `rvi`. When disabled, every hook is a single relaxed atomic load and a
//! predicted-not-taken branch (zero allocations, zero syscalls).
//!
//! Tracked stages per key:
//! - `enqueue`: `nvim_input` received
//! - `dequeue`: `reovim_insert_handle_key` entered
//! - `edit`: `reovim_insert_handle_key` duration (insert edit + post)
//! - `on_bytes`: cumulative `buf_updates_send_changes` / `buf_updates_send_splice` duration + count
//! - `ts_parse`: cumulative `ts_parser_parse*` duration + count
//! - `decor_line`: cumulative `reovim_decor_providers_invoke_line` duration + count
//! - `ui_flush`: `reovim_ui_flush` duration (commits the completed key record)
#![forbid(unsafe_code)]

use std::{
    env,
    fs::File,
    io::{BufWriter, Write as _},
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static STATE: OnceLock<Mutex<TraceState>> = OnceLock::new();

#[derive(Default, Clone, Copy, Debug)]
struct ActiveKey {
    seq: u64,
    active: bool,
    t_enqueue_ns: u64,
    t_dequeue_ns: u64,
    edit_ns: u64,
    on_bytes_ns: u64,
    on_bytes_n: u32,
    ts_parse_ns: u64,
    ts_parse_n: u32,
    decor_line_ns: u64,
    decor_line_n: u32,
    ui_flush_ns: u64,
    t_flush_end_ns: u64,
}

struct TraceState {
    origin: Instant,
    path: PathBuf,
    next_seq: u64,
    current: ActiveKey,
    records: Vec<ActiveKey>,
}

impl TraceState {
    fn new(path: PathBuf) -> Self {
        Self {
            origin: Instant::now(),
            path,
            next_seq: 0,
            current: ActiveKey::default(),
            records: Vec::with_capacity(4096),
        }
    }

    #[inline]
    fn now_ns(&self) -> u64 {
        // Never return 0 so callers can use 0 as the "disabled" sentinel.
        (self.origin.elapsed().as_nanos() as u64).max(1)
    }

    fn commit_current(&mut self) {
        if self.current.active {
            self.records.push(self.current);
            self.current = ActiveKey::default();
        }
    }
}

/// Initializes tracing if `REOVIM_KEY_TRACE` is set to a non-empty file path.
pub fn init() {
    let Some(path) = env::var_os("REOVIM_KEY_TRACE") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let _ = STATE.set(Mutex::new(TraceState::new(PathBuf::from(path))));
    ENABLED.store(true, Ordering::Release);
}

#[inline(always)]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Returns a monotonic timestamp in nanoseconds (> 0) when tracing is enabled, or 0 when disabled.
#[inline(always)]
pub fn enter_stage() -> u64 {
    if !ENABLED.load(Ordering::Relaxed) {
        return 0;
    }
    enter_stage_slow()
}

#[cold]
fn enter_stage_slow() -> u64 {
    let Some(lock) = STATE.get() else {
        return 0;
    };
    let Ok(st) = lock.lock() else {
        return 0;
    };
    st.now_ns()
}

/// Marks arrival of a new `nvim_input` batch.
#[inline(always)]
pub fn on_enqueue() {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    on_enqueue_slow();
}

#[cold]
fn on_enqueue_slow() {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    st.commit_current();
    let now = st.now_ns();
    st.next_seq += 1;
    st.current = ActiveKey {
        seq: st.next_seq,
        active: true,
        t_enqueue_ns: now,
        ..ActiveKey::default()
    };
}

/// Marks entry into `reovim_insert_handle_key` and returns the start timestamp (or 0 if disabled).
#[inline(always)]
pub fn enter_edit() -> u64 {
    if !ENABLED.load(Ordering::Relaxed) {
        return 0;
    }
    enter_edit_slow()
}

#[cold]
fn enter_edit_slow() -> u64 {
    let Some(lock) = STATE.get() else {
        return 0;
    };
    let Ok(mut st) = lock.lock() else {
        return 0;
    };
    let now = st.now_ns();
    if !st.current.active {
        st.next_seq += 1;
        st.current = ActiveKey {
            seq: st.next_seq,
            active: true,
            t_enqueue_ns: now,
            t_dequeue_ns: now,
            ..ActiveKey::default()
        };
    } else if st.current.t_dequeue_ns == 0 {
        st.current.t_dequeue_ns = now;
    }
    now
}

#[inline(always)]
pub fn record_edit(start_ns: u64) {
    if start_ns == 0 {
        return;
    }
    record_edit_slow(start_ns);
}

#[cold]
fn record_edit_slow(start_ns: u64) {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    let dt = st.now_ns().saturating_sub(start_ns);
    if st.current.active {
        st.current.edit_ns = st.current.edit_ns.saturating_add(dt);
    }
}

#[inline(always)]
pub fn record_on_bytes(start_ns: u64) {
    if start_ns == 0 {
        return;
    }
    record_on_bytes_slow(start_ns);
}

#[cold]
fn record_on_bytes_slow(start_ns: u64) {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    let dt = st.now_ns().saturating_sub(start_ns);
    if st.current.active {
        st.current.on_bytes_ns = st.current.on_bytes_ns.saturating_add(dt);
        st.current.on_bytes_n = st.current.on_bytes_n.saturating_add(1);
    }
}

#[inline(always)]
pub fn record_ts_parse(start_ns: u64) {
    if start_ns == 0 {
        return;
    }
    record_ts_parse_slow(start_ns);
}

#[cold]
fn record_ts_parse_slow(start_ns: u64) {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    let dt = st.now_ns().saturating_sub(start_ns);
    if st.current.active {
        st.current.ts_parse_ns = st.current.ts_parse_ns.saturating_add(dt);
        st.current.ts_parse_n = st.current.ts_parse_n.saturating_add(1);
    }
}

#[inline(always)]
pub fn record_decor_line(start_ns: u64) {
    if start_ns == 0 {
        return;
    }
    record_decor_line_slow(start_ns);
}

#[cold]
fn record_decor_line_slow(start_ns: u64) {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    let dt = st.now_ns().saturating_sub(start_ns);
    if st.current.active {
        st.current.decor_line_ns = st.current.decor_line_ns.saturating_add(dt);
        st.current.decor_line_n = st.current.decor_line_n.saturating_add(1);
    }
}

#[inline(always)]
pub fn record_ui_flush(start_ns: u64) {
    if start_ns == 0 {
        return;
    }
    record_ui_flush_slow(start_ns);
}

#[cold]
fn record_ui_flush_slow(start_ns: u64) {
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    let now = st.now_ns();
    let dt = now.saturating_sub(start_ns);
    if st.current.active {
        st.current.ui_flush_ns = st.current.ui_flush_ns.saturating_add(dt);
        st.current.t_flush_end_ns = now;
        st.commit_current();
    }
}

/// Flushes accumulated JSONL key trace records to disk at process exit.
pub fn flush() {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(lock) = STATE.get() else {
        return;
    };
    let Ok(mut st) = lock.lock() else {
        return;
    };
    st.commit_current();
    if st.records.is_empty() {
        return;
    }
    let Ok(file) = File::create(&st.path) else {
        return;
    };
    let mut out = BufWriter::new(file);
    for rec in &st.records {
        let queue_wait_ns = if rec.t_dequeue_ns >= rec.t_enqueue_ns && rec.t_dequeue_ns > 0 {
            rec.t_dequeue_ns - rec.t_enqueue_ns
        } else {
            0
        };
        let total_ns = if rec.t_flush_end_ns >= rec.t_enqueue_ns && rec.t_flush_end_ns > 0 {
            rec.t_flush_end_ns - rec.t_enqueue_ns
        } else {
            queue_wait_ns + rec.edit_ns + rec.ui_flush_ns
        };
        let _ = writeln!(
            out,
            "{{\"seq\":{},\"t_enqueue_ns\":{},\"t_dequeue_ns\":{},\"queue_wait_ns\":{},\"edit_ns\":{},\"on_bytes_ns\":{},\"on_bytes_n\":{},\"ts_parse_ns\":{},\"ts_parse_n\":{},\"decor_line_ns\":{},\"decor_line_n\":{},\"ui_flush_ns\":{},\"total_ns\":{}}}",
            rec.seq,
            rec.t_enqueue_ns,
            rec.t_dequeue_ns,
            queue_wait_ns,
            rec.edit_ns,
            rec.on_bytes_ns,
            rec.on_bytes_n,
            rec.ts_parse_ns,
            rec.ts_parse_n,
            rec.decor_line_ns,
            rec.decor_line_n,
            rec.ui_flush_ns,
            total_ns,
        );
    }
    let _ = out.flush();
    st.records.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default_and_zero_cost() {
        assert!(!is_enabled());
        assert_eq!(enter_stage(), 0);
        assert_eq!(enter_edit(), 0);
        on_enqueue();
        record_edit(0);
        record_on_bytes(0);
        record_ts_parse(0);
        record_decor_line(0);
        record_ui_flush(0);
    }
}
