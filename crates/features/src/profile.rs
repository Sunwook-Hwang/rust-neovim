//! Profiling arithmetic preserves Native wraparound and signed-duration conventions.
type Clock = unsafe extern "C" fn() -> u64;
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_start(clock: Clock) -> u64 {
    // SAFETY: Caller provides a valid clock callback.
    unsafe { clock() }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_end(time: u64, clock: Clock) -> u64 {
    // SAFETY: Caller provides a valid clock callback.
    unsafe { clock().wrapping_sub(time) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_setlimit(milliseconds: i64, clock: Clock) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    debug_assert!(milliseconds < i64::MAX / 1_000_000);
    // SAFETY: Caller provides a valid clock callback.
    unsafe { clock().wrapping_add((milliseconds as u64).wrapping_mul(1_000_000)) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_passed_limit(time: u64, clock: Clock) -> bool {
    // SAFETY: Caller provides a valid clock callback.
    time != 0 && reovim_profile_cmp(unsafe { clock() }, time) < 0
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
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_set_wait(time: u64, wait: *mut u64) {
    // SAFETY: Caller provides a valid writable `wait` pointer.
    unsafe {
        *wait = time;
    }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_sub_wait(time: u64, total: u64, wait: *const u64) -> u64 {
    // SAFETY: Caller provides a valid readable `wait` pointer.
    unsafe { total.wrapping_sub((*wait).wrapping_sub(time)) }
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
    if size > 0 {
        // SAFETY: Caller passes a writable `buffer` of at least `size` bytes.
        let slice = unsafe { core::slice::from_raw_parts_mut(buffer, size) };
        format_profile_time(time, slice);
    }
    buffer
}

use crate::profile_retired::{
    func_tbl_get, get_current_funccal, hash_removed, os_hrtime, profile_fname,
    reovim_profile_source_line, reovim_profile_wait_time, script_items, xcalloc, xfree,
};
use crate::value::expr_types::{Call, Function};
use core::{ffi::c_void, mem::size_of};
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
            let elapsed = now
                .wrapping_sub(self.0.line_start)
                .wrapping_sub(wait.wrapping_sub(self.0.line_wait));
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
    // SAFETY: `function` is a valid live `Function` on the editor main thread.
    unsafe {
        let fp = &mut *function;
        if fp.profile_initialized == 0 {
            let length = fp.lines.len.max(1) as usize;
            fp.time_count = 0;
            fp.time_self = 0;
            fp.time_total = 0;
            if fp.line_count.is_null() {
                fp.line_count = xcalloc(length, size_of::<i32>()).cast();
            }
            if fp.line_total.is_null() {
                fp.line_total = xcalloc(length, size_of::<u64>()).cast();
            }
            if fp.line_self.is_null() {
                fp.line_self = xcalloc(length, size_of::<u64>()).cast();
            }
            fp.line_index = -1;
            fp.profile_initialized = 1;
        }
        fp.profiling = 1;
    }
}
/// # Safety
/// Callback state borrows a valid Native function frame on the editor thread.
pub unsafe extern "C" fn reovim_profile_function_line_start(cookie: *mut c_void) {
    // SAFETY: `cookie` points to a live `Call` with a valid `Function` on the editor thread.
    unsafe {
        let fp = &mut *(*cookie.cast::<Call>()).function;
        // Native reads SOURCING_LNUM only after its profiling guard.
        if fp.profiling != 0 {
            let line = reovim_profile_source_line();
            let len = fp.lines.len.max(0) as usize;
            let ptrs = if len == 0 || fp.lines.data.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(fp.lines.data.cast::<*mut u8>(), len)
            };
            let now = os_hrtime();
            let wait = *reovim_profile_wait_time.get();
            FunctionProfile(fp).start_line(ptrs, line, now, wait);
        }
    }
}
/// # Safety
/// Cookie points to the Native function frame whose line is executing.
pub unsafe extern "C" fn reovim_profile_function_line_exec(cookie: *mut c_void) {
    // SAFETY: `cookie` points to a live `Call` with a valid `Function`.
    unsafe {
        FunctionProfile(&mut *(*cookie.cast::<Call>()).function).mark_line_exec();
    }
}
/// # Safety
/// Profiling arrays cover the current nonnegative line index.
pub unsafe extern "C" fn reovim_profile_function_line_end(cookie: *mut c_void) {
    // SAFETY: `cookie` points to a live `Call` with a valid `Function`.
    unsafe {
        let fp = &mut *(*cookie.cast::<Call>()).function;
        if fp.profiling != 0 && fp.line_index >= 0 {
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
            let now = os_hrtime();
            let wait = *reovim_profile_wait_time.get();
            FunctionProfile(fp).end_line(counts, totals, selves, now, wait);
        }
    }
}
/// # Safety
/// The borrowed editor wait counter and clock remain valid for the call.
pub unsafe extern "C" fn reovim_profile_input_start(wait: *mut u64, clock: Clock) {
    // SAFETY: Caller passes a writable `wait` pointer and valid clock callback.
    unsafe {
        *wait = clock();
    }
}
/// # Safety
/// Wait counters represent the paired input-start call on the editor thread.
pub unsafe extern "C" fn reovim_profile_input_end(input: *mut u64, total: *mut u64, clock: Clock) {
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
#[repr(C)]
struct ScriptLine {
    count: i32,
    total: u64,
    own: u64,
}

impl ScriptLine {
    /// Records one completed line execution with `elapsed` total ns and `children` ns.
    #[inline]
    fn record_exec(&mut self, elapsed: u64, children: u64) {
        self.count = self.count.wrapping_add(1);
        self.total = self.total.wrapping_add(elapsed);
        self.own = reovim_profile_self(self.own, elapsed, children);
    }
}

impl Script {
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
                let elapsed = now.wrapping_sub(self.child).wrapping_sub(wait_delta);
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

    /// Ends profiling the active line and accumulates its execution metrics into `lines`.
    fn end_line(&mut self, lines: &mut [ScriptLine], now: u64, wait: u64) {
        if !self.profiling || self.line_index < 0 {
            return;
        }
        let idx = self.line_index as usize;
        if let Some(pp) = lines.get_mut(idx) {
            if self.line_executed != 0 {
                let elapsed = now
                    .wrapping_sub(self.line_start)
                    .wrapping_sub(wait.wrapping_sub(self.line_wait));
                self.line_start = elapsed;
                pp.record_exec(elapsed, self.line_children);
            }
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
unsafe fn script() -> *mut Script {
    // SAFETY: `current_sctx` and `script_items` are live editor-thread globals.
    unsafe {
        let id = (*crate::startup::globals_retired::current_sctx
            .get()
            .cast_const()
            .cast::<crate::value::abi_types::ScriptContext>())
        .id;
        let items = &*script_items.get();
        if id <= 0 || id > items.len || items.data.is_null() {
            core::ptr::null_mut()
        } else {
            let slice =
                core::slice::from_raw_parts(items.data.cast::<*mut Script>(), items.len as usize);
            slice[id as usize - 1]
        }
    }
}
/// # Safety
/// Script points to the Native scriptitem_T with a valid grow-array host.
pub unsafe extern "C" fn reovim_profile_script_init(item: *mut c_void) {
    // SAFETY: `item` is a valid mutable `Script` pointer on the editor thread.
    unsafe {
        let si = &mut *item.cast::<Script>();
        si.init_scalar_profiling();
        garray::reovim_ga_init(&mut si.lines, size_of::<ScriptLine>() as i32, 100);
    }
}
/// # Safety
/// Current script storage and output timer are valid on the editor thread.
pub unsafe extern "C" fn reovim_profile_script_save(time: *mut u64) {
    // SAFETY: `time` is writable and current script / wait globals are live on the editor thread.
    unsafe {
        let si = script();
        if !si.is_null() {
            let now = if (*si).profiling && (*si).nesting == 0 {
                os_hrtime()
            } else {
                0
            };
            (*si).save_nesting(now);
        }
        *time = *reovim_profile_wait_time.get();
    }
}
/// # Safety
/// Timer corresponds to script_save; script scope may have changed as in Native.
pub unsafe extern "C" fn reovim_profile_script_restore(time: *const u64) {
    // SAFETY: `time` is readable and current script / wait globals are live on the editor thread.
    unsafe {
        let si = script();
        if !si.is_null() && (*si).profiling {
            let now = if (*si).nesting == 1 { os_hrtime() } else { 0 };
            let wait_delta = (*reovim_profile_wait_time.get()).wrapping_sub(*time);
            (*si).restore_nesting(now, wait_delta);
        }
    }
}
/// # Safety
/// Native script arrays, source-line service and allocator follow the host layout.
pub unsafe extern "C" fn reovim_profile_script_line_start() {
    // SAFETY: Current script, source-line service, and wait counter are live on the editor thread.
    unsafe {
        let item = script();
        if !item.is_null() && (*item).profiling {
            let si = &mut *item;
            let line = reovim_profile_source_line();
            if line >= 1 {
                if line > si.lines.len {
                    garray::reovim_ga_grow(&mut si.lines, line - si.lines.len);
                    let target = line.min(si.lines.maxlen);
                    if target > si.lines.len && !si.lines.data.is_null() {
                        let base = si.lines.data.cast::<ScriptLine>();
                        for idx in (si.lines.len as usize)..(target as usize) {
                            base.add(idx).write(ScriptLine {
                                count: 0,
                                total: 0,
                                own: 0,
                            });
                        }
                        si.lines.len = target;
                    }
                }
                si.begin_line_timing(line, os_hrtime(), *reovim_profile_wait_time.get());
            }
        }
    }
}
/// # Safety
/// Current script is borrowed from the Native script table.
pub unsafe extern "C" fn reovim_profile_script_line_exec() {
    // SAFETY: Current script is borrowed from the live script table on the editor thread.
    unsafe {
        let item = script();
        if !item.is_null() {
            (*item).mark_line_exec();
        }
    }
}
/// # Safety
/// The current line index and ScriptLine allocation follow the Native guards.
pub unsafe extern "C" fn reovim_profile_script_line_end() {
    // SAFETY: Current script and wait counter are live on the editor thread.
    unsafe {
        let item = script();
        if !item.is_null() && (*item).profiling && (*item).line_index >= 0 {
            let si = &mut *item;
            let lines = if si.lines.len <= 0 || si.lines.data.is_null() {
                &mut [][..]
            } else {
                core::slice::from_raw_parts_mut(
                    si.lines.data.cast::<ScriptLine>(),
                    si.lines.len as usize,
                )
            };
            si.end_line(lines, os_hrtime(), *reovim_profile_wait_time.get());
        }
    }
}
/// # Safety
/// Native current script ID, if positive, indexes initialized script storage.
pub unsafe extern "C" fn reovim_profile_script_force() -> bool {
    // SAFETY: `script()` returns null or a valid live `Script` pointer.
    unsafe {
        let item = script();
        !item.is_null() && (*item).force
    }
}
/// # Safety
/// Timer points to writable storage; current-call callback returns the Native frame.
pub unsafe extern "C" fn reovim_profile_child_enter(time: *mut u64) {
    // SAFETY: `time` is writable and current function call / script globals are live.
    unsafe {
        let call = get_current_funccal();
        if !call.is_null() && (*(*call).function).profiling != 0 {
            (*call).profile_child = os_hrtime();
        }
        reovim_profile_script_save(time);
    }
}
/// # Safety
/// Timer is the paired child-enter timer on the Native editor thread.
pub unsafe extern "C" fn reovim_profile_child_exit(time: *mut u64) {
    // SAFETY: `time` is readable and current function call / script globals are live.
    unsafe {
        let call = get_current_funccal();
        if !call.is_null() && (*(*call).function).profiling != 0 {
            let fc = &mut *call;
            let elapsed = os_hrtime()
                .wrapping_sub(fc.profile_child)
                .wrapping_sub((*reovim_profile_wait_time.get()).wrapping_sub(*time));
            fc.profile_child = elapsed;
            FunctionProfile(&mut *fc.function).record_child_elapsed(elapsed);
        }
        reovim_profile_script_restore(time);
    }
}

pub mod startup;

pub use startup::reovim_startup_finish as time_finish;
pub use startup::{reovim_startup_finish, reovim_startup_message};

/// # Safety
/// Native script/function tables and profile filename ownership match the host ABI.
pub unsafe extern "C" fn reovim_profile_reset() {
    // SAFETY: Script and function tables are live editor-thread globals.
    unsafe {
        let items = &*script_items.get();
        if items.len > 0 && !items.data.is_null() {
            let scripts =
                core::slice::from_raw_parts(items.data.cast::<*mut Script>(), items.len as usize);
            for &si_ptr in scripts {
                let si = &mut *si_ptr;
                if si.profiling {
                    si.reset_counters();
                    garray::reovim_ga_clear(&mut si.lines);
                }
            }
        }
        let table = func_tbl_get();
        let mut todo = (*table).used;
        let mut item = (*table).array;
        while todo > 0 {
            let key = (*item).key;
            if !key.is_null() && key != &raw const hash_removed {
                todo -= 1;
                let fp = &mut *key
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
            item = item.add(1);
        }
        xfree((*profile_fname.get()).cast());
        *profile_fname.get() = core::ptr::null_mut();
    }
}
/// # Safety
/// Command-name table and mode use the Native profile completion storage.
pub unsafe extern "C" fn reovim_profile_completion_name(
    index: i32,
    mode: i32,
    names: *const *mut u8,
) -> *mut u8 {
    // SAFETY: Caller passes a valid `names` table indexed by `index` when `mode == 0`.
    unsafe {
        if mode == 0 {
            *names.add(index as usize)
        } else {
            core::ptr::null_mut()
        }
    }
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
    // SAFETY: Caller passes valid `expand_T`, NUL-terminated `arg`, writable `mode`, 2-element
    // `offsets` table, and 4-element `contexts` table.
    unsafe {
        let context = expansion.byte_add(*offsets).cast::<i32>();
        let pattern = expansion.byte_add(*offsets.add(1)).cast::<*mut u8>();
        *mode = 0;
        let slice = core::ffi::CStr::from_ptr(arg.cast()).to_bytes();
        let (ctx_index, pat_offset) = parse_profile_completion_context(slice);
        *context = *contexts.add(ctx_index);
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

pub use reovim_profile_child_enter as prof_child_enter;
pub use reovim_profile_child_exit as prof_child_exit;
pub use reovim_profile_script_init as profile_init;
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
        let mut lines = [
            ScriptLine {
                count: 0,
                total: 0,
                own: 0,
            },
            ScriptLine {
                count: 0,
                total: 0,
                own: 0,
            },
        ];
        si.begin_line_timing(2, 1000, 50);
        si.mark_line_exec();
        si.line_children = 100;
        si.end_line(&mut lines, 1500, 150);
        assert_eq!(si.line_index, -1);
        assert_eq!(
            (lines[1].count, lines[1].total, lines[1].own),
            (1, 400, 300)
        );
    }
}
