//! Profiling arithmetic preserves Native wraparound and signed-duration conventions.
type Clock = unsafe extern "C" fn() -> u64;
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_start(clock: Clock) -> u64 {
    unsafe { clock() }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_end(time: u64, clock: Clock) -> u64 {
    unsafe { clock().wrapping_sub(time) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_setlimit(milliseconds: i64, clock: Clock) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    debug_assert!(milliseconds < i64::MAX / 1_000_000);
    unsafe { clock().wrapping_add((milliseconds as u64).wrapping_mul(1_000_000)) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_passed_limit(time: u64, clock: Clock) -> bool {
    time != 0 && unsafe { reovim_profile_cmp(clock(), time) < 0 }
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
pub unsafe extern "C" fn reovim_profile_get_wait(wait: *const u64) -> u64 {
    unsafe { *wait }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_set_wait(time: u64, wait: *mut u64) {
    unsafe {
        *wait = time;
    }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_sub_wait(time: u64, total: u64, wait: *const u64) -> u64 {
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
/// # Safety
/// Function and Native allocator share the audited user-function layout.
pub unsafe extern "C" fn reovim_profile_function_init(function: *mut Function) {
    unsafe {
        let fp = &mut *function;
        if fp.profile_initialized == 0 {
            let length = if fp.lines.len == 0 {
                1
            } else {
                fp.lines.len as usize
            };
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
    unsafe {
        let fp = &mut *(*cookie.cast::<Call>()).function;
        // Native reads SOURCING_LNUM only after its profiling guard.
        if fp.profiling != 0 {
            let line = reovim_profile_source_line();
            if line >= 1 && line <= fp.lines.len {
                fp.line_index = line - 1;
                while fp.line_index > 0
                    && (*fp.lines.data.cast::<*mut u8>().add(fp.line_index as usize)).is_null()
                {
                    fp.line_index -= 1;
                }
                fp.line_executed = 0;
                fp.line_start = os_hrtime();
                fp.line_children = 0;
                fp.line_wait = *reovim_profile_wait_time.get();
            }
        }
    }
}
/// # Safety
/// Cookie points to the Native function frame whose line is executing.
pub unsafe extern "C" fn reovim_profile_function_line_exec(cookie: *mut c_void) {
    unsafe {
        let fp = &mut *(*cookie.cast::<Call>()).function;
        if fp.profiling != 0 && fp.line_index >= 0 {
            fp.line_executed = 1;
        }
    }
}
/// # Safety
/// Profiling arrays cover the current nonnegative line index.
pub unsafe extern "C" fn reovim_profile_function_line_end(cookie: *mut c_void) {
    unsafe {
        let fp = &mut *(*cookie.cast::<Call>()).function;
        if fp.profiling != 0 && fp.line_index >= 0 {
            if fp.line_executed != 0 {
                let index = fp.line_index as usize;
                *fp.line_count.add(index) = (*fp.line_count.add(index)).wrapping_add(1);
                fp.line_start = os_hrtime().wrapping_sub(fp.line_start);
                fp.line_start = fp
                    .line_start
                    .wrapping_sub((*reovim_profile_wait_time.get()).wrapping_sub(fp.line_wait));
                *fp.line_total.add(index) = (*fp.line_total.add(index)).wrapping_add(fp.line_start);
                *fp.line_self.add(index) =
                    reovim_profile_self(*fp.line_self.add(index), fp.line_start, fp.line_children);
            }
            fp.line_index = -1;
        }
    }
}
/// # Safety
/// Both inputs are Native qsort pointers to valid function pointers.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_total_compare(
    left: *const c_void,
    right: *const c_void,
) -> i32 {
    unsafe {
        reovim_profile_cmp(
            (**left.cast::<*const Function>()).time_total,
            (**right.cast::<*const Function>()).time_total,
        )
    }
}
/// # Safety
/// Both inputs are Native qsort pointers to valid function pointers.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_self_compare(
    left: *const c_void,
    right: *const c_void,
) -> i32 {
    unsafe {
        reovim_profile_cmp(
            (**left.cast::<*const Function>()).time_self,
            (**right.cast::<*const Function>()).time_self,
        )
    }
}
/// # Safety
/// The borrowed editor wait counter and clock remain valid for the call.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_input_start(wait: *mut u64, clock: Clock) {
    unsafe {
        *wait = clock();
    }
}
/// # Safety
/// Wait counters represent the paired input-start call on the editor thread.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
pub unsafe extern "C" fn reovim_profile_input_end(input: *mut u64, total: *mut u64, clock: Clock) {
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
unsafe fn script() -> *mut Script {
    unsafe {
        let id = (*crate::startup::globals_retired::current_sctx
            .get()
            .cast_const()
            .cast::<crate::value::abi_types::ScriptContext>())
        .id;
        if id <= 0 || id > (*script_items.get()).len {
            core::ptr::null_mut()
        } else {
            *(*script_items.get())
                .data
                .cast::<*mut Script>()
                .add(id as usize - 1)
        }
    }
}
/// # Safety
/// Script points to the Native scriptitem_T with a valid grow-array host.
pub unsafe extern "C" fn reovim_profile_script_init(item: *mut c_void) {
    unsafe {
        let si = &mut *item.cast::<Script>();
        si.count = 0;
        si.total = 0;
        si.own = 0;
        garray::reovim_ga_init(&mut si.lines, size_of::<ScriptLine>() as i32, 100);
        si.line_index = -1;
        si.profiling = true;
        si.nesting = 0;
    }
}
/// # Safety
/// Current script storage and output timer are valid on the editor thread.
pub unsafe extern "C" fn reovim_profile_script_save(time: *mut u64) {
    unsafe {
        let si = script();
        if !si.is_null() && (*si).profiling {
            let before = (*si).nesting;
            (*si).nesting = before.wrapping_add(1);
            if before == 0 {
                (*si).child = os_hrtime();
            }
        }
        *time = *reovim_profile_wait_time.get();
    }
}
/// # Safety
/// Timer corresponds to script_save; script scope may have changed as in Native.
pub unsafe extern "C" fn reovim_profile_script_restore(time: *const u64) {
    unsafe {
        let si = script();
        if si.is_null() {
            return;
        }
        let si = &mut *si;
        if si.profiling {
            si.nesting = si.nesting.wrapping_sub(1);
            if si.nesting == 0 {
                si.child = os_hrtime().wrapping_sub(si.child);
                si.child = si
                    .child
                    .wrapping_sub((*reovim_profile_wait_time.get()).wrapping_sub(*time));
                si.children = si.children.wrapping_add(si.child);
                si.line_children = si.line_children.wrapping_add(si.child);
            }
        }
    }
}
/// # Safety
/// Native script arrays, source-line service and allocator follow the host layout.
pub unsafe extern "C" fn reovim_profile_script_line_start() {
    unsafe {
        let item = script();
        if item.is_null() {
            return;
        }
        let si = &mut *item;
        if si.profiling {
            let line = reovim_profile_source_line();
            if line >= 1 {
                garray::reovim_ga_grow(&mut si.lines, line - si.lines.len);
                si.line_index = line - 1;
                while si.lines.len <= si.line_index && si.lines.len < si.lines.maxlen {
                    let pp = &mut *si
                        .lines
                        .data
                        .cast::<ScriptLine>()
                        .add(si.lines.len as usize);
                    pp.count = 0;
                    pp.total = 0;
                    pp.own = 0;
                    si.lines.len += 1;
                }
                si.line_executed = 0;
                si.line_start = os_hrtime();
                si.line_children = 0;
                si.line_wait = *reovim_profile_wait_time.get();
            }
        }
    }
}
/// # Safety
/// Current script is borrowed from the Native script table.
pub unsafe extern "C" fn reovim_profile_script_line_exec() {
    unsafe {
        let item = script();
        if !item.is_null() && (*item).profiling && (*item).line_index >= 0 {
            (*item).line_executed = 1;
        }
    }
}
/// # Safety
/// The current line index and ScriptLine allocation follow the Native guards.
pub unsafe extern "C" fn reovim_profile_script_line_end() {
    unsafe {
        let item = script();
        if item.is_null() {
            return;
        }
        let si = &mut *item;
        if si.profiling && si.line_index >= 0 && si.line_index < si.lines.len {
            if si.line_executed != 0 {
                let pp = &mut *si
                    .lines
                    .data
                    .cast::<ScriptLine>()
                    .add(si.line_index as usize);
                pp.count = pp.count.wrapping_add(1);
                si.line_start = os_hrtime().wrapping_sub(si.line_start);
                si.line_start = si
                    .line_start
                    .wrapping_sub((*reovim_profile_wait_time.get()).wrapping_sub(si.line_wait));
                pp.total = pp.total.wrapping_add(si.line_start);
                pp.own = reovim_profile_self(pp.own, si.line_start, si.line_children);
            }
            si.line_index = -1;
        }
    }
}
/// # Safety
/// Native current script ID, if positive, indexes initialized script storage.
pub unsafe extern "C" fn reovim_profile_script_force() -> bool {
    unsafe {
        let id = (*crate::startup::globals_retired::current_sctx
            .get()
            .cast_const()
            .cast::<crate::value::abi_types::ScriptContext>())
        .id;
        if id > 0 {
            (**(*script_items.get())
                .data
                .cast::<*mut Script>()
                .add(id as usize - 1))
            .force
        } else {
            false
        }
    }
}
/// # Safety
/// Timer points to writable storage; current-call callback returns the Native frame.
pub unsafe extern "C" fn reovim_profile_child_enter(time: *mut u64) {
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
    unsafe {
        let call = get_current_funccal();
        if !call.is_null() && (*(*call).function).profiling != 0 {
            let fc = &mut *call;
            fc.profile_child = os_hrtime().wrapping_sub(fc.profile_child);
            fc.profile_child = fc
                .profile_child
                .wrapping_sub((*reovim_profile_wait_time.get()).wrapping_sub(*time));
            let fp = &mut *fc.function;
            fp.time_children = fp.time_children.wrapping_add(fc.profile_child);
            fp.line_children = fp.line_children.wrapping_add(fc.profile_child);
        }
        reovim_profile_script_restore(time);
    }
}

pub mod startup;

pub unsafe fn time_finish() {
    unsafe { startup::reovim_startup_finish() }
}
pub use startup::{reovim_startup_finish, reovim_startup_message};

/// # Safety
/// Native script/function tables and profile filename ownership match the host ABI.
pub unsafe extern "C" fn reovim_profile_reset() {
    unsafe {
        let mut id = 1i32;
        while id <= (*script_items.get()).len {
            let si = &mut **(*script_items.get())
                .data
                .cast::<*mut Script>()
                .add(id as usize - 1);
            if si.profiling {
                si.profiling = false;
                si.force = false;
                si.child = 0;
                si.nesting = 0;
                si.count = 0;
                si.total = 0;
                si.own = 0;
                si.start = 0;
                si.children = 0;
                garray::reovim_ga_clear(&mut si.lines);
                si.line_start = 0;
                si.line_children = 0;
                si.line_wait = 0;
                si.line_index = -1;
                si.line_executed = 0;
            }
            id += 1;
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
                if fp.profile_initialized != 0 {
                    fp.profiling = 0;
                    fp.time_count = 0;
                    fp.time_total = 0;
                    fp.time_self = 0;
                    fp.time_children = 0;
                    let mut i = 0;
                    while i < fp.lines.len {
                        *fp.line_count.add(i as usize) = 0;
                        *fp.line_total.add(i as usize) = 0;
                        *fp.line_self.add(i as usize) = 0;
                        i += 1;
                    }
                    fp.line_start = 0;
                    fp.line_children = 0;
                    fp.line_wait = 0;
                    fp.line_index = -1;
                    fp.line_executed = 0;
                }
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
}
