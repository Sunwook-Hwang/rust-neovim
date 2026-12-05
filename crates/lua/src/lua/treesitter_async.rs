//! Background worker Tree-sitter parsing with O(1) generation swap (`WS-M1`).
//!
//! Offloads heavy initial and large-edit Tree-sitter parses off the main thread onto a
//! dedicated background worker. The main thread snapshots buffer bytes from `memline`
//! and performs an O(1) `ts_tree_copy` of `old_tree` (atomic refcount bump). When the
//! worker completes, it wakes the Neovim main loop via a process-immortal `uv_async_t`
//! handle; the main thread validates `buf.changedtick` and swaps in the new `TSTree` in
//! O(1), or discards and frees it if edits or `:bwipeout!` invalidated the generation.

use super::{
    State, TsMeta, check_udata, reovim_ts_parser_check, reovim_ts_push_ranges, reovim_ts_push_tree,
    step_gc_for_large_tree,
};
use crate::allocation::xfree;
use crate::ffi::{
    libc_ext::memchr as c_memchr,
    libuv,
    luajit::{
        lua_gettop, lua_pushcclosure, lua_pushinteger, lua_pushnil, lua_setfield, lua_toboolean,
        lua_tointeger, lua_type,
    },
    treesitter::{
        BUF_ML_LINE_COUNT, BUF_NO_EOL_LNUM, BUF_P_BIN, BUF_P_EOL, BUF_P_FIXEOL, Input,
        ParseOptions, ParseState, Point, Range, line_has_eol, ts_parser_delete,
        ts_parser_included_ranges, ts_parser_language, ts_parser_new, ts_parser_parse_with_options,
        ts_parser_set_included_ranges, ts_parser_set_language, ts_tree_copy, ts_tree_delete,
        ts_tree_get_changed_ranges, ts_tree_included_ranges,
    },
};
use core::ffi::c_void;
use core::ptr;
use core::slice;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

const LUA_TNIL: i32 = 0;
const LUA_TUSERDATA: i32 = 7;

struct SendMutPtr(*mut c_void);
// SAFETY: Owned `TSTree*` / `Range*` transferred exclusively between main thread and worker.
unsafe impl Send for SendMutPtr {}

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
    old_tree: SendMutPtr,
    text: TsTextSource,
    bytes: bool,
    cancel: Arc<AtomicBool>,
    async_raw: usize,
}

struct TsAsyncResult {
    tree: SendMutPtr,
    changed: SendMutPtr,
    changed_len: usize,
    bytes: bool,
    was_fresh: bool,
}

impl Drop for TsAsyncResult {
    fn drop(&mut self) {
        // SAFETY: Any un-taken tree/changed range is exclusively owned by this result.
        unsafe {
            if !self.changed.0.is_null() {
                xfree(self.changed.0);
                self.changed.0 = ptr::null_mut();
            }
            if !self.tree.0.is_null() {
                ts_tree_delete(self.tree.0);
                self.tree.0 = ptr::null_mut();
            }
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
    let was_fresh = job.old_tree.0.is_null();
    if job.cancel.load(Ordering::Acquire) {
        // SAFETY: `old_tree` is our owned copy.
        unsafe {
            if !job.old_tree.0.is_null() {
                ts_tree_delete(job.old_tree.0);
            }
        }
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
                // SAFETY: `old_tree` is our owned copy.
                unsafe {
                    if !job.old_tree.0.is_null() {
                        ts_tree_delete(job.old_tree.0);
                    }
                }
                let result = TsAsyncResult {
                    tree: SendMutPtr(ptr::null_mut()),
                    changed: SendMutPtr(ptr::null_mut()),
                    changed_len: 0,
                    bytes: job.bytes,
                    was_fresh,
                };
                store_and_wake(job.job_id, result, &job.cancel, job.async_raw);
                return;
            }
        },
    };

    // SAFETY: Dedicated per-job `TSParser`, immutable `TSLanguage`, owned `old_tree` copy,
    // and self-contained `text` slice.
    let result = unsafe {
        let parser = ts_parser_new();
        if parser.is_null() || !ts_parser_set_language(parser, job.lang.0) {
            if !parser.is_null() {
                ts_parser_delete(parser);
            }
            if !job.old_tree.0.is_null() {
                ts_tree_delete(job.old_tree.0);
            }
            TsAsyncResult {
                tree: SendMutPtr(ptr::null_mut()),
                changed: SendMutPtr(ptr::null_mut()),
                changed_len: 0,
                bytes: job.bytes,
                was_fresh,
            }
        } else {
            if !job.ranges.is_empty() {
                let _ = ts_parser_set_included_ranges(
                    parser,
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
            let new_tree = ts_parser_parse_with_options(parser, job.old_tree.0, input, options);
            ts_parser_delete(parser);

            if new_tree.is_null() || job.cancel.load(Ordering::Acquire) {
                if !new_tree.is_null() {
                    ts_tree_delete(new_tree);
                }
                if !job.old_tree.0.is_null() {
                    ts_tree_delete(job.old_tree.0);
                }
                if job.cancel.load(Ordering::Acquire) {
                    return;
                }
                TsAsyncResult {
                    tree: SendMutPtr(ptr::null_mut()),
                    changed: SendMutPtr(ptr::null_mut()),
                    changed_len: 0,
                    bytes: job.bytes,
                    was_fresh,
                }
            } else {
                let mut changed_len = 0u32;
                let changed = if job.old_tree.0.is_null() {
                    ts_tree_included_ranges(new_tree, &mut changed_len)
                } else {
                    ts_tree_get_changed_ranges(job.old_tree.0, new_tree, &mut changed_len)
                };
                if !job.old_tree.0.is_null() {
                    ts_tree_delete(job.old_tree.0);
                }
                TsAsyncResult {
                    tree: SendMutPtr(new_tree),
                    changed: SendMutPtr(changed.cast()),
                    changed_len: changed_len as usize,
                    bytes: job.bytes,
                    was_fresh,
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
                let mut p = out.as_mut_ptr().add(start);
                let mut rem = len;
                while rem > 0 {
                    let found = c_memchr(p.cast(), i32::from(b'\n'), rem).cast::<u8>();
                    if found.is_null() {
                        break;
                    }
                    *found = 0;
                    let advance = found.offset_from(p) as usize + 1;
                    p = found.add(1);
                    rem -= advance;
                }
            }
            if line_has_eol(lnum, count, binary, fixed, eol, no_eol) {
                out.push(b'\n');
            }
        }
        out
    }
}

/// `vim.rvim.ts_parse_async_start(parser, old_tree, bufnr, bytes, async_handle) -> job_id | nil`
unsafe extern "C-unwind" fn ts_parse_async_start(state: *mut State) -> i32 {
    // SAFETY: Called from Lua on the main editor thread with a live `lua_State*`; parser/tree
    // userdata and buffer handle are validated before dereferencing.
    unsafe {
        let p = reovim_ts_parser_check(state, 1);
        let lang = ts_parser_language(p);
        if lang.is_null() {
            lua_pushnil(state);
            return 1;
        }
        let old_tree = if lua_type(state, 2) == LUA_TNIL {
            ptr::null()
        } else {
            let data = check_udata(state, 2, TsMeta::Tree, c"treesitter_tree".as_ptr().cast())
                .cast::<*const c_void>();
            if data.is_null() { ptr::null() } else { *data }
        };
        let bufnr = lua_tointeger(state, 3) as i32;
        let buffer = crate::api::helpers::reovim_api_helpers_host.find_buffer(bufnr);
        if buffer.is_null() {
            lua_pushnil(state);
            return 1;
        }
        let bytes = lua_gettop(state) >= 4 && lua_toboolean(state, 4) != 0;
        let async_raw = if lua_gettop(state) >= 5 && lua_type(state, 5) == LUA_TUSERDATA {
            crate::lua::luv::raw_async_handle(state, 5) as usize
        } else {
            0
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
            crate::storage::memline::reovim_ml_flush(buffer, false, crate::host_tables::memline());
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
            ptr::null_mut()
        } else {
            ts_tree_copy(old_tree)
        };

        let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        IN_FLIGHT.with_borrow_mut(|m| {
            m.insert(job_id, Arc::clone(&cancel));
        });

        let job = TsAsyncJob {
            job_id,
            lang: SendConstPtr(lang),
            ranges,
            old_tree: SendMutPtr(old_copy),
            text,
            bytes,
            cancel,
            async_raw,
        };
        if worker_tx().send(job).is_err() {
            IN_FLIGHT.with_borrow_mut(|m| {
                m.remove(&job_id);
            });
            lua_pushnil(state);
            return 1;
        }

        lua_pushinteger(state, job_id as isize);
        1
    }
}

/// `vim.rvim.ts_parse_async_cancel(job_id)`
unsafe extern "C-unwind" fn ts_parse_async_cancel(state: *mut State) -> i32 {
    // SAFETY: Called from Lua on the main editor thread with a live `lua_State*`.
    unsafe {
        if lua_type(state, 1) == LUA_TNIL {
            return 0;
        }
        let job_id = lua_tointeger(state, 1) as u64;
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
}

/// `vim.rvim.ts_parse_async_take(job_id) -> status, tree?, changed_ranges?`
///
/// `status == 0`: still running; `status == -1`: cancelled/failed; `status == 1`: ready.
unsafe extern "C-unwind" fn ts_parse_async_take(state: *mut State) -> i32 {
    // SAFETY: Called from Lua on the main editor thread with a live `lua_State*`; any taken
    // `TSTree*` and `Range*` are exclusively owned and transferred or freed once.
    unsafe {
        if lua_type(state, 1) == LUA_TNIL {
            lua_pushinteger(state, -1);
            return 1;
        }
        let job_id = lua_tointeger(state, 1) as u64;
        let maybe_res = ready_map().lock().ok().and_then(|mut m| m.remove(&job_id));
        let Some(mut res) = maybe_res else {
            let still_running = IN_FLIGHT.with_borrow(|m| m.contains_key(&job_id));
            lua_pushinteger(state, if still_running { 0 } else { -1 });
            return 1;
        };
        IN_FLIGHT.with_borrow_mut(|m| {
            m.remove(&job_id);
        });
        if res.tree.0.is_null() {
            lua_pushinteger(state, -1);
            return 1;
        }

        let tree = res.tree.0;
        res.tree.0 = ptr::null_mut();
        let changed = res.changed.0.cast::<Range>();
        res.changed.0 = ptr::null_mut();
        let changed_len = res.changed_len;
        let bytes = res.bytes;
        let was_fresh = res.was_fresh;

        lua_pushinteger(state, 1);
        reovim_ts_push_tree(state, tree);
        reovim_ts_push_ranges(state, changed, changed_len, bytes);
        if !changed.is_null() {
            xfree(changed.cast());
        }
        if was_fresh {
            step_gc_for_large_tree(state, tree);
        }
        3
    }
}

/// `vim.rvim.ts_parse_async_is_ready(job_id) -> boolean`
unsafe extern "C-unwind" fn ts_parse_async_is_ready(state: *mut State) -> i32 {
    // SAFETY: Called from Lua on the main editor thread with a live `lua_State*`.
    unsafe {
        let ready = if lua_type(state, 1) == LUA_TNIL {
            true
        } else {
            let job_id = lua_tointeger(state, 1) as u64;
            let in_ready = ready_map()
                .lock()
                .map(|m| m.contains_key(&job_id))
                .unwrap_or(false);
            let in_flight = IN_FLIGHT.with_borrow(|m| m.contains_key(&job_id));
            in_ready || !in_flight
        };
        crate::ffi::luajit::lua_pushboolean(state, i32::from(ready));
        1
    }
}

/// `vim.rvim.ts_parse_async_pending_count() -> integer`
unsafe extern "C-unwind" fn ts_parse_async_pending_count(state: *mut State) -> i32 {
    // SAFETY: Called from Lua on the main editor thread with a live `lua_State*`.
    unsafe {
        let inflight = IN_FLIGHT.with_borrow(|m| m.len());
        let ready = ready_map().lock().map(|m| m.len()).unwrap_or(0);
        lua_pushinteger(state, (inflight + ready) as isize);
        1
    }
}

/// Registers `vim.rvim.ts_parse_async_*` onto the `vim.rvim` table at the top of the Lua stack.
pub(crate) unsafe fn register_lua(state: *mut State) {
    // SAFETY: Caller has the `vim.rvim` table on top of a valid main-thread `lua_State*`.
    unsafe {
        lua_pushcclosure(state, ts_parse_async_start, 0);
        lua_setfield(state, -2, c"ts_parse_async_start".as_ptr().cast());

        lua_pushcclosure(state, ts_parse_async_cancel, 0);
        lua_setfield(state, -2, c"ts_parse_async_cancel".as_ptr().cast());

        lua_pushcclosure(state, ts_parse_async_take, 0);
        lua_setfield(state, -2, c"ts_parse_async_take".as_ptr().cast());

        lua_pushcclosure(state, ts_parse_async_is_ready, 0);
        lua_setfield(state, -2, c"ts_parse_async_is_ready".as_ptr().cast());

        lua_pushcclosure(state, ts_parse_async_pending_count, 0);
        lua_setfield(state, -2, c"ts_parse_async_pending_count".as_ptr().cast());
    }
}
