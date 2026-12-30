//! Background worker Tree-sitter parsing with O(1) generation swap (`WS-M1`).
//!
//! Offloads heavy initial and large-edit Tree-sitter parses off the main thread onto a
//! dedicated background worker. The main thread snapshots buffer bytes from `memline`
//! and performs an O(1) `ts_tree_copy` of `old_tree` (atomic refcount bump). When the
//! worker completes, it wakes the Neovim main loop via a process-immortal `uv_async_t`
//! handle; the main thread validates `buf.changedtick` and swaps in the new `TSTree` in
//! O(1), or discards and frees it if edits or `:bwipeout!` invalidated the generation.
//!
//! A parse has a budget of time, what is left of 'redrawtime'. When it is used up the parse halts, and
//! the worker keeps it: the next parse goes on with it, as one in the main thread does.

use super::{
    OwnedTsParser, OwnedTsTree, TsLanguageRef, large_tree_gc_step_kib, push_ranges,
    reovim_ts_push_tree, with_parser, with_tree_opt,
};
use crate::ffi::treesitter::{
    Input, ParseOptions, ParseState, ParsedText, Point, Range, line_has_eol,
    ts_parser_parse_with_options,
};
use crate::lua::luv::LuvAsyncWaker;
use crate::lua::stack::LuaStack;
use crate::storage::updates::OldBytes;
use core::ffi::c_void;
use core::ptr;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

const LUA_TNIL: i32 = 0;
const LUA_TNUMBER: i32 = 3;
const LUA_TUSERDATA: i32 = 7;

enum TsTextSource {
    Owned(Vec<u8>),
    LargeSnapshot {
        snap: crate::storage::large_file::LargeFileSearchSnapshot,
        omit_last_eol: bool,
    },
}

struct TsAsyncJob {
    job_id: u64,
    bufnr: i32,
    lang: TsLanguageRef,
    ranges: Vec<Range>,
    old_tree: OwnedTsTree,
    text: TsTextSource,
    parsed: ParsedText,
    bytes: bool,
    budget: Duration,
    cancel: Arc<AtomicBool>,
    waker: Option<LuvAsyncWaker>,
}

enum WorkerMessage {
    Start(Box<TsAsyncJob>),
    /// Goes on with a halted job.
    Resume(u64, Duration),
    /// The job was cancelled. Its parse is given up if it is halted.
    Forget(u64),
}

/// A parse in the worker, which begins or goes on.
struct RunningParse {
    parser: OwnedTsParser,
    text: Vec<u8>,
    job: TsAsyncJob,
}

struct TsAsyncResult {
    /// How long the worker has parsed since the job was started or resumed.
    elapsed: Duration,
    /// The budget was used up before the parse was done.
    is_halted: bool,
    tree: OwnedTsTree,
    changed: Vec<Range>,
    /// The buffer and the ranges of the tree, if it has other syntax than the old tree.
    other_syntax: Option<(i32, Vec<Range>)>,
    bytes: bool,
    fresh_gc_step_kib: Option<i32>,
}

impl TsAsyncResult {
    fn failed(bytes: bool) -> Self {
        Self {
            elapsed: Duration::ZERO,
            is_halted: false,
            tree: OwnedTsTree::empty(),
            changed: Vec::new(),
            other_syntax: None,
            bytes,
            fresh_gc_step_kib: None,
        }
    }
}

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
static READY_RESULTS: OnceLock<Mutex<HashMap<u64, TsAsyncResult>>> = OnceLock::new();
/// Signalled for each new entry of `READY_RESULTS`.
static RESULT_CAME: Condvar = Condvar::new();
static WORKER_TX: OnceLock<mpsc::Sender<WorkerMessage>> = OnceLock::new();

thread_local! {
    static IN_FLIGHT: RefCell<HashMap<u64, Arc<AtomicBool>>> = RefCell::new(HashMap::new());
}

fn ready_map() -> &'static Mutex<HashMap<u64, TsAsyncResult>> {
    READY_RESULTS.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe extern "C" fn mem_input_read(
    payload: *mut c_void,
    byte_index: u32,
    _position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    // SAFETY: `payload` points to `job.text: Vec<u8>` alive for the entire parse call.
    unsafe {
        let text = &*(payload as *const Vec<u8>);
        let idx = byte_index as usize;
        if idx >= text.len() {
            *bytes_read = 0;
            return ptr::null();
        }
        let rem = text.len() - idx;
        *bytes_read = rem.min(u32::MAX as usize) as u32;
        text.as_ptr().add(idx)
    }
}

/// When a parse has to stop.
struct ParseLimit<'a> {
    cancel: &'a AtomicBool,
    started: Instant,
    budget: Duration,
}

impl ParseLimit<'_> {
    fn is_reached(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.started.elapsed() > self.budget
    }
}

unsafe extern "C" fn async_progress_cb(state: *mut ParseState) -> bool {
    // SAFETY: `state.payload` is the raw pointer to the `ParseLimit` of the parse, alive during it.
    unsafe {
        let limit = &*((*state).payload as *const ParseLimit<'_>);
        limit.is_reached()
    }
}

fn worker_tx() -> &'static mpsc::Sender<WorkerMessage> {
    WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WorkerMessage>();
        let _ = std::thread::Builder::new()
            .name("rvim-ts-parse".to_string())
            .spawn(move || {
                let mut halted: HashMap<u64, RunningParse> = HashMap::new();
                while let Ok(message) = rx.recv() {
                    let parse = match message {
                        WorkerMessage::Start(job) => begin_parse(*job),
                        WorkerMessage::Resume(job_id, budget) => {
                            halted.remove(&job_id).map(|mut parse| {
                                parse.job.budget = budget;
                                parse
                            })
                        }
                        WorkerMessage::Forget(job_id) => {
                            halted.remove(&job_id);
                            None
                        }
                    };
                    if let Some(parse) = parse.and_then(run_parse) {
                        halted.insert(parse.job.job_id, parse);
                    }
                }
            });
        tx
    })
}

/// `None`: the job was cancelled, or it failed and that is its result.
fn begin_parse(mut job: TsAsyncJob) -> Option<RunningParse> {
    if job.cancel.load(Ordering::Acquire) {
        return None;
    }
    let text = match core::mem::replace(&mut job.text, TsTextSource::Owned(Vec::new())) {
        TsTextSource::Owned(text) => Some(text),
        TsTextSource::LargeSnapshot {
            snap,
            omit_last_eol,
        } => snap.materialize_ts_bytes(omit_last_eol),
    };
    let parser = OwnedTsParser::new_with_language(job.lang);
    let (Some(text), Some(parser)) = (text, parser) else {
        store_and_wake(&job, TsAsyncResult::failed(job.bytes));
        return None;
    };
    if !job.ranges.is_empty() {
        let _ = parser.set_included_ranges(&job.ranges);
    }
    Some(RunningParse { parser, text, job })
}

/// Parses until the end or until the budget is used up: then the parse is returned, to go on with.
fn run_parse(parse: RunningParse) -> Option<RunningParse> {
    let RunningParse { parser, text, job } = &parse;
    let input = Input {
        payload: (text as *const Vec<u8>).cast_mut().cast(),
        read: mem_input_read,
        encoding: 0,
        decode: None,
    };
    let limit = ParseLimit {
        cancel: &job.cancel,
        started: Instant::now(),
        budget: job.budget,
    };
    let options = ParseOptions {
        payload: (&raw const limit).cast_mut().cast(),
        progress: async_progress_cb,
    };
    // SAFETY: Dedicated per-job `OwnedTsParser`, immutable `TSLanguage`, owned `old_tree` copy,
    // and self-contained `text` slice alive across `ts_parser_parse_with_options`.
    let new_tree = OwnedTsTree::from_option(unsafe {
        ts_parser_parse_with_options(parser, job.old_tree.as_tree(), input, options)
    })
    .describing(Some(job.parsed));
    let elapsed = limit.started.elapsed();

    if job.cancel.load(Ordering::Acquire) {
        return None;
    }
    let Some(tree_ref) = new_tree.as_tree() else {
        let is_halted = elapsed > job.budget;
        let result = TsAsyncResult {
            elapsed,
            is_halted,
            ..TsAsyncResult::failed(job.bytes)
        };
        store_and_wake(job, result);
        return is_halted.then_some(parse);
    };
    let was_fresh = job.old_tree.is_null();
    let changed = match job.old_tree.as_tree() {
        None => tree_ref.included_ranges().to_vec(),
        Some(old) => old.changed_ranges(tree_ref).to_vec(),
    };
    let fresh_gc_step_kib = if was_fresh {
        large_tree_gc_step_kib(new_tree.descendant_count())
    } else {
        None
    };
    // As in `reovim_ts_parser_parse`.
    let is_same = !was_fresh
        && changed.is_empty()
        && job.old_tree.descendant_count() == new_tree.descendant_count();
    let result = TsAsyncResult {
        elapsed,
        is_halted: false,
        tree: new_tree,
        changed,
        other_syntax: (!is_same).then(|| (job.bufnr, job.ranges.clone())),
        bytes: job.bytes,
        fresh_gc_step_kib,
    };
    store_and_wake(job, result);
    None
}

fn store_and_wake(job: &TsAsyncJob, result: TsAsyncResult) {
    if let Ok(mut map) = ready_map().lock() {
        if job.cancel.load(Ordering::Acquire) {
            return;
        }
        map.insert(job.job_id, result);
        RESULT_CAME.notify_all();
    }
    if let Some(waker) = &job.waker {
        waker.wake();
    }
}

/// Pure Safe Rust translation of Vim's internal `\n` (embedded NUL) bytes to `\0`.
pub fn translate_embedded_newlines_to_nul(buf: &mut [u8]) {
    for byte in buf {
        if *byte == b'\n' {
            *byte = 0;
        }
    }
}

/// Copies the exact Tree-sitter byte representation of `live_buf` into a contiguous `Vec<u8>`,
/// translating internal `\n` (Vim NUL) to `\0` and matching `line_has_eol`.
fn snapshot_buffer_text(live_buf: reovim_base::typed_refs::LiveBuffer<'_>) -> Vec<u8> {
    use reovim_base::typed_refs::buf;
    let count = live_buf.line_count();
    if count <= 0 {
        return Vec::new();
    }
    let binary = live_buf.read(buf::BINARY);
    let fixed = live_buf.read(buf::FIXEOL);
    let eol = live_buf.read(buf::EOL);
    let no_eol = live_buf.read(buf::NOEOL_LINE);

    let mut out = Vec::with_capacity((count as usize).saturating_mul(48).min(8 * 1024 * 1024));
    for lnum in 1..=count {
        crate::storage::memline::with_stored_line(live_buf, lnum, |src| {
            if !src.is_empty() {
                let start = out.len();
                out.extend_from_slice(src);
                // Translate Vim's internal `\n` (embedded NUL) to `\0`.
                translate_embedded_newlines_to_nul(&mut out[start..start + src.len()]);
            }
        });
        if line_has_eol(lnum, count, binary, fixed, eol, no_eol) {
            out.push(b'\n');
        }
    }
    out
}

/// How long a parse may run: the nanoseconds at `at`, without a limit if there is no number.
fn budget_at(lua: LuaStack, at: i32) -> Duration {
    if lua.type_at(at) == LUA_TNUMBER {
        duration_at(lua, at)
    } else {
        Duration::MAX
    }
}

/// The nanoseconds at `at`, none for a value that is no number above 0.
fn duration_at(lua: LuaStack, at: i32) -> Duration {
    let nanoseconds = lua.to_number(at);
    if nanoseconds > 0.0 {
        Duration::try_from_secs_f64(nanoseconds / 1e9).unwrap_or(Duration::MAX)
    } else {
        Duration::ZERO
    }
}

/// `vim.rvim.ts_parse_async_start(parser, old_tree, bufnr, bytes, async_handle, budget_ns) -> job_id | nil`
extern "C-unwind" fn ts_parse_async_start(lua: LuaStack) -> i32 {
    let bufnr = lua.to_integer(3) as i32;
    let bytes = lua.to_bool(4);
    let waker = (lua.type_at(5) == LUA_TUSERDATA).then(|| crate::lua::luv::async_waker(lua, 5));
    let Some((lang, ranges)) = with_parser(lua, 1, |p| {
        let lang = p.language()?;
        Some((lang, p.included_ranges().to_vec()))
    }) else {
        lua.push_nil();
        return 1;
    };
    let Some(live_buf) =
        reovim_base::typed_refs::LiveBuffer::from_raw(crate::api::helpers::find_buffer(bufnr))
    else {
        lua.push_nil();
        return 1;
    };
    let now = ParsedText::now(live_buf);
    let (parsed, old_tree) = if lua.type_at(2) == LUA_TNIL {
        None
    } else {
        with_tree_opt(lua, 2, |old| {
            let copy = old.describes(now).then(|| old.copy());
            (now.in_place_of(Some(old)), copy)
        })
    }
    .unwrap_or((now, None));
    let buffer = live_buf.as_ptr();
    let text = if crate::storage::large_file::is_active(live_buf) {
        use reovim_base::typed_refs::buf;
        let count = live_buf.line_count();
        let binary = live_buf.read(buf::BINARY);
        let fixed = live_buf.read(buf::FIXEOL);
        let eol = live_buf.read(buf::EOL);
        let no_eol = live_buf.read(buf::NOEOL_LINE);
        let omit_last_eol = count > 0 && !line_has_eol(count, count, binary, fixed, eol, no_eol);
        crate::storage::memline::ml_flush_live(&mut live_buf.to_mut(), false);
        if count > 0
            && let Some(snap) = crate::storage::large_file::search_snapshot(buffer, 1, count)
        {
            TsTextSource::LargeSnapshot {
                snap,
                omit_last_eol,
            }
        } else {
            TsTextSource::Owned(snapshot_buffer_text(live_buf))
        }
    } else {
        TsTextSource::Owned(snapshot_buffer_text(live_buf))
    };

    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    IN_FLIGHT.with_borrow_mut(|m| {
        m.insert(job_id, Arc::clone(&cancel));
    });

    let job = TsAsyncJob {
        job_id,
        bufnr,
        lang,
        ranges,
        old_tree: old_tree.unwrap_or_else(OwnedTsTree::empty),
        text,
        parsed,
        bytes,
        budget: budget_at(lua, 6),
        cancel,
        waker,
    };
    if worker_tx()
        .send(WorkerMessage::Start(Box::new(job)))
        .is_err()
    {
        IN_FLIGHT.with_borrow_mut(|m| {
            m.remove(&job_id);
        });
        lua.push_nil();
        return 1;
    }

    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.ts_tree_describes(old_tree?, bufnr) -> boolean`: whether the edits of the tree told each change
/// of the text since its parse. Without a tree: whether no change is told now.
extern "C-unwind" fn ts_tree_describes(lua: LuaStack) -> i32 {
    let buffer = crate::api::helpers::find_buffer(lua.to_integer(2) as i32);
    let is_told = reovim_base::typed_refs::LiveBuffer::from_raw(buffer).is_some_and(|buffer| {
        if lua.type_at(1) == LUA_TNIL {
            return crate::storage::updates::change_told_now(buffer).is_none();
        }
        let now = ParsedText::now(buffer);
        !now.is_inside_change()
            && with_tree_opt(lua, 1, |tree| tree.describes(now)).unwrap_or(false)
    });
    lua.push_bool(is_told);
    1
}

/// `vim.rvim.ts_deleted_bytes(tree, bufnr, old_row, new_row, old_byte, new_byte) -> integer`: the right
/// `old_byte` for the change that `on_bytes` tells now.
extern "C-unwind" fn ts_deleted_bytes(lua: LuaStack) -> i32 {
    let [lines, new_lines, told, told_new] = [3, 4, 5, 6].map(|at| lua.to_integer(at) as i64);
    let buffer = crate::api::helpers::find_buffer(lua.to_integer(2) as i32);
    let bytes = reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
        .filter(|&buffer| {
            crate::storage::updates::change_told_now(buffer)
                .is_some_and(|told| told.old_bytes == OldBytes::Counted)
        })
        .zip(with_tree_opt(lua, 1, |tree| tree.text()).flatten())
        .map_or(told, |(buffer, text)| {
            let now = ParsedText::now(buffer);
            text.deleted_bytes(now, [lines, new_lines], [told, told_new])
        });
    lua.push_integer(bytes as isize);
    1
}

/// `vim.rvim.ts_parse_async_resume(job_id, budget_ns)`: goes on with a halted job.
extern "C-unwind" fn ts_parse_async_resume(lua: LuaStack) -> i32 {
    let job_id = lua.to_integer(1) as u64;
    let message = WorkerMessage::Resume(job_id, budget_at(lua, 2));
    if worker_tx().send(message).is_err() {
        IN_FLIGHT.with_borrow_mut(|m| m.remove(&job_id));
    }
    0
}

/// `vim.rvim.ts_parse_async_cancel(job_id)`
extern "C-unwind" fn ts_parse_async_cancel(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNIL {
        return 0;
    }
    let job_id = lua.to_integer(1) as u64;
    IN_FLIGHT.with_borrow_mut(|m| {
        if let Some(cancel) = m.remove(&job_id) {
            cancel.store(true, Ordering::Release);
        }
    });
    if let Ok(mut map) = ready_map().lock() {
        // Removing drops any already-finished `TsAsyncResult`, freeing `TSTree` and `Range*`.
        map.remove(&job_id);
    }
    let _ = worker_tx().send(WorkerMessage::Forget(job_id));
    0
}

/// `vim.rvim.ts_parse_async_take(job_id, wait_ns) -> status, tree?, changed_ranges?, elapsed_ns?`
///
/// `status == 0`: still running after `wait_ns`; `status == -1`: cancelled/failed; `status == 1`: ready;
/// `status == 2`: the budget is used up, `ts_parse_async_resume()` goes on.
extern "C-unwind" fn ts_parse_async_take(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNIL {
        lua.push_integer(-1);
        return 1;
    }
    let job_id = lua.to_integer(1) as u64;
    let is_running = IN_FLIGHT.with_borrow(|m| m.contains_key(&job_id));
    let maybe_res = ready_map().lock().ok().and_then(|map| {
        let wait = if is_running {
            duration_at(lua, 2)
        } else {
            Duration::ZERO
        };
        let is_missing = |map: &mut HashMap<_, _>| !map.contains_key(&job_id);
        let (mut map, _) = RESULT_CAME.wait_timeout_while(map, wait, is_missing).ok()?;
        map.remove(&job_id)
    });
    let Some(res) = maybe_res else {
        lua.push_integer(if is_running { 0 } else { -1 });
        return 1;
    };
    if res.is_halted {
        lua.push_integer(2);
        lua.push_nil();
        lua.push_nil();
        lua.push_number(res.elapsed.as_nanos() as f64);
        return 4;
    }
    IN_FLIGHT.with_borrow_mut(|m| {
        m.remove(&job_id);
    });
    if res.tree.is_null() {
        lua.push_integer(-1);
        return 1;
    }

    let TsAsyncResult {
        elapsed,
        is_halted: _,
        tree,
        changed,
        other_syntax,
        bytes,
        fresh_gc_step_kib,
    } = res;
    lua.push_integer(1);
    reovim_ts_push_tree(lua, tree);
    if let Some((bufnr, ranges)) = other_syntax {
        super::highlight::drop_ts_hl_cache_tree(bufnr, &ranges);
    }
    push_ranges(lua, &changed, bytes);
    lua.push_number(elapsed.as_nanos() as f64);
    if let Some(kib) = fresh_gc_step_kib {
        lua.gc_step(kib);
    }
    4
}

/// `vim.rvim.ts_parse_async_is_ready(job_id) -> boolean`
extern "C-unwind" fn ts_parse_async_is_ready(lua: LuaStack) -> i32 {
    let ready = if lua.type_at(1) == LUA_TNIL {
        true
    } else {
        let job_id = lua.to_integer(1) as u64;
        let in_ready = ready_map()
            .lock()
            .map(|m| m.contains_key(&job_id))
            .unwrap_or(false);
        let in_flight = IN_FLIGHT.with_borrow(|m| m.contains_key(&job_id));
        in_ready || !in_flight
    };
    lua.push_bool(ready);
    1
}

/// `vim.rvim.ts_parse_async_pending_count() -> integer`
extern "C-unwind" fn ts_parse_async_pending_count(lua: LuaStack) -> i32 {
    let inflight = IN_FLIGHT.with_borrow(|m| m.len());
    let ready = ready_map().lock().map(|m| m.len()).unwrap_or(0);
    lua.push_integer((inflight + ready) as isize);
    1
}

/// Registers `vim.rvim.ts_parse_async_*` onto the `vim.rvim` table at the top of the Lua stack.
pub(crate) fn register_lua(lua: LuaStack) {
    for &(name, func) in &[
        (
            c"ts_parse_async_start",
            ts_parse_async_start as crate::lua::stack::SafeLuaFn,
        ),
        (c"ts_parse_async_resume", ts_parse_async_resume),
        (c"ts_parse_async_cancel", ts_parse_async_cancel),
        (c"ts_parse_async_take", ts_parse_async_take),
        (c"ts_parse_async_is_ready", ts_parse_async_is_ready),
        (c"ts_tree_describes", ts_tree_describes),
        (c"ts_deleted_bytes", ts_deleted_bytes),
        (
            c"ts_parse_async_pending_count",
            ts_parse_async_pending_count,
        ),
    ] {
        lua.push_cclosure(func, 0);
        lua.set_field(-2, name);
    }
}

#[cfg(test)]
mod async_safe_tests {
    use super::{OwnedTsTree, TsAsyncResult, translate_embedded_newlines_to_nul};

    #[test]
    fn owned_ts_tree_empty_and_failed_result_are_safe() {
        let tree = OwnedTsTree::empty();
        assert!(tree.is_null());
        assert!(tree.as_tree().is_none());

        let failed = TsAsyncResult::failed(true);
        assert!(failed.tree.is_null());
        assert!(failed.changed.is_empty());
        assert!(failed.bytes);
        assert_eq!(failed.fresh_gc_step_kib, None);
    }

    #[test]
    fn translate_embedded_newlines_replaces_only_lf() {
        let mut buf = *b"ab\ncd\n\0ef";
        translate_embedded_newlines_to_nul(&mut buf);
        assert_eq!(&buf, b"ab\0cd\0\0ef");
    }
}
