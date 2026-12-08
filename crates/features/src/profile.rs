//! Profiling arithmetic preserves Native wraparound and signed-duration conventions.
type Clock = unsafe extern "C" fn() -> u64;
type SafeClock = extern "C" fn() -> u64;
pub extern "C" fn reovim_profile_start(clock: SafeClock) -> u64 {
    clock()
}
pub extern "C" fn reovim_profile_end(time: u64, clock: SafeClock) -> u64 {
    clock().wrapping_sub(time)
}
#[inline]
fn deadline_after_ms(now: u64, milliseconds: i64) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    debug_assert!(milliseconds < i64::MAX / 1_000_000);
    now.wrapping_add((milliseconds as u64).wrapping_mul(1_000_000))
}
#[inline]
fn is_past_deadline(now: u64, deadline: u64) -> bool {
    deadline != 0 && reovim_profile_cmp(now, deadline) < 0
}
/// Computes elapsed nanoseconds since `start`, excluding `wait_end - wait_start` wait time.
#[inline]
const fn net_elapsed_ns(now: u64, start: u64, wait_end: u64, wait_start: u64) -> u64 {
    now.wrapping_sub(start)
        .wrapping_sub(wait_end.wrapping_sub(wait_start))
}
pub(crate) fn profile_setlimit_safe(milliseconds: i64, clock: SafeClock) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    deadline_after_ms(clock(), milliseconds)
}
pub(crate) fn profile_passed_limit_safe(time: u64, clock: SafeClock) -> bool {
    time != 0 && is_past_deadline(clock(), time)
}
pub unsafe extern "C" fn reovim_profile_setlimit(
    milliseconds: i64,
    clock: unsafe extern "C" fn() -> u64,
) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    // SAFETY: Caller provides a valid monotonic clock callback.
    let now = unsafe { clock() };
    deadline_after_ms(now, milliseconds)
}
/// # Safety
/// `clock` must be a valid monotonic clock callback.
pub unsafe extern "C" fn reovim_profile_passed_limit(
    time: u64,
    clock: unsafe extern "C" fn() -> u64,
) -> bool {
    if time == 0 {
        return false;
    }
    // SAFETY: Caller provides a valid monotonic clock callback.
    let now = unsafe { clock() };
    is_past_deadline(now, time)
}
pub extern "C" fn reovim_profile_zero() -> u64 {
    0
}
pub extern "C" fn reovim_profile_divide(time: u64, count: i32) -> u64 {
    if count <= 0 {
        0
    } else {
        (time as f64 / count as f64).round() as u64
    }
}
pub extern "C" fn reovim_profile_add(left: u64, right: u64) -> u64 {
    left.wrapping_add(right)
}
pub extern "C" fn reovim_profile_sub(left: u64, right: u64) -> u64 {
    left.wrapping_sub(right)
}
pub extern "C" fn reovim_profile_self(own: u64, total: u64, children: u64) -> u64 {
    if total <= children {
        own
    } else {
        own.wrapping_add(total).wrapping_sub(children)
    }
}
pub extern "C" fn reovim_profile_equal(left: u64, right: u64) -> bool {
    left == right
}
pub extern "C" fn reovim_profile_signed(time: u64) -> i64 {
    if time <= i64::MAX as u64 {
        time as i64
    } else {
        -((u64::MAX - time) as i64)
    }
}
pub extern "C" fn reovim_profile_cmp(left: u64, right: u64) -> i32 {
    if left == right {
        0
    } else if reovim_profile_signed(right.wrapping_sub(left)) < 0 {
        -1
    } else {
        1
    }
}
/// Formats a profiling nanosecond duration into `out` as `%10.6f` with trailing NUL,
/// returning the number of non-NUL bytes written.
pub(crate) fn format_profile_time(time: u64, out: &mut [u8]) -> usize {
    use core::fmt::Write;
    if out.is_empty() {
        return 0;
    }
    struct SliceWriter<'a> {
        buf: &'a mut [u8],
        pos: usize,
    }
    impl Write for SliceWriter<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let max = self.buf.len() - 1;
            let avail = max.saturating_sub(self.pos);
            let take = avail.min(s.len());
            self.buf[self.pos..self.pos + take].copy_from_slice(&s.as_bytes()[..take]);
            self.pos += take;
            Ok(())
        }
    }
    let mut writer = SliceWriter { buf: out, pos: 0 };
    let seconds = reovim_profile_signed(time) as f64 / 1_000_000_000.0;
    let _ = write!(writer, "{seconds:10.6}");
    let len = writer.pos;
    out[len] = 0;
    len
}

/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_msg(time: u64, buffer: *mut u8, size: usize) -> *const u8 {
    if !buffer.is_null() && size > 0 {
        // SAFETY: Caller passes a writable `buffer` of at least `size` bytes.
        let slice = unsafe { core::slice::from_raw_parts_mut(buffer, size) };
        format_profile_time(time, slice);
    }
    buffer
}

use crate::profile_retired::{
    func_tbl_get, get_current_funccal, hash_removed, profile_fname, profile_wait_time,
    reovim_profile_source_line, script_items, set_profile_fname, xcalloc, xfree,
};
use crate::value::expr_types::{Call, Function};
use core::{ffi::c_void, mem::size_of};
use reovim_base::uv_native::os::uv_hrtime;
/// Pure Safe Rust helper: maps a 1-based source line to a 0-based function line index,
/// backing up across null continuation slots.
#[inline]
pub(crate) fn resolve_func_line_index(line_ptrs: &[*mut u8], line: i32) -> Option<i32> {
    if line < 1 || (line as usize) > line_ptrs.len() {
        return None;
    }
    let mut idx = (line - 1) as usize;
    while idx > 0 && line_ptrs[idx].is_null() {
        idx -= 1;
    }
    Some(idx as i32)
}

/// Safe Rust profiling facade over a live Neovim `Function` record (0 `unsafe` in all methods).
struct FunctionProfile<'a>(&'a mut Function);

impl<'a> FunctionProfile<'a> {
    /// Initializes scalar profiling fields on first activation and enables profiling.
    fn activate(&mut self) {
        if self.0.profile_initialized == 0 {
            self.0.time_count = 0;
            self.0.time_self = 0;
            self.0.time_total = 0;
            self.0.line_index = -1;
            self.0.profile_initialized = 1;
        }
        self.0.profiling = 1;
    }

    /// Starts profiling `line` (1-based) using the function's line pointer slice.
    fn start_line(&mut self, line_ptrs: &[*mut u8], line: i32, now: u64, wait: u64) {
        if self.0.profiling == 0 {
            return;
        }
        if let Some(idx) = resolve_func_line_index(line_ptrs, line) {
            self.0.line_index = idx;
            self.0.line_executed = 0;
            self.0.line_start = now;
            self.0.line_children = 0;
            self.0.line_wait = wait;
        }
    }

    #[inline]
    fn mark_line_exec(&mut self) {
        if self.0.profiling != 0 && self.0.line_index >= 0 {
            self.0.line_executed = 1;
        }
    }

    fn end_line(
        &mut self,
        counts: &mut [i32],
        totals: &mut [u64],
        selves: &mut [u64],
        now: u64,
        wait: u64,
    ) {
        if self.0.profiling == 0 || self.0.line_index < 0 {
            return;
        }
        let index = self.0.line_index as usize;
        if self.0.line_executed != 0 {
            let elapsed = net_elapsed_ns(now, self.0.line_start, wait, self.0.line_wait);
            self.0.line_start = elapsed;
            if index < counts.len() && index < totals.len() && index < selves.len() {
                counts[index] = counts[index].wrapping_add(1);
                totals[index] = totals[index].wrapping_add(elapsed);
                selves[index] = reovim_profile_self(selves[index], elapsed, self.0.line_children);
            }
        }
        self.0.line_index = -1;
    }

    #[inline]
    fn record_child_elapsed(&mut self, elapsed: u64) {
        self.0.time_children = self.0.time_children.wrapping_add(elapsed);
        self.0.line_children = self.0.line_children.wrapping_add(elapsed);
    }

    fn reset(&mut self, counts: &mut [i32], totals: &mut [u64], selves: &mut [u64]) {
        if self.0.profile_initialized == 0 {
            return;
        }
        self.0.profiling = 0;
        self.0.time_count = 0;
        self.0.time_total = 0;
        self.0.time_self = 0;
        self.0.time_children = 0;
        counts.fill(0);
        totals.fill(0);
        selves.fill(0);
        self.0.line_start = 0;
        self.0.line_children = 0;
        self.0.line_wait = 0;
        self.0.line_index = -1;
        self.0.line_executed = 0;
    }
}

/// # Safety
/// Function and Native allocator share the audited user-function layout.
pub unsafe extern "C" fn reovim_profile_function_init(function: *mut Function) {
    if function.is_null() {
        return;
    }
    // SAFETY: `function` is a non-null live `Function` on the editor main thread;
    // `xcalloc` allocates zeroed line-metric buffers owned by `Function`.
    let fp = unsafe {
        let fp = &mut *function;
        if fp.profile_initialized == 0 {
            let length = fp.lines.len.max(1) as usize;
            if fp.line_count.is_null() {
                fp.line_count = xcalloc(length, size_of::<i32>()).cast();
            }
            if fp.line_total.is_null() {
                fp.line_total = xcalloc(length, size_of::<u64>()).cast();
            }
            if fp.line_self.is_null() {
                fp.line_self = xcalloc(length, size_of::<u64>()).cast();
            }
        }
        fp
    };
    FunctionProfile(fp).activate();
}
/// # Safety
/// Callback state borrows a valid Native function frame on the editor thread.
pub unsafe extern "C" fn reovim_profile_function_line_start(cookie: *mut c_void) {
    if cookie.is_null() {
        return;
    }
    // SAFETY: `cookie` points to a live `Call` with a valid `Function` on the editor thread.
    let (fp, ptrs) = unsafe {
        let call = &*cookie.cast::<Call>();
        if call.function.is_null() {
            return;
        }
        let fp = &mut *call.function;
        let len = fp.lines.len.max(0) as usize;
        let ptrs = if len == 0 || fp.lines.data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(fp.lines.data.cast::<*mut u8>(), len)
        };
        (fp, ptrs)
    };
    // Native reads SOURCING_LNUM only after its profiling guard.
    if fp.profiling != 0 {
        let line = reovim_profile_source_line();
        FunctionProfile(fp).start_line(ptrs, line, uv_hrtime(), profile_wait_time());
    }
}
/// # Safety
/// Cookie points to the Native function frame whose line is executing.
pub unsafe extern "C" fn reovim_profile_function_line_exec(cookie: *mut c_void) {
    if cookie.is_null() {
        return;
    }
    // SAFETY: `cookie` points to a live `Call` with a valid `Function`.
    let fp = unsafe {
        let call = &*cookie.cast::<Call>();
        if call.function.is_null() {
            return;
        }
        &mut *call.function
    };
    FunctionProfile(fp).mark_line_exec();
}
/// # Safety
/// Profiling arrays cover the current nonnegative line index.
pub unsafe extern "C" fn reovim_profile_function_line_end(cookie: *mut c_void) {
    if cookie.is_null() {
        return;
    }
    // SAFETY: `cookie` points to a live `Call` with a valid `Function` and line arrays.
    let (fp, counts, totals, selves) = unsafe {
        let call = &*cookie.cast::<Call>();
        if call.function.is_null() {
            return;
        }
        let fp = &mut *call.function;
        let cap = fp.lines.len.max(1) as usize;
        let (counts, totals, selves) =
            if fp.line_count.is_null() || fp.line_total.is_null() || fp.line_self.is_null() {
                (&mut [][..], &mut [][..], &mut [][..])
            } else {
                (
                    core::slice::from_raw_parts_mut(fp.line_count, cap),
                    core::slice::from_raw_parts_mut(fp.line_total, cap),
                    core::slice::from_raw_parts_mut(fp.line_self, cap),
                )
            };
        (fp, counts, totals, selves)
    };
    if fp.profiling != 0 && fp.line_index >= 0 {
        FunctionProfile(fp).end_line(counts, totals, selves, uv_hrtime(), profile_wait_time());
    }
}
/// # Safety
/// The borrowed editor wait counter and clock remain valid for the call.
pub unsafe extern "C" fn reovim_profile_input_start(wait: *mut u64, clock: Clock) {
    if wait.is_null() {
        return;
    }
    // SAFETY: Caller passes a writable `wait` pointer and valid clock callback.
    unsafe {
        *wait = clock();
    }
}
/// # Safety
/// Wait counters represent the paired input-start call on the editor thread.
pub unsafe extern "C" fn reovim_profile_input_end(input: *mut u64, total: *mut u64, clock: Clock) {
    if input.is_null() || total.is_null() {
        return;
    }
    // SAFETY: Caller passes writable `input`/`total` pointers and valid clock callback.
    unsafe {
        *input = clock().wrapping_sub(*input);
        *total = (*total).wrapping_add(*input);
    }
}

use crate::garray::{self, GArray};
#[repr(C)]
struct Script {
    variables: *mut c_void,
    name: *mut u8,
    lua: bool,
    profiling: bool,
    force: bool,
    child: u64,
    nesting: i32,
    count: i32,
    total: u64,
    own: u64,
    start: u64,
    children: u64,
    lines: GArray,
    line_start: u64,
    line_children: u64,
    line_wait: u64,
    line_index: i32,
    line_executed: i32,
}
#[derive(Clone, Copy)]
#[repr(C)]
struct ScriptLine {
    count: i32,
    total: u64,
    own: u64,
}

impl ScriptLine {
    const ZERO: Self = Self {
        count: 0,
        total: 0,
        own: 0,
    };

    /// Records one completed line execution with `elapsed` total ns and `children` ns.
    #[inline]
    fn record_exec(&mut self, elapsed: u64, children: u64) {
        self.count = self.count.wrapping_add(1);
        self.total = self.total.wrapping_add(elapsed);
        self.own = reovim_profile_self(self.own, elapsed, children);
    }
}

/// Returns a mutable slice over initialized `ScriptLine` entries in a `GArray`.
fn script_lines_mut(lines: &mut GArray) -> &mut [ScriptLine] {
    if lines.len <= 0 || lines.data.is_null() {
        return &mut [];
    }
    // SAFETY: `lines` was initialized with `ScriptLine` itemsize and holds `len` entries.
    unsafe { core::slice::from_raw_parts_mut(lines.data.cast::<ScriptLine>(), lines.len as usize) }
}

/// Records `exec` into `lines[idx]` and updates `line_start` when `idx` is in bounds.
fn finish_script_line(
    lines: &mut [ScriptLine],
    idx: usize,
    exec: Option<(u64, u64)>,
    line_start: &mut u64,
) -> bool {
    let Some(pp) = lines.get_mut(idx) else {
        return false;
    };
    if let Some((elapsed, children)) = exec {
        pp.record_exec(elapsed, children);
        *line_start = elapsed;
    }
    true
}

impl Script {
    /// Initializes scalar profiling fields and resets `self.lines` to an empty `ScriptLine` array.
    #[inline]
    fn init_profiling(&mut self) {
        self.init_scalar_profiling();
        self.lines = GArray {
            data: core::ptr::null_mut(),
            maxlen: 0,
            len: 0,
            itemsize: size_of::<ScriptLine>() as i32,
            growsize: 100,
        };
    }

    /// Initializes scalar profiling fields (caller initializes `self.lines`).
    #[inline]
    fn init_scalar_profiling(&mut self) {
        self.count = 0;
        self.total = 0;
        self.own = 0;
        self.line_index = -1;
        self.profiling = true;
        self.nesting = 0;
    }

    /// Ensures `self.lines` holds at least `count` zero-initialized `ScriptLine` entries.
    fn ensure_lines(&mut self, count: i32) {
        if count <= self.lines.len {
            return;
        }
        let old_len = self.lines.len.max(0) as usize;
        // SAFETY: `self.lines` was initialized with `ScriptLine` itemsize.
        unsafe { garray::reovim_ga_grow(&mut self.lines, count - self.lines.len) };
        let target = count.min(self.lines.maxlen);
        if target > self.lines.len && !self.lines.data.is_null() {
            self.lines.len = target;
            script_lines_mut(&mut self.lines)[old_len..].fill(ScriptLine::ZERO);
        }
    }

    /// Records entry into a nested call from this script.
    #[inline]
    fn save_nesting(&mut self, now: u64) {
        if self.profiling {
            let before = self.nesting;
            self.nesting = before.wrapping_add(1);
            if before == 0 {
                self.child = now;
            }
        }
    }

    /// Records return from a nested call back into this script.
    #[inline]
    fn restore_nesting(&mut self, now: u64, wait_delta: u64) {
        if self.profiling {
            self.nesting = self.nesting.wrapping_sub(1);
            if self.nesting == 0 {
                let elapsed = net_elapsed_ns(now, self.child, wait_delta, 0);
                self.child = elapsed;
                self.children = self.children.wrapping_add(elapsed);
                self.line_children = self.line_children.wrapping_add(elapsed);
            }
        }
    }

    /// Starts timing for 1-based `line` (after `self.lines` has been grown by the boundary).
    #[inline]
    fn begin_line_timing(&mut self, line: i32, now: u64, wait: u64) {
        self.line_index = line - 1;
        self.line_executed = 0;
        self.line_start = now;
        self.line_children = 0;
        self.line_wait = wait;
    }

    #[inline]
    fn mark_line_exec(&mut self) {
        if self.profiling && self.line_index >= 0 {
            self.line_executed = 1;
        }
    }

    #[inline]
    fn compute_line_exec(&self, now: u64, wait: u64) -> Option<(u64, u64)> {
        (self.line_executed != 0).then(|| {
            (
                net_elapsed_ns(now, self.line_start, wait, self.line_wait),
                self.line_children,
            )
        })
    }

    /// Ends profiling the active line and accumulates its execution metrics into `lines`.
    fn end_line(&mut self, lines: &mut [ScriptLine], now: u64, wait: u64) {
        if !self.profiling || self.line_index < 0 {
            return;
        }
        let exec = self.compute_line_exec(now, wait);
        if finish_script_line(lines, self.line_index as usize, exec, &mut self.line_start) {
            self.line_index = -1;
        }
    }

    /// Ends profiling the active line using `self.lines`.
    fn end_active_line(&mut self, now: u64, wait: u64) {
        if !self.profiling || self.line_index < 0 {
            return;
        }
        let exec = self.compute_line_exec(now, wait);
        if finish_script_line(
            script_lines_mut(&mut self.lines),
            self.line_index as usize,
            exec,
            &mut self.line_start,
        ) {
            self.line_index = -1;
        }
    }

    /// Resets all scalar profiling counters on this script entry (caller clears `self.lines`).
    #[inline]
    fn reset_counters(&mut self) {
        self.profiling = false;
        self.force = false;
        self.child = 0;
        self.nesting = 0;
        self.count = 0;
        self.total = 0;
        self.own = 0;
        self.start = 0;
        self.children = 0;
        self.line_start = 0;
        self.line_children = 0;
        self.line_wait = 0;
        self.line_index = -1;
        self.line_executed = 0;
    }
}
fn current_script_mut<'a>() -> Option<&'a mut Script> {
    // SAFETY: `current_sctx` and `script_items` are live editor-thread globals;
    // any non-null entry in `script_items` points to an initialized `Script`.
    unsafe {
        let id = (*crate::startup::globals_retired::current_sctx
            .get()
            .cast_const()
            .cast::<crate::value::abi_types::ScriptContext>())
        .id;
        let items = &*script_items.get();
        if id <= 0 || id > items.len || items.data.is_null() {
            return None;
        }
        let slice =
            core::slice::from_raw_parts(items.data.cast::<*mut Script>(), items.len as usize);
        let ptr = slice[id as usize - 1];
        (!ptr.is_null()).then(|| &mut *ptr)
    }
}
/// # Safety
/// Script points to the Native scriptitem_T with a valid grow-array host.
pub(crate) fn reovim_profile_script_init(item: *mut c_void) {
    if item.is_null() {
        return;
    }
    // SAFETY: `item` is a non-null mutable `Script` pointer on the editor thread.
    let si = unsafe { &mut *item.cast::<Script>() };
    si.init_profiling();
}

fn script_save_wait() -> u64 {
    if let Some(si) = current_script_mut() {
        let now = if si.profiling && si.nesting == 0 {
            uv_hrtime()
        } else {
            0
        };
        si.save_nesting(now);
    }
    profile_wait_time()
}

fn script_restore_wait(saved_wait: u64) {
    if let Some(si) = current_script_mut()
        && si.profiling
    {
        let now = if si.nesting == 1 { uv_hrtime() } else { 0 };
        let wait_delta = profile_wait_time().wrapping_sub(saved_wait);
        si.restore_nesting(now, wait_delta);
    }
}

/// # Safety
/// Current script storage and output timer are valid on the editor thread.
pub unsafe extern "C" fn reovim_profile_script_save(time: *mut u64) {
    let wait = script_save_wait();
    if time.is_null() {
        return;
    }
    // SAFETY: `time` is writable on the editor thread.
    unsafe {
        *time = wait;
    }
}
/// # Safety
/// Timer corresponds to script_save; script scope may have changed as in Native.
pub unsafe extern "C" fn reovim_profile_script_restore(time: *const u64) {
    if time.is_null() {
        return;
    }
    // SAFETY: `time` is readable on the editor thread.
    let saved = unsafe { *time };
    script_restore_wait(saved);
}
/// Begins line timing for the current profiled script line.
pub extern "C" fn reovim_profile_script_line_start() {
    let Some(si) = current_script_mut() else {
        return;
    };
    if !si.profiling {
        return;
    }
    let line = reovim_profile_source_line();
    if line >= 1 {
        si.ensure_lines(line);
        si.begin_line_timing(line, uv_hrtime(), profile_wait_time());
    }
}
/// Marks the current profiled script line as executed.
pub extern "C" fn reovim_profile_script_line_exec() {
    if let Some(si) = current_script_mut() {
        si.mark_line_exec();
    }
}
/// Ends line timing for the current profiled script line.
pub extern "C" fn reovim_profile_script_line_end() {
    let Some(si) = current_script_mut() else {
        return;
    };
    if !si.profiling || si.line_index < 0 {
        return;
    }
    si.end_active_line(uv_hrtime(), profile_wait_time());
}
/// Returns whether the currently executing script has forced profiling enabled.
pub extern "C" fn reovim_profile_script_force() -> bool {
    current_script_mut().is_some_and(|si| si.force)
}
/// # Safety
/// Timer points to writable storage; current-call callback returns the Native frame.
pub(crate) fn reovim_profile_child_enter(time: *mut u64) {
    let now = uv_hrtime();
    let wait = script_save_wait();
    // SAFETY: `time` is writable and current function call / `function` pointer are live.
    unsafe {
        let call = get_current_funccal();
        if !call.is_null() && !(*call).function.is_null() && (*(*call).function).profiling != 0 {
            (*call).profile_child = now;
        }
        if !time.is_null() {
            *time = wait;
        }
    }
}
/// # Safety
/// Timer is the paired child-enter timer on the Native editor thread.
pub(crate) fn reovim_profile_child_exit(time: *mut u64) {
    if time.is_null() {
        return;
    }
    let now = uv_hrtime();
    let wait_now = profile_wait_time();
    // SAFETY: `time` is readable and current function call / `function` pointer are live.
    let saved_wait = unsafe {
        let saved = *time;
        let call = get_current_funccal();
        if !call.is_null() && !(*call).function.is_null() && (*(*call).function).profiling != 0 {
            let fc = &mut *call;
            let elapsed = net_elapsed_ns(now, fc.profile_child, wait_now, saved);
            fc.profile_child = elapsed;
            FunctionProfile(&mut *fc.function).record_child_elapsed(elapsed);
        }
        saved
    };
    script_restore_wait(saved_wait);
}

pub mod startup;

pub use startup::reovim_startup_finish;
pub use startup::reovim_startup_finish as time_finish;
pub use startup::reovim_startup_message;
pub(crate) use startup::startup_message_internal;

/// Resets all script and function profiling counters and clears the profile output filename.
pub extern "C" fn reovim_profile_reset() {
    let fname = profile_fname();
    // SAFETY: Script and function tables and `profile_fname` are live editor-thread globals.
    unsafe {
        let items = &*script_items.get();
        if items.len > 0 && !items.data.is_null() {
            let scripts =
                core::slice::from_raw_parts(items.data.cast::<*mut Script>(), items.len as usize);
            for &si_ptr in scripts {
                if si_ptr.is_null() {
                    continue;
                }
                let si = &mut *si_ptr;
                if si.profiling {
                    si.reset_counters();
                    garray::reovim_ga_clear(&mut si.lines);
                }
            }
        }
        let table = func_tbl_get();
        if !table.is_null() && (*table).used > 0 && !(*table).array.is_null() {
            let removed = &raw const hash_removed;
            let slots = core::slice::from_raw_parts((*table).array, (*table).mask + 1);
            for slot in slots {
                if slot.is_live(removed) {
                    let fp = &mut *slot
                        .key
                        .sub(core::mem::offset_of!(Function, name))
                        .cast_mut()
                        .cast::<Function>();
                    let len = fp.lines.len.max(0) as usize;
                    let (counts, totals, selves) = if len == 0
                        || fp.line_count.is_null()
                        || fp.line_total.is_null()
                        || fp.line_self.is_null()
                    {
                        (&mut [][..], &mut [][..], &mut [][..])
                    } else {
                        (
                            core::slice::from_raw_parts_mut(fp.line_count, len),
                            core::slice::from_raw_parts_mut(fp.line_total, len),
                            core::slice::from_raw_parts_mut(fp.line_self, len),
                        )
                    };
                    FunctionProfile(fp).reset(counts, totals, selves);
                }
            }
        }
        xfree(fname.cast());
    }
    set_profile_fname(core::ptr::null_mut());
}
/// # Safety
/// Command-name table and mode use the Native profile completion storage.
pub unsafe extern "C" fn reovim_profile_completion_name(
    index: i32,
    mode: i32,
    names: *const *mut u8,
) -> *mut u8 {
    if mode != 0 || index < 0 || names.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller passes a valid `names` table indexed by non-negative `index` when `mode == 0`.
    unsafe { *names.add(index as usize) }
}
/// Parses `:profile <subcmd> <arg>` completion input into `(context_index, pattern_offset)`.
///
/// Context indices: `0` = profile subcommand, `1` = files, `2` = user function, `3` = nothing.
pub(crate) fn parse_profile_completion_context(arg: &[u8]) -> (usize, usize) {
    let end = arg
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(arg.len());
    if end == arg.len() {
        return (0, 0);
    }
    let word = &arg[..end];
    let mut next = end;
    while next < arg.len() && matches!(arg[next], b' ' | b'\t') {
        next += 1;
    }
    if word == b"start" || word == b"file" {
        (1, next)
    } else if word == b"func" {
        (2, next)
    } else {
        (3, 0)
    }
}

/// # Safety
/// Expansion offsets and enum values correspond to the Native expand_T layout.
pub unsafe extern "C" fn reovim_profile_completion_context(
    expansion: *mut c_void,
    arg: *const u8,
    mode: *mut i32,
    offsets: *const usize,
    contexts: *const i32,
) {
    if expansion.is_null()
        || arg.is_null()
        || mode.is_null()
        || offsets.is_null()
        || contexts.is_null()
    {
        return;
    }
    // SAFETY: Caller passes valid `expand_T`, NUL-terminated `arg`, writable `mode`, 2-element
    // `offsets` table, and 4-element `contexts` table.
    unsafe {
        let offsets = core::slice::from_raw_parts(offsets, 2);
        let contexts = core::slice::from_raw_parts(contexts, 4);
        let context = expansion.byte_add(offsets[0]).cast::<i32>();
        let pattern = expansion.byte_add(offsets[1]).cast::<*mut u8>();
        *mode = 0;
        let slice = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let (ctx_index, pat_offset) = parse_profile_completion_context(slice);
        *context = contexts[ctx_index];
        *pattern = arg.add(pat_offset).cast_mut();
    }
}

pub(crate) mod report;

crate::foundations::layout!(
    reovim_final_layout_57,
    Script {
        variables,
        name,
        lua,
        profiling,
        force,
        child,
        nesting,
        count,
        total,
        own,
        start,
        children,
        lines,
        line_start,
        line_children,
        line_wait,
        line_index,
        line_executed
    }
);

crate::foundations::layout!(reovim_final_layout_58, ScriptLine { count, total, own });

pub(crate) use reovim_profile_child_enter as prof_child_enter;
pub(crate) use reovim_profile_child_exit as prof_child_exit;
pub(crate) use reovim_profile_script_init as profile_init;
pub use reovim_profile_script_line_end as script_line_end;
pub use reovim_profile_script_line_start as script_line_start;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_profile_time_formats_seconds_and_truncates_safely() {
        let mut buf = [0xAAu8; 50];
        let len = format_profile_time(1_500_000_000, &mut buf);
        assert_eq!(&buf[..len], b"  1.500000");
        assert_eq!(buf[len], 0);

        let len0 = format_profile_time(0, &mut buf);
        assert_eq!(&buf[..len0], b"  0.000000");
        assert_eq!(buf[len0], 0);

        let mut tiny = [0xAAu8; 5];
        let tiny_len = format_profile_time(1_500_000_000, &mut tiny);
        assert_eq!(tiny_len, 4);
        assert_eq!(&tiny[..4], b"  1.");
        assert_eq!(tiny[4], 0);

        let mut empty: [u8; 0] = [];
        assert_eq!(format_profile_time(123, &mut empty), 0);
    }

    #[test]
    fn parse_profile_completion_context_classifies_subcommands() {
        assert_eq!(parse_profile_completion_context(b""), (0, 0));
        assert_eq!(parse_profile_completion_context(b"start"), (0, 0));
        assert_eq!(parse_profile_completion_context(b"start  out.log"), (1, 7));
        assert_eq!(parse_profile_completion_context(b"file\tfoo.vim"), (1, 5));
        assert_eq!(parse_profile_completion_context(b"func MyFunc"), (2, 5));
        assert_eq!(parse_profile_completion_context(b"pause extra"), (3, 0));
        assert_eq!(parse_profile_completion_context(b"unknown arg"), (3, 0));
    }

    #[test]
    fn profile_arithmetic_handles_edge_cases() {
        assert_eq!(reovim_profile_divide(100, 0), 0);
        assert_eq!(reovim_profile_divide(100, -1), 0);
        assert_eq!(reovim_profile_divide(10, 4), 3);
        assert_eq!(reovim_profile_self(5, 10, 12), 5);
        assert_eq!(reovim_profile_self(5, 10, 4), 11);
        assert_eq!(reovim_profile_cmp(10, 10), 0);
        assert_eq!(reovim_profile_cmp(10, 20), 1);
        assert_eq!(reovim_profile_cmp(20, 10), -1);
    }

    #[test]
    fn script_line_record_exec_accumulates_count_total_and_self_time() {
        let mut line = ScriptLine {
            count: 0,
            total: 0,
            own: 0,
        };
        line.record_exec(100, 30);
        assert_eq!((line.count, line.total, line.own), (1, 100, 70));
        line.record_exec(50, 80);
        assert_eq!((line.count, line.total, line.own), (2, 150, 70));
    }

    #[test]
    fn script_nesting_and_reset_track_outermost_child_window() {
        let mut si = Script {
            variables: core::ptr::null_mut(),
            name: core::ptr::null_mut(),
            lua: false,
            profiling: true,
            force: false,
            child: 0,
            nesting: 0,
            count: 2,
            total: 500,
            own: 200,
            start: 10,
            children: 0,
            lines: GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: core::ptr::null_mut(),
            },
            line_start: 0,
            line_children: 0,
            line_wait: 0,
            line_index: -1,
            line_executed: 0,
        };
        // Outer enter at t=100, inner enter at t=150 (ignored), inner exit, outer exit at t=300 with wait=40.
        si.save_nesting(100);
        assert_eq!((si.nesting, si.child), (1, 100));
        si.save_nesting(150);
        assert_eq!((si.nesting, si.child), (2, 100));
        si.restore_nesting(250, 10);
        assert_eq!((si.nesting, si.children), (1, 0));
        si.restore_nesting(300, 40);
        assert_eq!((si.nesting, si.children, si.line_children), (0, 160, 160));

        si.reset_counters();
        assert!(!si.profiling);
        assert_eq!(
            (si.count, si.total, si.own, si.children, si.line_index),
            (0, 0, 0, 0, -1)
        );

        let mut dummy_line = 0u8;
        let ptrs = [
            core::ptr::addr_of_mut!(dummy_line),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ];
        assert_eq!(resolve_func_line_index(&ptrs, 0), None);
        assert_eq!(resolve_func_line_index(&ptrs, 4), None);
        assert_eq!(resolve_func_line_index(&ptrs, 3), Some(0));
        assert_eq!(resolve_func_line_index(&ptrs, 1), Some(0));

        si.init_scalar_profiling();
        let mut lines = [ScriptLine::ZERO, ScriptLine::ZERO];
        si.begin_line_timing(2, 1000, 50);
        si.mark_line_exec();
        si.line_children = 100;
        si.end_line(&mut lines, 1500, 150);
        assert_eq!(si.line_index, -1);
        assert_eq!(
            (lines[1].count, lines[1].total, lines[1].own),
            (1, 400, 300)
        );

        // Unexecuted line clears line_index without bumping counters.
        si.begin_line_timing(1, 2000, 50);
        si.end_line(&mut lines, 2500, 60);
        assert_eq!(si.line_index, -1);
        assert_eq!((lines[0].count, lines[0].total, lines[0].own), (0, 0, 0));
    }

    #[test]
    fn deadline_and_net_elapsed_helpers_preserve_wraparound() {
        assert_eq!(deadline_after_ms(100, 0), 0);
        assert_eq!(deadline_after_ms(100, -5), 0);
        assert_eq!(deadline_after_ms(100, 2), 2_000_100);
        assert!(!is_past_deadline(500, 0));
        assert!(!is_past_deadline(100, 200));
        assert!(is_past_deadline(250, 200));
        assert_eq!(net_elapsed_ns(1_000, 200, 150, 50), 700);
    }

    #[test]
    fn script_init_profiling_initializes_lines_header_safely() {
        let mut si = Script {
            variables: core::ptr::null_mut(),
            name: core::ptr::null_mut(),
            lua: false,
            profiling: false,
            force: false,
            child: 9,
            nesting: 3,
            count: 5,
            total: 10,
            own: 4,
            start: 0,
            children: 0,
            lines: GArray {
                len: 7,
                maxlen: 7,
                itemsize: 1,
                growsize: 1,
                data: core::ptr::null_mut(),
            },
            line_start: 0,
            line_children: 0,
            line_wait: 0,
            line_index: 2,
            line_executed: 1,
        };
        si.init_profiling();
        assert!(si.profiling);
        assert_eq!(
            (si.count, si.total, si.own, si.nesting, si.line_index),
            (0, 0, 0, 0, -1)
        );
        assert_eq!(
            (
                si.lines.len,
                si.lines.maxlen,
                si.lines.itemsize,
                si.lines.growsize
            ),
            (0, 0, size_of::<ScriptLine>() as i32, 100)
        );
        assert!(si.lines.data.is_null());
    }
}
