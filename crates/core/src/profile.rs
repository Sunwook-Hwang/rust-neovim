//! Profiling arithmetic preserves Native wraparound and signed-duration conventions.
type Clock = unsafe extern "C" fn() -> u64;
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_start(clock: Clock) -> u64 {
    unsafe { clock() }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_end(time: u64, clock: Clock) -> u64 {
    unsafe { clock().wrapping_sub(time) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_setlimit(milliseconds: i64, clock: Clock) -> u64 {
    if milliseconds <= 0 {
        return 0;
    }
    debug_assert!(milliseconds < i64::MAX / 1_000_000);
    unsafe { clock().wrapping_add((milliseconds as u64).wrapping_mul(1_000_000)) }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_passed_limit(time: u64, clock: Clock) -> bool {
    time != 0 && unsafe { reovim_profile_cmp(clock(), time) < 0 }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_zero() -> u64 {
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_divide(time: u64, count: i32) -> u64 {
    if count <= 0 {
        0
    } else {
        (time as f64 / count as f64).round() as u64
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_add(left: u64, right: u64) -> u64 {
    left.wrapping_add(right)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_sub(left: u64, right: u64) -> u64 {
    left.wrapping_sub(right)
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_self(own: u64, total: u64, children: u64) -> u64 {
    if total <= children {
        own
    } else {
        own.wrapping_add(total).wrapping_sub(children)
    }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_get_wait(wait: *const u64) -> u64 {
    unsafe { *wait }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_set_wait(time: u64, wait: *mut u64) {
    unsafe {
        *wait = time;
    }
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_sub_wait(time: u64, total: u64, wait: *const u64) -> u64 {
    unsafe { total.wrapping_sub((*wait).wrapping_sub(time)) }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_equal(left: u64, right: u64) -> bool {
    left == right
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_signed(time: u64) -> i64 {
    if time <= i64::MAX as u64 {
        time as i64
    } else {
        -((u64::MAX - time) as i64)
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_profile_cmp(left: u64, right: u64) -> i32 {
    if left == right {
        0
    } else if reovim_profile_signed(right.wrapping_sub(left)) < 0 {
        -1
    } else {
        1
    }
}
unsafe extern "C" {
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_msg(time: u64, buffer: *mut u8, size: usize) -> *const u8 {
    unsafe {
        snprintf(
            buffer,
            size,
            c"%10.6lf".as_ptr().cast(),
            reovim_profile_signed(time) as f64 / 1_000_000_000.0,
        );
    }
    buffer
}

use crate::value::expression::evaluator::userfunc::{Call, Function};
use core::{ffi::c_void, mem::size_of};
#[repr(C)]
pub struct ProfileHost {
    clock: Clock,
    wait: *const u64,
    source_line: unsafe extern "C" fn() -> i32,
    calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    scripts: *mut crate::garray::GArray,
    context: *const crate::value::expression::evaluator::parser::ScriptContext,
    arrays: *const crate::garray::ArrayHost,
    current_call: unsafe extern "C" fn() -> *mut Call,
}
/// # Safety
/// Function and Native allocator share the audited user-function layout.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_function_init(
    function: *mut Function,
    host: *const ProfileHost,
) {
    unsafe {
        let h = &*host;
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
                fp.line_count = (h.calloc)(length, size_of::<i32>()).cast();
            }
            if fp.line_total.is_null() {
                fp.line_total = (h.calloc)(length, size_of::<u64>()).cast();
            }
            if fp.line_self.is_null() {
                fp.line_self = (h.calloc)(length, size_of::<u64>()).cast();
            }
            fp.line_index = -1;
            fp.profile_initialized = 1;
        }
        fp.profiling = 1;
    }
}
/// # Safety
/// Callback state borrows a valid Native function frame on the editor thread.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_function_line_start(
    cookie: *mut c_void,
    host: *const ProfileHost,
) {
    unsafe {
        let h = &*host;
        let fp = &mut *(*cookie.cast::<Call>()).function;
        // Native reads SOURCING_LNUM only after its profiling guard.
        if fp.profiling != 0 {
            let line = (h.source_line)();
            if line >= 1 && line <= fp.lines.len {
                fp.line_index = line - 1;
                while fp.line_index > 0
                    && (*fp.lines.data.cast::<*mut u8>().add(fp.line_index as usize)).is_null()
                {
                    fp.line_index -= 1;
                }
                fp.line_executed = 0;
                fp.line_start = (h.clock)();
                fp.line_children = 0;
                fp.line_wait = *h.wait;
            }
        }
    }
}
/// # Safety
/// Cookie points to the Native function frame whose line is executing.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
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
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_function_line_end(
    cookie: *mut c_void,
    host: *const ProfileHost,
) {
    unsafe {
        let h = &*host;
        let fp = &mut *(*cookie.cast::<Call>()).function;
        if fp.profiling != 0 && fp.line_index >= 0 {
            if fp.line_executed != 0 {
                let index = fp.line_index as usize;
                *fp.line_count.add(index) = (*fp.line_count.add(index)).wrapping_add(1);
                fp.line_start = (h.clock)().wrapping_sub(fp.line_start);
                fp.line_start = fp
                    .line_start
                    .wrapping_sub((*h.wait).wrapping_sub(fp.line_wait));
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_input_start(wait: *mut u64, clock: Clock) {
    unsafe {
        *wait = clock();
    }
}
/// # Safety
/// Wait counters represent the paired input-start call on the editor thread.
/// # Safety
/// Native pointers and clock callbacks are valid for the editor-thread call.
#[unsafe(no_mangle)]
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
unsafe fn script(host: &ProfileHost) -> *mut Script {
    unsafe {
        let id = (*host.context).id;
        if id <= 0 || id > (*host.scripts).len {
            core::ptr::null_mut()
        } else {
            *(*host.scripts)
                .data
                .cast::<*mut Script>()
                .add(id as usize - 1)
        }
    }
}
/// # Safety
/// Script points to the Native scriptitem_T with a valid grow-array host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_init(item: *mut c_void, host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let si = &mut *item.cast::<Script>();
        si.count = 0;
        si.total = 0;
        si.own = 0;
        garray::reovim_ga_init(h.arrays, &mut si.lines, size_of::<ScriptLine>() as i32, 100);
        si.line_index = -1;
        si.profiling = true;
        si.nesting = 0;
    }
}
/// # Safety
/// Current script storage and output timer are valid on the editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_save(time: *mut u64, host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let si = script(h);
        if !si.is_null() && (*si).profiling {
            let before = (*si).nesting;
            (*si).nesting = before.wrapping_add(1);
            if before == 0 {
                (*si).child = (h.clock)();
            }
        }
        *time = *h.wait;
    }
}
/// # Safety
/// Timer corresponds to script_save; script scope may have changed as in Native.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_restore(time: *const u64, host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let si = script(h);
        if si.is_null() {
            return;
        }
        let si = &mut *si;
        if si.profiling {
            si.nesting = si.nesting.wrapping_sub(1);
            if si.nesting == 0 {
                si.child = (h.clock)().wrapping_sub(si.child);
                si.child = si.child.wrapping_sub((*h.wait).wrapping_sub(*time));
                si.children = si.children.wrapping_add(si.child);
                si.line_children = si.line_children.wrapping_add(si.child);
            }
        }
    }
}
/// # Safety
/// Native script arrays, source-line service and allocator follow the host layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_line_start(host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let item = script(h);
        if item.is_null() {
            return;
        }
        let si = &mut *item;
        if si.profiling {
            let line = (h.source_line)();
            if line >= 1 {
                garray::reovim_ga_grow(h.arrays, &mut si.lines, line - si.lines.len);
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
                si.line_start = (h.clock)();
                si.line_children = 0;
                si.line_wait = *h.wait;
            }
        }
    }
}
/// # Safety
/// Current script is borrowed from the Native script table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_line_exec(host: *const ProfileHost) {
    unsafe {
        let item = script(&*host);
        if !item.is_null() && (*item).profiling && (*item).line_index >= 0 {
            (*item).line_executed = 1;
        }
    }
}
/// # Safety
/// The current line index and ScriptLine allocation follow the Native guards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_line_end(host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let item = script(h);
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
                si.line_start = (h.clock)().wrapping_sub(si.line_start);
                si.line_start = si
                    .line_start
                    .wrapping_sub((*h.wait).wrapping_sub(si.line_wait));
                pp.total = pp.total.wrapping_add(si.line_start);
                pp.own = reovim_profile_self(pp.own, si.line_start, si.line_children);
            }
            si.line_index = -1;
        }
    }
}
/// # Safety
/// Native current script ID, if positive, indexes initialized script storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_script_force(host: *const ProfileHost) -> bool {
    unsafe {
        let h = &*host;
        let id = (*h.context).id;
        if id > 0 {
            (**(*h.scripts).data.cast::<*mut Script>().add(id as usize - 1)).force
        } else {
            false
        }
    }
}
/// # Safety
/// Timer points to writable storage; current-call callback returns the Native frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_child_enter(time: *mut u64, host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let call = (h.current_call)();
        if !call.is_null() && (*(*call).function).profiling != 0 {
            (*call).profile_child = (h.clock)();
        }
        reovim_profile_script_save(time, h);
    }
}
/// # Safety
/// Timer is the paired child-enter timer on the Native editor thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_child_exit(time: *mut u64, host: *const ProfileHost) {
    unsafe {
        let h = &*host;
        let call = (h.current_call)();
        if !call.is_null() && (*(*call).function).profiling != 0 {
            let fc = &mut *call;
            fc.profile_child = (h.clock)().wrapping_sub(fc.profile_child);
            fc.profile_child = fc.profile_child.wrapping_sub((*h.wait).wrapping_sub(*time));
            let fp = &mut *fc.function;
            fp.time_children = fp.time_children.wrapping_add(fc.profile_child);
            fp.line_children = fp.line_children.wrapping_add(fc.profile_child);
        }
        reovim_profile_script_restore(time, h);
    }
}

pub(crate) mod startup;

pub(crate) unsafe fn time_finish() {
    unsafe { startup::reovim_startup_finish(crate::runtime::startup_host()) }
}
pub(crate) use startup::{StartupHost, reovim_startup_finish, reovim_startup_message};

#[repr(C)]
pub struct ResetHost {
    profile: *const ProfileHost,
    table: unsafe extern "C" fn() -> *mut crate::hashtab::HashTable,
    removed: *const u8,
    filename: *mut *mut u8,
    free: unsafe extern "C" fn(*mut c_void),
}
/// # Safety
/// Native script/function tables and profile filename ownership match the host ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_reset(host: *const ResetHost) {
    unsafe {
        let h = &*host;
        let p = &*h.profile;
        let mut id = 1i32;
        while id <= (*p.scripts).len {
            let si = &mut **(*p.scripts).data.cast::<*mut Script>().add(id as usize - 1);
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
                garray::reovim_ga_clear(p.arrays, &mut si.lines);
                si.line_start = 0;
                si.line_children = 0;
                si.line_wait = 0;
                si.line_index = -1;
                si.line_executed = 0;
            }
            id += 1;
        }
        let table = (h.table)();
        let mut todo = (*table).used;
        let mut item = (*table).array;
        while todo > 0 {
            let key = (*item).key;
            if !key.is_null() && key != h.removed {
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
        (h.free)((*h.filename).cast());
        *h.filename = core::ptr::null_mut();
    }
}
/// # Safety
/// Command-name table and mode use the Native profile completion storage.
#[unsafe(no_mangle)]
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
/// # Safety
/// Expansion offsets and enum values correspond to the Native expand_T layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_profile_completion_context(
    expansion: *mut c_void,
    arg: *const u8,
    mode: *mut i32,
    offsets: *const usize,
    contexts: *const i32,
) {
    unsafe {
        let context = expansion.byte_add(*offsets).cast::<i32>();
        let pattern = expansion.byte_add(*offsets.add(1)).cast::<*mut u8>();
        *context = *contexts;
        *mode = 0;
        *pattern = arg.cast_mut();
        let end = crate::text::reovim_text_skiptowhite(arg);
        if *end == 0 {
            return;
        }
        let length = end.offset_from(arg) as usize;
        let bytes = core::slice::from_raw_parts(arg, length);
        if bytes == b"start" || bytes == b"file" {
            *context = *contexts.add(1);
            *pattern = crate::text::reovim_text_skipwhite(end);
            return;
        }
        if bytes == b"func" {
            *context = *contexts.add(2);
            *pattern = crate::text::reovim_text_skipwhite(end);
            return;
        }
        *context = *contexts.add(3);
    }
}

mod report;

crate::foundations::layout!(
    reovim_final_layout_7,
    ProfileHost {
        clock,
        wait,
        source_line,
        calloc,
        scripts,
        context,
        arrays,
        current_call
    }
);

crate::foundations::layout!(
    reovim_final_layout_8,
    ResetHost {
        profile,
        table,
        removed,
        filename,
        free
    }
);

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

pub(crate) unsafe fn prof_child_enter(time: *mut u64) {
    unsafe { reovim_profile_child_enter(time, crate::host_tables::profile()) }
}

pub(crate) unsafe fn prof_child_exit(time: *mut u64) {
    unsafe { reovim_profile_child_exit(time, crate::host_tables::profile()) }
}

pub(crate) unsafe fn profile_init(item: *mut c_void) {
    unsafe { reovim_profile_script_init(item, crate::host_tables::profile()) }
}

pub(crate) unsafe fn script_line_end() {
    unsafe { reovim_profile_script_line_end(crate::host_tables::profile()) }
}

pub(crate) unsafe fn script_line_start() {
    unsafe { reovim_profile_script_line_start(crate::host_tables::profile()) }
}
