//! Tree-sitter parses in the worker threads of the editor, for several buffers at the same time.
//!
//! The main thread takes a snapshot of the buffer, which copies no text, and a copy of the old tree, which counts
//! its owners. A worker of the shared pool parses that and touches nothing of the editor. It leaves the result in
//! `READY_RESULTS` and wakes the main loop through a `uv_async_t`. The main thread takes the new tree when the
//! text is still the one that was parsed; an edit or `:bwipeout!` cancels the parse.
//!
//! A parse has a budget of time, what is left of 'redrawtime'. When it is used up the parse halts, and
//! its result has the parse with it: the next parse goes on with that, as one in the main thread does.

use super::highlight::{InjOutcome, InjectionScan, push_injections};
use super::{
    OwnedTsParser, OwnedTsTree, large_tree_gc_step_kib, push_ranges, range_from_lua, regions,
    reovim_ts_push_tree, with_parser, with_tree_opt,
};
use crate::ffi::treesitter::{
    Input, ParseOptions, ParseState, ParsedText, Point, Range, SnapshotInput, TsLanguageRef,
    TsParser, TsTree, line_has_eol, ts_parser_parse_with_options,
};
use crate::lua::luv::LuvAsyncWaker;
use crate::lua::stack::LuaStack;
use crate::storage::text_view::BufferSnapshot;
use crate::storage::updates::OldBytes;
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{LiveBuffer, buf};
use reovim_base::worker_pool::{CancelToken, Lane, pool};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

const LUA_TNIL: i32 = 0;
const LUA_TNUMBER: i32 = 3;
const LUA_TUSERDATA: i32 = 7;

/// How long a parse of a buffer that is not on the screen goes on before it queues again. With one CPU all parses
/// share one worker, and the user waits for those on the screen.
const BACKGROUND_SLICE: Duration = Duration::from_millis(10);

/// The text that a parse reads.
enum TsTextSource {
    Snapshot(Box<SnapshotInput>),
    Bytes(Vec<u8>),
    LargeSnapshot {
        snap: crate::storage::large_file::LargeFileSearchSnapshot,
        omit_last_eol: bool,
    },
}

impl TsTextSource {
    fn of(buffer: LiveBuffer<'_>) -> Self {
        let count = buffer.line_count();
        if crate::storage::large_file::is_active(buffer) {
            crate::storage::memline::ml_flush_live(&mut buffer.to_mut(), false);
            if count > 0
                && let Some(snap) =
                    crate::storage::large_file::search_snapshot(buffer.as_ptr(), 1, count)
            {
                let omit_last_eol = !line_has_eol(
                    count,
                    count,
                    buffer.read(buf::BINARY),
                    buffer.read(buf::FIXEOL),
                    buffer.read(buf::EOL),
                    buffer.read(buf::NOEOL_LINE),
                );
                return Self::LargeSnapshot {
                    snap,
                    omit_last_eol,
                };
            }
        }
        BufferSnapshot::of(buffer).map_or_else(
            || Self::Bytes(copy_buffer_text(buffer)),
            |snapshot| Self::Snapshot(Box::new(SnapshotInput::new(Arc::new(snapshot)))),
        )
    }

    /// Reads a large file, for which the main thread did not wait. False if that is not possible.
    fn load(&mut self) -> bool {
        if let Self::LargeSnapshot {
            snap,
            omit_last_eol,
        } = self
        {
            let Some(text) = snap.materialize_ts_bytes(*omit_last_eol) else {
                return false;
            };
            *self = Self::Bytes(text);
        }
        true
    }

    /// The text from a place on, empty behind the end.
    fn read(&mut self, byte_index: u32, position: Point) -> &[u8] {
        match self {
            Self::Snapshot(text) => text.read(position),
            Self::Bytes(text) => text.get(byte_index as usize..).unwrap_or_default(),
            Self::LargeSnapshot { .. } => &[],
        }
    }
}

/// A parse with all that a worker needs for it. It is in a worker, or it halted and waits in `IN_FLIGHT`.
struct TsParse {
    job_id: u64,
    bufnr: i32,
    parser: OwnedTsParser,
    old_tree: OwnedTsTree,
    text: TsTextSource,
    parsed: ParsedText,
    bytes: bool,
    lane: Lane,
    cancel: CancelToken,
    waker: Option<Arc<LuvAsyncWaker>>,
    budget: Duration,
    /// How much of `budget` is used.
    elapsed: Duration,
}

struct TsAsyncResult {
    /// How long the parse took since it was started or resumed.
    elapsed: Duration,
    /// The parse, if its budget was used up before it was done.
    halted: Option<Box<TsParse>>,
    tree: OwnedTsTree,
    changed: Vec<Range>,
    /// The buffer and the ranges of the tree, if it has other syntax than the old tree.
    other_syntax: Option<(i32, Vec<Range>)>,
    bytes: bool,
    fresh_gc_step_kib: Option<i32>,
    /// What came of `ts_parse_regions_start`, which has no `tree`.
    regions: Option<RegionsParsed>,
    /// What came of `ts_match_injections_start`, which has no `tree` either.
    injections: Option<InjOutcome>,
}

/// Trees and the ranges they were parsed in.
type RegionTrees = Vec<(Vec<Range>, OwnedTsTree)>;

/// Regions of one language whose text is parsed from the start.
struct RegionsParsed {
    bufnr: i32,
    parsed: ParsedText,
    language: TsLanguageRef,
    trees: RegionTrees,
}

impl TsAsyncResult {
    fn without_tree(elapsed: Duration, halted: Option<Box<TsParse>>) -> Self {
        Self {
            elapsed,
            halted,
            tree: OwnedTsTree::empty(),
            changed: Vec::new(),
            other_syntax: None,
            bytes: false,
            fresh_gc_step_kib: None,
            regions: None,
            injections: None,
        }
    }

    fn failed() -> Self {
        Self::without_tree(Duration::ZERO, None)
    }
}

/// A job that was started and whose tree was not taken yet.
struct InFlight {
    cancel: CancelToken,
    /// The parse while it is halted.
    halted: Option<Box<TsParse>>,
}

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
static READY_RESULTS: OnceLock<Mutex<HashMap<u64, TsAsyncResult>>> = OnceLock::new();
/// Signalled for each new entry of `READY_RESULTS`.
static RESULT_CAME: Condvar = Condvar::new();

thread_local! {
    static IN_FLIGHT: RefCell<HashMap<u64, InFlight>> = RefCell::new(HashMap::new());
}

fn ready_map() -> &'static Mutex<HashMap<u64, TsAsyncResult>> {
    READY_RESULTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `TSInput::read` of a parse in a worker.
unsafe extern "C" fn read_text(
    payload: *mut c_void,
    byte_index: u32,
    position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    // SAFETY: `payload` is the `TsTextSource` that `run_slice` lends to one parse and does not use meanwhile, and
    // `bytes_read` is the parser's own.
    let (source, length) = unsafe { (&mut *payload.cast::<TsTextSource>(), &mut *bytes_read) };
    let text = source.read(byte_index, position);
    *length = u32::try_from(text.len()).unwrap_or(u32::MAX);
    text.as_ptr()
}

/// When a parse has to stop.
struct ParseLimit<'a> {
    cancel: &'a CancelToken,
    started: Instant,
    limit: Duration,
}

impl ParseLimit<'_> {
    fn is_reached(&self) -> bool {
        self.cancel.is_cancelled() || self.started.elapsed() > self.limit
    }
}

unsafe extern "C" fn async_progress_cb(state: *mut ParseState) -> bool {
    // SAFETY: `state.payload` is the raw pointer to the `ParseLimit` of the parse, alive during it.
    unsafe {
        let limit = &*((*state).payload as *const ParseLimit<'_>);
        limit.is_reached()
    }
}

/// How a slice of a parse ended.
enum Slice {
    /// The slice is used up, but not the budget.
    GoOn(Box<TsParse>),
    End(Box<TsAsyncResult>),
}

/// Parses in a worker until the end or until the budget is used up. Then the result is in `READY_RESULTS`.
fn submit(parse: Box<TsParse>) {
    let (job_id, cancel, waker) = (parse.job_id, parse.cancel.clone(), parse.waker.clone());
    pool().submit(
        parse.lane,
        &cancel.clone(),
        move |_| run_slice(parse),
        move |ended| match ended {
            Ok(Slice::GoOn(parse)) => submit(parse),
            Ok(Slice::End(result)) => store_and_wake(job_id, &cancel, waker.as_deref(), *result),
            Err(_) => store_and_wake(job_id, &cancel, waker.as_deref(), TsAsyncResult::failed()),
        },
    );
}

fn run_slice(mut parse: Box<TsParse>) -> Slice {
    if !parse.text.load() {
        return Slice::End(Box::new(TsAsyncResult::failed()));
    }
    let left = parse.budget.saturating_sub(parse.elapsed);
    let limit = ParseLimit {
        cancel: &parse.cancel,
        started: Instant::now(),
        limit: match parse.lane {
            Lane::Interactive => left,
            Lane::Background => left.min(BACKGROUND_SLICE),
        },
    };
    let new_tree = parse_text(
        &parse.parser,
        parse.old_tree.as_tree(),
        &mut parse.text,
        &limit,
    )
    .describing(Some(parse.parsed));
    let took = limit.started.elapsed();
    let is_stopped = took > limit.limit;
    parse.elapsed += took;
    let elapsed = parse.elapsed;

    let Some(tree_ref) = new_tree.as_tree() else {
        return if !is_stopped {
            Slice::End(Box::new(TsAsyncResult::without_tree(elapsed, None)))
        } else if elapsed > parse.budget {
            Slice::End(Box::new(TsAsyncResult::without_tree(elapsed, Some(parse))))
        } else {
            Slice::GoOn(parse)
        };
    };
    let was_fresh = parse.old_tree.is_null();
    let changed = match parse.old_tree.as_tree() {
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
        && parse.old_tree.descendant_count() == new_tree.descendant_count();
    Slice::End(Box::new(TsAsyncResult {
        elapsed,
        halted: None,
        tree: new_tree,
        changed,
        other_syntax: (!is_same).then(|| (parse.bufnr, parse.parser.included_ranges().to_vec())),
        bytes: parse.bytes,
        fresh_gc_step_kib,
        regions: None,
        injections: None,
    }))
}

/// Parses `text` until the end or until `limit`.
fn parse_text(
    parser: &TsParser,
    old_tree: Option<&TsTree>,
    text: &mut TsTextSource,
    limit: &ParseLimit<'_>,
) -> OwnedTsTree {
    let input = Input {
        payload: ptr::from_mut(text).cast(),
        read: read_text,
        encoding: 0,
        decode: None,
    };
    let options = ParseOptions {
        payload: ptr::from_ref(limit).cast_mut().cast(),
        progress: async_progress_cb,
    };
    // SAFETY: `read_text` gets `text` and `async_progress_cb` gets `limit`, and both stay for the call. What
    // `read_text` returns is in `text`, which nothing changes before the next read.
    OwnedTsTree::from_option(unsafe {
        ts_parser_parse_with_options(parser, old_tree, input, options)
    })
}

/// Regions that one job parses, of so many bytes and so many trees.
const JOB_BYTES: u32 = 64 * 1024;
const JOB_REGIONS: usize = 64;

/// The jobs of one `ts_parse_regions_start`.
struct RegionJobs {
    job_id: u64,
    bufnr: i32,
    parsed: ParsedText,
    language: TsLanguageRef,
    waker: Option<Arc<LuvAsyncWaker>>,
    started: Instant,
    /// How many are not done, and the trees of those that are.
    ended: Mutex<(usize, RegionTrees)>,
}

impl RegionJobs {
    /// Parses `regions`. A region whose parse is not done within `budget` has no tree then.
    fn parse(
        &self,
        regions: Vec<Vec<Range>>,
        snapshot: Arc<BufferSnapshot>,
        cancel: &CancelToken,
        budget: Duration,
    ) -> RegionTrees {
        let Some(parser) = TsParser::new_with_language(self.language) else {
            return Vec::new();
        };
        let mut text = TsTextSource::Snapshot(Box::new(SnapshotInput::new(snapshot)));
        let limit = ParseLimit {
            cancel,
            started: Instant::now(),
            limit: budget,
        };
        let mut trees = Vec::with_capacity(regions.len());
        for ranges in regions {
            if limit.is_reached() || !parser.set_included_ranges(&ranges) {
                break;
            }
            let tree = parse_text(&parser, None, &mut text, &limit).describing(Some(self.parsed));
            if tree.is_null() {
                break;
            }
            trees.push((ranges, tree));
        }
        trees
    }

    fn end(&self, cancel: &CancelToken, trees: RegionTrees) {
        let trees = {
            let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
            ended.0 -= 1;
            ended.1.extend(trees);
            if ended.0 > 0 {
                return;
            }
            core::mem::take(&mut ended.1)
        };
        let mut result = TsAsyncResult::without_tree(self.started.elapsed(), None);
        result.regions = Some(RegionsParsed {
            bufnr: self.bufnr,
            parsed: self.parsed,
            language: self.language,
            trees,
        });
        store_and_wake(self.job_id, cancel, self.waker.as_deref(), result);
    }
}

/// `vim.rvim.ts_match_injections_start(buf, tstree, tsquery, plan, first, end, has_parent, async_handle, is_ahead)
/// -> job_id?`: `ts_match_injections()` in a worker. `ts_parse_async_take()` has the matches in the place of the
/// tree, `nil` if Lua has to look.
extern "C-unwind" fn ts_match_injections_start(lua: LuaStack) -> i32 {
    let bufnr = lua.to_integer(1) as i32;
    let Some(buffer) = LiveBuffer::from_raw(crate::api::helpers::find_buffer(bufnr)) else {
        return 0;
    };
    let Some(scan) = InjectionScan::from_lua(lua, buffer) else {
        return 0;
    };
    let waker = (lua.type_at(8) == LUA_TUSERDATA).then(|| crate::lua::luv::async_waker(lua, 8));
    let lane = if lua.to_bool(9) {
        Lane::Background
    } else {
        lane_of(buffer)
    };
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = CancelToken::new();
    IN_FLIGHT.with_borrow_mut(|m| {
        let job = InFlight {
            cancel: cancel.clone(),
            halted: None,
        };
        m.insert(job_id, job);
    });
    let (token, started) = (cancel.clone(), Instant::now());
    pool().submit(
        lane,
        &cancel,
        move |cancel| scan.run(cancel),
        move |found| {
            let mut result = TsAsyncResult::without_tree(started.elapsed(), None);
            result.injections = Some(found.unwrap_or(InjOutcome::Nil));
            store_and_wake(job_id, &token, waker.as_ref(), result);
        },
    );
    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.ts_parse_regions_start(parser, bufnr, regions, async_handle, budget_ns, is_ahead) -> job_id?`: parses
/// regions of the language of `parser` side by side. `ts_parse_async_take()` puts their trees where
/// `parser:parse()` finds them. `nil` if all are there.
extern "C-unwind" fn ts_parse_regions_start(lua: LuaStack) -> i32 {
    let bufnr = lua.to_integer(2) as i32;
    let language = with_parser(lua, 1, TsParser::language);
    let buffer = LiveBuffer::from_raw(crate::api::helpers::find_buffer(bufnr));
    let Some((language, buffer)) = language.zip(buffer) else {
        return 0;
    };
    let parsed = ParsedText::now(buffer);
    let mut jobs: Vec<Vec<Vec<Range>>> = Vec::new();
    let mut job_bytes = 0;
    for region in 1.. {
        lua.raw_geti(3, region);
        if lua.type_at(-1) == LUA_TNIL {
            lua.pop(1);
            break;
        }
        let mut ranges = Vec::new();
        for range in 1.. {
            lua.raw_geti(-1, range);
            if lua.type_at(-1) == LUA_TNIL {
                lua.pop(1);
                break;
            }
            ranges.push(range_from_lua(lua));
            lua.pop(1);
        }
        lua.pop(1);
        if !regions::is_kept(parsed, &ranges) || regions::is_known(bufnr, parsed, language, &ranges)
        {
            continue;
        }
        let bytes = |r: &Range| r.end_byte.saturating_sub(r.start_byte);
        job_bytes += ranges.iter().map(bytes).sum::<u32>();
        match jobs.last_mut() {
            Some(job) if job_bytes <= JOB_BYTES && job.len() < JOB_REGIONS => job.push(ranges),
            _ => {
                job_bytes = ranges.iter().map(bytes).sum();
                jobs.push(vec![ranges]);
            }
        }
    }
    let snapshot = (!jobs.is_empty())
        .then(|| BufferSnapshot::of(buffer))
        .flatten();
    let Some(snapshot) = snapshot.map(Arc::new) else {
        return 0;
    };
    let budget = budget_at(lua, 5);
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = CancelToken::new();
    let is_ahead = lua.to_bool(6);
    let lane = if is_ahead {
        Lane::Background
    } else {
        lane_of(buffer)
    };
    let all = Arc::new(RegionJobs {
        job_id,
        bufnr,
        parsed,
        language,
        waker: (lua.type_at(4) == LUA_TUSERDATA)
            .then(|| Arc::new(crate::lua::luv::async_waker(lua, 4))),
        started: Instant::now(),
        ended: Mutex::new((jobs.len(), Vec::new())),
    });
    IN_FLIGHT.with_borrow_mut(|m| {
        let job = InFlight {
            cancel: cancel.clone(),
            halted: None,
        };
        m.insert(job_id, job);
    });
    for regions in jobs {
        let (snapshot, worker, ended) = (Arc::clone(&snapshot), Arc::clone(&all), Arc::clone(&all));
        let token = cancel.clone();
        pool().submit(
            lane,
            &cancel,
            move |cancel| worker.parse(regions, snapshot, cancel, budget),
            move |trees| ended.end(&token, trees.unwrap_or_default()),
        );
    }
    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.ts_regions_forget(bufnr)`: the buffer has no parser any more.
extern "C-unwind" fn ts_regions_forget(lua: LuaStack) -> i32 {
    regions::forget_trees(lua.to_integer(1) as i32);
    0
}

/// The user waits for a buffer that is on the screen.
fn lane_of(buffer: LiveBuffer<'_>) -> Lane {
    if buffer.read(buf::WINDOWS) > 0 {
        Lane::Interactive
    } else {
        Lane::Background
    }
}

fn store_and_wake(
    job_id: u64,
    cancel: &CancelToken,
    waker: Option<&LuvAsyncWaker>,
    result: TsAsyncResult,
) {
    if let Ok(mut map) = ready_map().lock() {
        if cancel.is_cancelled() {
            return;
        }
        map.insert(job_id, result);
        RESULT_CAME.notify_all();
    }
    if let Some(waker) = waker {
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
fn copy_buffer_text(live_buf: LiveBuffer<'_>) -> Vec<u8> {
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
    let waker =
        (lua.type_at(5) == LUA_TUSERDATA).then(|| Arc::new(crate::lua::luv::async_waker(lua, 5)));
    let parser = with_parser(lua, 1, |p| {
        let parser = OwnedTsParser::new_with_language(p.language()?)?;
        let ranges = p.included_ranges();
        if !ranges.is_empty() {
            let _ = parser.set_included_ranges(ranges);
        }
        Some(parser)
    });
    let live_buf = LiveBuffer::from_raw(crate::api::helpers::find_buffer(bufnr));
    let Some((parser, live_buf)) = parser.zip(live_buf) else {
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
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let cancel = CancelToken::new();
    IN_FLIGHT.with_borrow_mut(|m| {
        let job = InFlight {
            cancel: cancel.clone(),
            halted: None,
        };
        m.insert(job_id, job);
    });
    submit(Box::new(TsParse {
        job_id,
        bufnr,
        parser,
        old_tree: old_tree.unwrap_or_else(OwnedTsTree::empty),
        text: TsTextSource::of(live_buf),
        parsed,
        bytes,
        lane: lane_of(live_buf),
        cancel,
        waker,
        budget: budget_at(lua, 6),
        elapsed: Duration::ZERO,
    }));

    lua.push_integer(job_id as isize);
    1
}

/// `vim.rvim.ts_tree_describes(old_tree?, bufnr) -> boolean`: whether the edits of the tree told each change
/// of the text since its parse. Without a tree: whether no change is told now.
extern "C-unwind" fn ts_tree_describes(lua: LuaStack) -> i32 {
    let buffer = crate::api::helpers::find_buffer(lua.to_integer(2) as i32);
    let is_told = LiveBuffer::from_raw(buffer).is_some_and(|buffer| {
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
    let bytes = LiveBuffer::from_raw(buffer)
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
    let halted = IN_FLIGHT.with_borrow_mut(|m| m.get_mut(&job_id)?.halted.take());
    if let Some(mut parse) = halted {
        parse.budget = budget_at(lua, 2);
        parse.elapsed = Duration::ZERO;
        submit(parse);
    }
    0
}

/// The nodes of a large tree take a while to free.
fn drop_in_worker(garbage: impl Send + 'static) {
    pool().submit(
        Lane::Background,
        &CancelToken::new(),
        move |_| drop(garbage),
        drop,
    );
}

/// `vim.rvim.ts_parse_async_cancel(job_id)`
extern "C-unwind" fn ts_parse_async_cancel(lua: LuaStack) -> i32 {
    if lua.type_at(1) == LUA_TNIL {
        return 0;
    }
    let job_id = lua.to_integer(1) as u64;
    if let Some(job) = IN_FLIGHT.with_borrow_mut(|m| m.remove(&job_id)) {
        job.cancel.cancel();
        // It has the nodes of all that was parsed.
        if let Some(parse) = job.halted {
            drop_in_worker(parse);
        }
    }
    let ended = ready_map()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&job_id));
    if let Some(result) = ended {
        drop_in_worker(result);
    }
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
    if let Some(parse) = res.halted {
        IN_FLIGHT.with_borrow_mut(|m| {
            if let Some(job) = m.get_mut(&job_id) {
                job.halted = Some(parse);
            }
        });
        lua.push_integer(2);
        lua.push_nil();
        lua.push_nil();
        lua.push_number(res.elapsed.as_nanos() as f64);
        return 4;
    }
    IN_FLIGHT.with_borrow_mut(|m| {
        m.remove(&job_id);
    });
    if let Some(parsed) = res.regions {
        let buffer = LiveBuffer::from_raw(crate::api::helpers::find_buffer(parsed.bufnr));
        if buffer.is_some_and(|buffer| ParsedText::now(buffer) == parsed.parsed) {
            for (ranges, tree) in parsed.trees {
                regions::keep_tree(parsed.bufnr, parsed.parsed, parsed.language, &ranges, tree);
            }
        }
        lua.push_integer(1);
        lua.push_nil();
        lua.push_nil();
        lua.push_number(res.elapsed.as_nanos() as f64);
        return 4;
    }
    if let Some(found) = res.injections {
        lua.push_integer(1);
        match found {
            InjOutcome::Matches(found) => push_injections(lua, found.unwrap_or_default()),
            InjOutcome::False | InjOutcome::Nil => lua.push_nil(),
        }
        lua.push_nil();
        lua.push_number(res.elapsed.as_nanos() as f64);
        return 4;
    }
    if res.tree.is_null() {
        lua.push_integer(-1);
        return 1;
    }

    let TsAsyncResult {
        elapsed,
        halted: _,
        tree,
        changed,
        other_syntax,
        bytes,
        fresh_gc_step_kib,
        regions: _,
        injections: _,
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
        (c"ts_parse_regions_start", ts_parse_regions_start),
        (c"ts_match_injections_start", ts_match_injections_start),
        (c"ts_regions_forget", ts_regions_forget),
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

        let failed = TsAsyncResult::failed();
        assert!(failed.tree.is_null());
        assert!(failed.changed.is_empty());
        assert_eq!(failed.fresh_gc_step_kib, None);
    }

    #[test]
    fn translate_embedded_newlines_replaces_only_lf() {
        let mut buf = *b"ab\ncd\n\0ef";
        translate_embedded_newlines_to_nul(&mut buf);
        assert_eq!(&buf, b"ab\0cd\0\0ef");
    }
}
