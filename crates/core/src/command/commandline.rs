//! Command-line loops, conditional unwinding and error environments remain in Rust.
use super::{
    execution::{ExecutionHost, reovim_do_one_cmd},
    lines::{
        Cookie, Getter, StoredLine, reovim_cmd_getline_cookie, reovim_cmd_getline_equal,
        reovim_cmd_store_line,
    },
    normal::{
        DebugState, reovim_handle_did_throw, reovim_restore_debug, reovim_save_debug,
        reovim_verbose_command,
    },
    services::{reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::{
        Message,
        cleanup::{CleanupHost, ConditionalStack, reovim_cleanup_conditionals},
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        pending::reovim_report_make_pending,
        reovim_aborting, reovim_has_loop_cmd, reovim_rewind_conditionals,
    },
    garray::{GArray, clear, string_len},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct CommandlineHost {
    pub execution: *const ExecutionHost,
    pub cleanup: *const CleanupHost,
    pub source_getter: *const c_void,
    pub loop_getter: Option<Getter>,
    pub recursive: *mut i32,
    pub interrupted: *mut bool,
    pub did_endif: *mut bool,
    pub redraw_disabled: *mut i32,
    pub no_wait: *mut i32,
    pub need_wait: *mut bool,
    pub did_any: *mut bool,
    pub debug_tick: *const i32,
    pub debug_level: *const i32,
    pub repeat: *mut *mut u8,
    pub last: *mut *mut u8,
    pub new_last: *mut *mut u8,
    pub func_level: unsafe extern "C" fn(*mut c_void) -> i32,
    pub func_name: unsafe extern "C" fn(*mut c_void) -> *mut u8,
    pub func_breakpoint: unsafe extern "C" fn(*mut c_void) -> *mut i32,
    pub find_breakpoint: unsafe extern "C" fn(bool, *const u8, i32) -> i32,
    pub breakpoint: unsafe extern "C" fn(*const u8, i32),
    pub wait_return: unsafe extern "C-unwind" fn(i32),
}
fn commandline_error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E169: Command too recursive".as_ptr().cast(),
        1 => c"E600: Missing :endtry".as_ptr().cast(),
        2 => c"E170: Missing :endwhile".as_ptr().cast(),
        3 => c"E170: Missing :endfor".as_ptr().cast(),
        4 => c"E171: Missing :endif".as_ptr().cast(),
        5 => c"End of sourced file".as_ptr().cast(),
        _ => c"End of function".as_ptr().cast(),
    }
}
unsafe fn clear_lines(lines: *mut GArray, h: &super::lines::LineHost) {
    unsafe {
        for i in 0..(*lines).len {
            reovim_xfree(
                (*(*lines).data.cast::<StoredLine>().add(i as usize))
                    .line
                    .cast(),
                h.allocation,
            );
        }
        clear(h.array, lines);
    }
}
/// # Safety
/// Native command/error globals and callback cookies remain live; every stack/cookie passed to a recursive callback has function scope lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_cmdline(
    cmdline: *mut u8,
    getter: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
    host: *const CommandlineHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let exec = &*h.execution;
        let parser = &*exec.parser;
        let n = &*parser.normal;
        let life = &*n.exceptions;
        let ex = &*life.primitive;
        let lh = &*n.lines;
        let mut copy: *mut u8 = ptr::null_mut();
        let mut used_getter = false;
        let mut output_before = false;
        let mut count = 0;
        let mut did_inc = false;
        let mut did_block = false;
        let mut result = 1;
        let mut stack: ConditionalStack = mem::zeroed();
        stack.index = -1;
        let mut lines = GArray {
            len: 0,
            maxlen: 0,
            itemsize: mem::size_of::<StoredLine>() as i32,
            growsize: 10,
            data: ptr::null_mut(),
        };
        let mut current_line = 0;
        let mut name = ptr::null_mut();
        let mut breakpoint = ptr::null_mut();
        let mut debug_tick = ptr::null_mut();
        let mut saved_debug: DebugState = mem::zeroed();
        let mut private_messages: *mut Message = ptr::null_mut();
        let mut loop_cookie: Cookie = mem::zeroed();
        let saved_messages = *ex.messages;
        *ex.messages = &mut private_messages;
        if reovim_do_cmdline_start(n.services) == 0 {
            (life.error)(commandline_error_text(0));
            reovim_do_errthrow(ptr::null_mut(), ptr::null(), n.exceptions);
            *ex.messages = saved_messages;
            return 0;
        }
        let raw = getter.map_or(ptr::null(), |g| g as *const c_void);
        let real_cookie = reovim_cmd_getline_cookie(raw, cookie, n.lines);
        let equal = |wanted| reovim_cmd_getline_equal(raw, cookie, wanted, n.lines);
        let mut is_function = equal(n.function_getter);
        if is_function && *exec.nesting == (h.func_level)(real_cookie) {
            *exec.nesting += 1;
        }
        if is_function {
            name = (h.func_name)(real_cookie);
            breakpoint = (h.func_breakpoint)(real_cookie);
            debug_tick = super::ex_docmd_retired::func_dbg_tick(real_cookie);
        } else if equal(h.source_getter) {
            name = super::ex_docmd_retired::reovim_commandline_source_name();
            breakpoint = crate::runtime::lines::reovim_source_breakpoint(real_cookie);
            debug_tick = crate::runtime::lines::reovim_source_dbg_tick(real_cookie);
        }
        if *h.recursive == 0 {
            *ex.force_abort = false;
            *life.suppress = false;
        }
        if flags & 0x10 != 0 {
            reovim_save_debug(&mut saved_debug, parser.normal);
        }
        let initial_try = *ex.try_level;
        *ex.thrown = false;
        *ex.errors = 0;
        let ex_getter = n.ex_getter.map_or(ptr::null(), |g| g as *const c_void);
        if flags & 8 == 0 && !equal(ex_getter) {
            *lh.key_typed = false;
        }
        let mut next = cmdline;
        loop {
            is_function = equal(n.function_getter);
            if next.is_null()
                && !*ex.force_abort
                && stack.index < 0
                && !(is_function && super::ex_docmd_retired::func_has_abort(real_cookie) != 0)
            {
                *ex.errors = 0;
            }
            if stack.loop_level > 0 && current_line < lines.len {
                reovim_xfree(copy.cast(), lh.allocation);
                copy = ptr::null_mut();
                if is_function {
                    if *n.profiling == *n.ids.add(9) {
                        super::ex_docmd_retired::func_line_end(real_cookie);
                    }
                    if super::ex_docmd_retired::func_has_ended(real_cookie) != 0 {
                        result = 0;
                        break;
                    }
                } else if *n.profiling == *n.ids.add(9) && equal(h.source_getter) {
                    super::ex_docmd_retired::script_line_end();
                }
                if crate::runtime::lines::reovim_source_finished(getter, cookie) {
                    result = 0;
                    break;
                }
                if !breakpoint.is_null() && !debug_tick.is_null() && *debug_tick != *h.debug_tick {
                    *breakpoint = (h.find_breakpoint)(
                        equal(h.source_getter),
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *debug_tick = *h.debug_tick;
                }
                let stored = &*lines.data.cast::<StoredLine>().add(current_line as usize);
                next = stored.line;
                *super::ex_docmd_retired::reovim_commandline_source_line() = stored.number;
                if !breakpoint.is_null()
                    && *breakpoint != 0
                    && *breakpoint <= *super::ex_docmd_retired::reovim_commandline_source_line()
                {
                    (h.breakpoint)(
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *breakpoint = (h.find_breakpoint)(
                        equal(h.source_getter),
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *debug_tick = *h.debug_tick;
                }
                if *n.profiling == *n.ids.add(9) {
                    if is_function {
                        super::ex_docmd_retired::func_line_start(real_cookie);
                    } else if equal(h.source_getter) {
                        super::ex_docmd_retired::script_line_start();
                    }
                }
            }
            if next.is_null() {
                let indent = if stack.index < 0 {
                    0
                } else {
                    (stack.index + 1) * 2
                };
                if count == 1 && equal(ex_getter) {
                    if super::ex_docmd_retired::reovim_commandline_has_ui() {
                        super::ex_docmd_retired::ui_ext_cmdline_block_append(0, *h.last);
                        did_block = true;
                    }
                    *n.did_out = true;
                }
                next = if let Some(get) = getter {
                    get(b':' as i32, cookie, indent, true)
                } else {
                    ptr::null_mut()
                };
                if next.is_null() {
                    if *lh.key_typed && flags & 4 == 0 {
                        *h.need_wait = false;
                    }
                    result = 0;
                    break;
                }
                used_getter = true;
                if super::ex_docmd_retired::reovim_commandline_has_ui()
                    && count > 0
                    && equal(ex_getter)
                {
                    super::ex_docmd_retired::ui_ext_cmdline_block_append(indent as usize, next);
                }
                if flags & 0x20 != 0 {
                    reovim_xfree((*h.repeat).cast(), lh.allocation);
                    *h.repeat = if count == 0 {
                        reovim_xstrdup(next, lh.allocation)
                    } else {
                        ptr::null_mut()
                    };
                }
            } else if copy.is_null() {
                next = reovim_xstrdup(next, lh.allocation);
            }
            copy = next;
            let mut before = 0;
            let (command_getter, command_cookie) =
                if stack.loop_level > 0 || reovim_has_loop_cmd(next, life.primitive) {
                    loop_cookie.lines = &mut lines;
                    loop_cookie.current = current_line;
                    loop_cookie.getter = getter;
                    loop_cookie.cookie = cookie;
                    loop_cookie.repeating = (current_line < lines.len) as i32;
                    if current_line == lines.len {
                        reovim_cmd_store_line(&mut lines, next, n.lines);
                    }
                    before = current_line;
                    (h.loop_getter, (&mut loop_cookie as *mut Cookie).cast())
                } else {
                    (getter, cookie)
                };
            *h.did_endif = false;
            let previous_count = count;
            count += 1;
            if previous_count == 0 && flags & 2 == 0 && *h.recursive == 0 {
                output_before = *n.did_out;
                *h.did_any = false;
                super::ex_docmd_retired::msg_start();
                *n.scroll = 1;
                *h.no_wait += 1;
                *h.redraw_disabled += 1;
                did_inc = true;
            }
            if (*life.verbose >= 15
                && !super::ex_docmd_retired::reovim_commandline_source_name().is_null())
                || *life.verbose >= 16
            {
                reovim_verbose_command(
                    *super::ex_docmd_retired::reovim_commandline_source_line(),
                    copy,
                    parser.normal,
                );
            }
            *h.recursive += 1;
            next = reovim_do_one_cmd(
                &mut copy,
                flags,
                &mut stack,
                command_getter,
                command_cookie,
                h.execution,
            );
            *h.recursive -= 1;
            if command_cookie == (&mut loop_cookie as *mut Cookie).cast() {
                current_line = loop_cookie.current;
            }
            if next.is_null() {
                reovim_xfree(copy.cast(), lh.allocation);
                copy = ptr::null_mut();
                if equal(ex_getter) && !(*h.new_last).is_null() {
                    reovim_xfree((*h.last).cast(), lh.allocation);
                    *h.last = *h.new_last;
                    *h.new_last = ptr::null_mut();
                }
            } else {
                ptr::copy(next, copy, string_len(next) + 1);
                next = copy;
            }
            if *ex.errors != 0
                && !*ex.force_abort
                && equal(n.function_getter)
                && super::ex_docmd_retired::func_has_abort(real_cookie) == 0
            {
                *ex.errors = 0;
            }
            if stack.loop_level > 0 {
                current_line += 1;
                if stack.loop_flags & 6 != 0 {
                    stack.loop_flags &= !6;
                    if *ex.errors == 0
                        && !*ex.interrupted
                        && !*ex.thrown
                        && stack.index >= 0
                        && stack.flags[stack.index as usize] & 24 != 0
                        && stack.lines[stack.index as usize] >= 0
                        && stack.flags[stack.index as usize] & 2 != 0
                    {
                        current_line = stack.lines[stack.index as usize];
                        stack.loop_flags |= 1;
                        super::ex_docmd_retired::line_breakcheck();
                        if !breakpoint.is_null() && lines.len > current_line {
                            *breakpoint = (h.find_breakpoint)(
                                equal(h.source_getter),
                                name,
                                (*lines.data.cast::<StoredLine>().add(current_line as usize))
                                    .number
                                    - 1,
                            );
                            *debug_tick = *h.debug_tick;
                        }
                    } else if stack.index >= 0 {
                        reovim_rewind_conditionals(
                            (&mut stack as *mut ConditionalStack).cast(),
                            stack.index - 1,
                            24,
                            &mut stack.loop_level,
                            life.primitive,
                        );
                    }
                } else if stack.loop_flags & 1 != 0 {
                    stack.loop_flags &= !1;
                    stack.lines[stack.index as usize] = before;
                }
            }
            if stack.loop_level == 0 {
                if lines.len != 0 {
                    *super::ex_docmd_retired::reovim_commandline_source_line() = (*lines
                        .data
                        .cast::<StoredLine>()
                        .add((lines.len - 1) as usize))
                    .number;
                    clear_lines(&mut lines, lh);
                }
                current_line = 0;
            }
            if stack.loop_flags & 8 != 0 {
                stack.loop_flags &= !8;
                reovim_report_make_pending(
                    stack.pending[stack.index as usize] as i32 & 7,
                    if *ex.thrown {
                        *ex.current
                    } else {
                        ptr::null_mut()
                    },
                    (*h.cleanup).pending,
                );
                *ex.errors = 0;
                *h.interrupted = false;
                *ex.thrown = false;
                stack.flags[stack.index as usize] |= 514;
            }
            *ex.try_level = initial_try + stack.try_level;
            if *ex.try_level == 0 && *ex.errors == 0 && !*ex.interrupted && !*ex.thrown {
                *ex.force_abort = false;
            }
            reovim_do_intthrow((&mut stack as *mut ConditionalStack).cast(), n.exceptions);
            if ((*ex.interrupted || (*ex.errors != 0 && *ex.force_abort) || *ex.thrown)
                && stack.try_level == 0)
                || (*ex.errors != 0
                    && (stack.try_level == 0 || *exec.syntax_error)
                    && used_getter
                    && equal(ex_getter))
                || (next.is_null() && stack.index < 0 && flags & 4 == 0)
            {
                break;
            }
        }
        reovim_xfree(copy.cast(), lh.allocation);
        *exec.syntax_error = false;
        clear_lines(&mut lines, lh);
        if stack.index >= 0 {
            if !*ex.interrupted
                && !*ex.thrown
                && !reovim_aborting(life.primitive)
                && ((equal(h.source_getter)
                    && !crate::runtime::lines::reovim_source_finished(getter, cookie))
                    || (equal(n.function_getter)
                        && super::ex_docmd_retired::func_has_ended(real_cookie) == 0))
            {
                let active = stack.flags[stack.index as usize];
                (life.error)(commandline_error_text(if active & 256 != 0 {
                    1
                } else if active & 8 != 0 {
                    2
                } else if active & 16 != 0 {
                    3
                } else {
                    4
                }));
            }
            loop {
                let mut index = reovim_cleanup_conditionals(&mut stack, 0, 1, h.cleanup);
                if index >= 0 {
                    index -= 1;
                }
                reovim_rewind_conditionals(
                    (&mut stack as *mut ConditionalStack).cast(),
                    index,
                    24,
                    &mut stack.loop_level,
                    life.primitive,
                );
                if stack.index < 0 {
                    break;
                }
            }
            *ex.try_level = initial_try;
        }
        reovim_do_errthrow(
            (&mut stack as *mut ConditionalStack).cast(),
            if equal(n.function_getter) {
                c"endfunction".as_ptr().cast()
            } else {
                ptr::null()
            },
            n.exceptions,
        );
        if *ex.try_level == 0 {
            if *ex.thrown {
                reovim_handle_did_throw(parser.normal);
            } else if *ex.interrupted || (*ex.errors != 0 && *ex.force_abort) {
                *life.suppress = true;
            }
        }
        if *ex.thrown {
            *ex.rethrow = true;
        }
        if (equal(h.source_getter)
            && *exec.nesting > crate::runtime::lines::reovim_source_level(real_cookie))
            || (equal(n.function_getter) && *exec.nesting > (h.func_level)(real_cookie) + 1)
        {
            if !*ex.thrown {
                *n.check_stack = true;
            }
        } else {
            if equal(n.function_getter) {
                *exec.nesting -= 1;
            }
            if (equal(h.source_getter) || equal(n.function_getter))
                && *exec.nesting < *h.debug_level
            {
                super::ex_docmd_retired::reovim_commandline_debug(commandline_error_text(
                    if equal(h.source_getter) { 5 } else { 6 },
                ));
            }
        }
        if flags & 0x10 != 0 {
            reovim_restore_debug(&mut saved_debug, parser.normal);
        }
        *ex.messages = saved_messages;
        let mut silent = stack.silent_states;
        while !silent.is_null() {
            let next = (*silent).next;
            reovim_xfree(silent.cast(), lh.allocation);
            silent = next;
        }
        if did_inc {
            *h.redraw_disabled -= 1;
            *h.no_wait -= 1;
            *n.scroll = 0;
            if result == 0 || (*h.did_endif && *lh.key_typed && *ex.errors == 0) {
                *h.need_wait = false;
                *h.did_any = false;
            } else if *h.need_wait {
                *n.did_out |= output_before;
                (h.wait_return)(0);
            }
        }
        if did_block {
            super::ex_docmd_retired::ui_ext_cmdline_block_leave();
        }
        *h.did_endif = false;
        reovim_do_cmdline_end(n.services);
        result
    }
}
crate::foundations::layout!(
    reovim_commandline_host_layout,
    CommandlineHost {
        execution,
        cleanup,
        source_getter,
        loop_getter,
        recursive,
        interrupted,
        did_endif,
        redraw_disabled,
        no_wait,
        need_wait,
        did_any,
        debug_tick,
        debug_level,
        repeat,
        last,
        new_last,
        func_level,
        func_name,
        func_breakpoint,
        find_breakpoint,
        breakpoint,
        wait_return
    }
);

pub(crate) unsafe fn do_cmdline(
    cmdline: *mut u8,
    getter: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe {
        reovim_do_cmdline(
            cmdline,
            getter,
            cookie,
            flags,
            crate::host_tables::commandline(),
        )
    }
}

pub(crate) unsafe fn source_getter() -> *const c_void {
    unsafe { (*crate::host_tables::commandline()).source_getter }
}

pub(crate) unsafe fn source_getter_fn() -> Getter {
    unsafe { mem::transmute::<*const c_void, Getter>(source_getter()) }
}
