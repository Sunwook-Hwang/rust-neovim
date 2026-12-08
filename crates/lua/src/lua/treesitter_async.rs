//! Background worker Tree-sitter parsing with O(1) generation swap (`WS-M1`).
//!
//! Offloads heavy initial and large-edit Tree-sitter parses off the main thread onto a
//! dedicated background worker. The main thread snapshots buffer bytes from `memline`
//! and performs an O(1) `ts_tree_copy` of `old_tree` (atomic refcount bump). When the
//! worker completes, it wakes the Neovim main loop via a process-immortal `uv_async_t`
//! handle; the main thread validates `buf.changedtick` and swaps in the new `TSTree` in
//! O(1), or discards and frees it if edits or `:bwipeout!` invalidated the generation.

use super::{
    TsMeta, check_udata, large_tree_gc_step_kib, push_ranges, reovim_ts_parser_check,
    reovim_ts_push_tree, ts_tree_root_node,
};
use crate::allocation::xfree;
use crate::ffi::{
    libuv,
    treesitter::{
        BUF_ML_LINE_COUNT, BUF_NO_EOL_LNUM, BUF_P_BIN, BUF_P_EOL, BUF_P_FIXEOL, Input,
        ParseOptions, ParseState, Point, Range, line_has_eol, ts_parser_delete,
        ts_parser_included_ranges, ts_parser_language, ts_parser_new, ts_parser_parse_with_options,
        ts_parser_set_included_ranges, ts_parser_set_language, ts_tree_copy, ts_tree_delete,
        ts_tree_get_changed_ranges, ts_tree_included_ranges,
    },
};
use crate::lua::stack::LuaStack;
use core::ffi::c_void;
use core::ptr;
use core::slice;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

const LUA_TNIL: i32 = 0;
const LUA_TUSERDATA: i32 = 7;

/// RAII owner of a `TSTree*` transferred exclusively between main thread and worker.
struct OwnedTsTree(*mut c_void);

// SAFETY: Exclusively owned `TSTree*` may move across threads.
unsafe impl Send for OwnedTsTree {}

impl OwnedTsTree {
    const fn empty() -> Self {
        Self(ptr::null_mut())
    }

    fn is_null(&self) -> bool {
        self.0.is_null()
    }

    fn as_ptr(&self) -> *const c_void {
        self.0.cast_const()
    }

    fn into_raw(mut self) -> *mut c_void {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }
}

impl Drop for OwnedTsTree {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned `TSTree*`.
            unsafe { ts_tree_delete(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// RAII owner of a temporary per-job `TSParser*`.
struct OwnedTsParser(*mut c_void);

impl Drop for OwnedTsParser {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ts_parser_new` and is uniquely owned here.
            unsafe { ts_parser_delete(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

struct SendConstPtr(*const c_void);
// SAFETY: `TSLanguage*` is a static immutable descriptor table safe to read from any thread.
unsafe impl Send for SendConstPtr {}

enum TsTextSource {
    Owned(Vec<u8>),
    LargeSnapshot {
        snap: crate::storage::large_file::LargeFileSearchSnapshot,
        omit_last_eol: bool,
    },
}

struct TsAsyncJob {
    job_id: u64,
    lang: SendConstPtr,
    ranges: Vec<Range>,
    old_tree: OwnedTsTree,
    text: TsTextSource,
    bytes: bool,
    cancel: Arc<AtomicBool>,
    async_raw: usize,
}

struct TsAsyncResult {
    tree: OwnedTsTree,
    changed: Vec<Range>,
    bytes: bool,
    fresh_gc_step_kib: Option<i32>,
}

impl TsAsyncResult {
    fn failed(bytes: bool) -> Self {
        Self {
            tree: OwnedTsTree::empty(),
            changed: Vec::new(),
            bytes,
            fresh_gc_step_kib: None,
        }
    }
}

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
static READY_RESULTS: OnceLock<Mutex<HashMap<u64, TsAsyncResult>>> = OnceLock::new();
static WORKER_TX: OnceLock<mpsc::Sender<TsAsyncJob>> = OnceLock::new();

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

unsafe extern "C" fn async_progress_cb(state: *mut ParseState) -> bool {
    // SAFETY: `state.payload` is the raw pointer to `job.cancel: AtomicBool`, alive during parse.
    unsafe {
        let cancel = &*((*state).payload as *const AtomicBool);
        cancel.load(Ordering::Relaxed)
    }
}

fn worker_tx() -> &'static mpsc::Sender<TsAsyncJob> {
    WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<TsAsyncJob>();
        let _ = std::thread::Builder::new()
            .name("rvim-ts-parse".to_string())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    run_job(job);
                }
            });
        tx
    })
}

fn run_job(job: TsAsyncJob) {
    let was_fresh = job.old_tree.is_null();
    if job.cancel.load(Ordering::Acquire) {
        return;
    }

    let text: Vec<u8> = match job.text {
        TsTextSource::Owned(v) => v,
        TsTextSource::LargeSnapshot {
            snap,
            omit_last_eol,
        } => match snap.materialize_ts_bytes(omit_last_eol) {
            Some(v) => v,
            None => {
                store_and_wake(
                    job.job_id,
                    TsAsyncResult::failed(job.bytes),
                    &job.cancel,
                    job.async_raw,
                );
                return;
            }
        },
    };

    // SAFETY: Dedicated per-job `OwnedTsParser`, immutable `TSLanguage`, owned `old_tree` copy,
    // and self-contained `text` slice. RAII guards free parser and trees on every exit path.
    let result = unsafe {
        let parser = OwnedTsParser(ts_parser_new());
        if parser.0.is_null() || !ts_parser_set_language(parser.0, job.lang.0) {
            TsAsyncResult::failed(job.bytes)
        } else {
            if !job.ranges.is_empty() {
                let _ = ts_parser_set_included_ranges(
                    parser.0,
                    job.ranges.as_ptr(),
                    job.ranges.len() as u32,
                );
            }
            let input = Input {
                payload: (&text as *const Vec<u8>).cast_mut().cast(),
                read: mem_input_read,
                encoding: 0,
                decode: None,
            };
            let options = ParseOptions {
                payload: Arc::as_ptr(&job.cancel).cast_mut().cast(),
                progress: async_progress_cb,
            };
            let new_tree = OwnedTsTree(ts_parser_parse_with_options(
                parser.0,
                job.old_tree.as_ptr(),
                input,
                options,
            ));
            drop(parser);

            if job.cancel.load(Ordering::Acquire) {
                return;
            }
            if new_tree.is_null() {
                TsAsyncResult::failed(job.bytes)
            } else {
                let mut changed_len = 0u32;
                let changed_ptr = if job.old_tree.is_null() {
                    ts_tree_included_ranges(new_tree.as_ptr(), &mut changed_len)
                } else {
                    ts_tree_get_changed_ranges(
                        job.old_tree.as_ptr(),
                        new_tree.as_ptr(),
                        &mut changed_len,
                    )
                };
                let changed = if changed_ptr.is_null() || changed_len == 0 {
                    Vec::new()
                } else {
                    slice::from_raw_parts(changed_ptr, changed_len as usize).to_vec()
                };
                if !changed_ptr.is_null() {
                    xfree(changed_ptr.cast());
                }
                let fresh_gc_step_kib = if was_fresh {
                    let nodes = crate::ffi::treesitter::ts_node_descendant_count(
                        ts_tree_root_node(new_tree.as_ptr()),
                    );
                    large_tree_gc_step_kib(nodes)
                } else {
                    None
                };
                TsAsyncResult {
                    tree: new_tree,
                    changed,
                    bytes: job.bytes,
                    fresh_gc_step_kib,
                }
            }
        }
    };

    store_and_wake(job.job_id, result, &job.cancel, job.async_raw);
}

fn store_and_wake(job_id: u64, res: TsAsyncResult, cancel: &AtomicBool, async_raw: usize) {
    if let Ok(mut map) = ready_map().lock() {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        map.insert(job_id, res);
    }
    if async_raw != 0 {
        // SAFETY: `async_raw` is a process-lifetime `uv_async_t` kept alive in `languagetree.lua`;
        // `uv_async_send` is explicitly thread-safe in libuv.
        unsafe {
            let _ = libuv::uv_async_send(async_raw as *mut c_void);
        }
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

/// Copies the exact Tree-sitter byte representation of `buffer` into a contiguous `Vec<u8>`,
/// translating internal `\n` (Vim NUL) to `\0` and matching `line_has_eol`.
unsafe fn snapshot_buffer_text(buffer: *mut c_void) -> Vec<u8> {
    // SAFETY: `buffer` is a valid main-thread `buf_T *`.
    unsafe {
        let count = *buffer.byte_add(BUF_ML_LINE_COUNT).cast::<i32>();
        if count <= 0 {
            return Vec::new();
        }
        let binary = *buffer.byte_add(BUF_P_BIN).cast::<i32>();
        let fixed = *buffer.byte_add(BUF_P_FIXEOL).cast::<i32>();
        let eol = *buffer.byte_add(BUF_P_EOL).cast::<i32>();
        let no_eol = *buffer.byte_add(BUF_NO_EOL_LNUM).cast::<i32>();

        let mut out = Vec::with_capacity((count as usize).saturating_mul(48).min(8 * 1024 * 1024));
        for lnum in 1..=count {
            let ptr = crate::storage::memline::native::ml_get_buf(buffer, lnum);
            let len = crate::storage::memline::native::ml_get_buf_len(buffer, lnum).max(0) as usize;
            if !ptr.is_null() && len > 0 {
                let start = out.len();
                let src = slice::from_raw_parts(ptr, len);
                out.extend_from_slice(src);
                // Translate Vim's internal `\n` (embedded NUL) to `\0`.
                translate_embedded_newlines_to_nul(&mut out[start..start + len]);
            }
            if line_has_eol(lnum, count, binary, fixed, eol, no_eol) {
                out.push(b'\n');
            }
        }
        out
    }
}

/// `vim.rvim.ts_parse_async_start(parser, old_tree, bufnr, bytes, async_handle) -> job_id | nil`
extern "C-unwind" fn ts_parse_async_start(lua: LuaStack) -> i32 {
    let p = reovim_ts_parser_check(lua, 1);
    let bufnr = lua.to_integer(3) as i32;
    let bytes = lua.get_top() >= 4 && lua.to_bool(4);
    let async_raw = if lua.get_top() >= 5 && lua.type_at(5) == LUA_TUSERDATA {
        crate::lua::luv::raw_async_handle(lua, 5) as usize
    } else {
        0
    };
    let old_tree_slot = if lua.type_at(2) == LUA_TNIL {
        ptr::null()
    } else {
        check_udata(lua, 2, TsMeta::Tree).cast::<*const c_void>()
    };

    // SAFETY: Called from Lua on the main editor thread; parser/tree userdata and buffer handle
    // are validated before dereferencing.
    let prepared = unsafe {
        let lang = ts_parser_language(p);
        if lang.is_null() {
            return {
                lua.push_nil();
                1
            };
        }
        let buffer = crate::api::helpers::find_buffer(bufnr);
        if buffer.is_null() {
            return {
                lua.push_nil();
                1
            };
        }
        let old_tree = if old_tree_slot.is_null() {
            ptr::null()
        } else {
            *old_tree_slot
        };

        let mut rlen = 0u32;
        let rptr = ts_parser_included_ranges(p, &mut rlen);
        let ranges = if rptr.is_null() || rlen == 0 {
            Vec::new()
        } else {
            slice::from_raw_parts(rptr, rlen as usize).to_vec()
        };

        let text = if crate::storage::large_file::is_active(buffer) {
            let count = *buffer.byte_add(BUF_ML_LINE_COUNT).cast::<i32>();
            let binary = *buffer.byte_add(BUF_P_BIN).cast::<i32>();
            let fixed = *buffer.byte_add(BUF_P_FIXEOL).cast::<i32>();
            let eol = *buffer.byte_add(BUF_P_EOL).cast::<i32>();
            let no_eol = *buffer.byte_add(BUF_NO_EOL_LNUM).cast::<i32>();
            let omit_last_eol =
                count > 0 && !line_has_eol(count, count, binary, fixed, eol, no_eol);
            crate::storage::memline::reovim_ml_flush(buffer, false);
            if count > 0
                && let Some(snap) = crate::storage::large_file::search_snapshot(buffer, 1, count)
            {
                TsTextSource::LargeSnapshot {
                    snap,
                    omit_last_eol,
                }
            } else {
                TsTextSource::Owned(snapshot_buffer_text(buffer))
            }
        } else {
            TsTextSource::Owned(snapshot_buffer_text(buffer))
        };
        let old_copy = if old_tree.is_null() {
            OwnedTsTree::empty()
        } else {
            OwnedTsTree(ts_tree_copy(old_tree))
        };
        (lang, ranges, text, old_copy)
    };

    let (lang, ranges, text, old_tree) = prepared;
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    IN_FLIGHT.with_borrow_mut(|m| {
        m.insert(job_id, Arc::clone(&cancel));
    });

    let job = TsAsyncJob {
        job_id,
        lang: SendConstPtr(lang),
        ranges,
        old_tree,
        text,
        bytes,
        cancel,
        async_raw,
    };
    if worker_tx().send(job).is_err() {
        IN_FLIGHT.with_borrow_mut(|m| {
            m.remove(&job_id);
        });
        lua.push_nil();
        return 1;
    }

    lua.push_integer(job_id as isize);
    1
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
    0
}

/// `vim.rvim.ts_parse_async_take(job_id) -> status, tree?, changed_ranges?`
///
/// `status == 0`: still running; `status == -1`: cancelled/failed; `status == 1`: ready.
extern "C-unwind" fn ts_parse_async_take(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNIL {
        lua.push_integer(-1);
        return 1;
    }
    let job_id = lua.to_integer(1) as u64;
    let maybe_res = ready_map().lock().ok().and_then(|mut m| m.remove(&job_id));
    let Some(res) = maybe_res else {
        let still_running = IN_FLIGHT.with_borrow(|m| m.contains_key(&job_id));
        lua.push_integer(if still_running { 0 } else { -1 });
        return 1;
    };
    IN_FLIGHT.with_borrow_mut(|m| {
        m.remove(&job_id);
    });
    if res.tree.is_null() {
        lua.push_integer(-1);
        return 1;
    }

    let TsAsyncResult {
        tree,
        changed,
        bytes,
        fresh_gc_step_kib,
    } = res;
    let raw_tree = tree.into_raw();

    lua.push_integer(1);
    reovim_ts_push_tree(lua, raw_tree);
    push_ranges(lua, &changed, bytes);
    if let Some(kib) = fresh_gc_step_kib {
        lua.gc_step(kib);
    }
    3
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
        (c"ts_parse_async_cancel", ts_parse_async_cancel),
        (c"ts_parse_async_take", ts_parse_async_take),
        (c"ts_parse_async_is_ready", ts_parse_async_is_ready),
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
        assert!(tree.into_raw().is_null());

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
