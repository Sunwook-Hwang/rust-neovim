//! Command-line loops, conditional unwinding and error environments remain in Rust.
use super::{
    execution::reovim_do_one_cmd,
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
use crate::command::ex_docmd_retired::{commandline_native, normal_native};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::{
        Message,
        cleanup::{ConditionalStack, reovim_cleanup_conditionals},
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        pending::reovim_report_make_pending,
        reovim_aborting, reovim_has_loop_cmd, reovim_rewind_conditionals,
    },
    garray::{GArray, clear, string_len},
};
use core::{ffi::c_void, mem, ptr};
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
unsafe fn clear_lines(lines: *mut GArray) {
    unsafe {
        for i in 0..(*lines).len {
            reovim_xfree(
                (*(*lines).data.cast::<StoredLine>().add(i as usize))
                    .line
                    .cast(),
                super::ex_docmd_retired::line_native::allocation(),
            );
        }
        clear(super::ex_docmd_retired::line_native::array(), lines);
    }
}
/// # Safety
/// Native command/error globals and callback cookies remain live; every stack/cookie passed to a recursive callback has function scope lifetime.
pub unsafe extern "C-unwind" fn reovim_do_cmdline(
    cmdline: *mut u8,
    getter: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe {
        let life = &*normal_native::exceptions();
        let ex = &*life.primitive();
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
        let saved_messages = *ex.messages();
        *ex.messages() = &mut private_messages;
        if reovim_do_cmdline_start(normal_native::services()) == 0 {
            (life.error())(commandline_error_text(0));
            reovim_do_errthrow(ptr::null_mut(), ptr::null(), normal_native::exceptions());
            *ex.messages() = saved_messages;
            return 0;
        }
        struct CmdlineCleanup {
            saved_messages: *mut *mut Message,
            private_messages: *mut *mut Message,
            saved_debug: *mut DebugState,
            restore_debug: bool,
            inc_nesting: bool,
            did_inc: *const bool,
            did_block: *const bool,
            stack: *mut ConditionalStack,
            lines: *mut GArray,
            copy: *const *mut u8,
            armed: bool,
        }
        impl Drop for CmdlineCleanup {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                // SAFETY: Unwind-only cleanup restoring global `msg_list` before stack-local
                // `private_messages` leaves scope, and unwinding command nesting/debug/silent state.
                unsafe {
                    let ex = &*(*normal_native::exceptions()).primitive();
                    if self.inc_nesting {
                        *super::execution::nesting() -= 1;
                    }
                    if self.restore_debug {
                        reovim_restore_debug(self.saved_debug);
                    }
                    if !(*self.private_messages).is_null() {
                        crate::ex_eval::reovim_free_global_msglist(
                            (*normal_native::exceptions()).primitive(),
                        );
                    }
                    *ex.messages() = self.saved_messages;
                    clear_lines(self.lines);
                    if !self.copy.is_null() {
                        reovim_xfree(
                            (*self.copy).cast(),
                            super::ex_docmd_retired::line_native::allocation(),
                        );
                    }
                    let mut silent = (*self.stack).silent_states;
                    while !silent.is_null() {
                        let next = (*silent).next;
                        reovim_xfree(
                            silent.cast(),
                            super::ex_docmd_retired::line_native::allocation(),
                        );
                        silent = next;
                    }
                    if *self.did_inc {
                        *commandline_native::redraw_disabled() -= 1;
                        *commandline_native::no_wait() -= 1;
                        *normal_native::scroll() = 0;
                    }
                    if *self.did_block {
                        super::ex_docmd_retired::ui_ext_cmdline_block_leave();
                    }
                    *commandline_native::did_endif() = false;
                    reovim_do_cmdline_end(normal_native::services());
                }
            }
        }
        let mut cmdline_cleanup = CmdlineCleanup {
            saved_messages,
            private_messages: &raw mut private_messages,
            saved_debug: &raw mut saved_debug,
            restore_debug: false,
            inc_nesting: false,
            did_inc: &raw const did_inc,
            did_block: &raw const did_block,
            stack: &raw mut stack,
            lines: &raw mut lines,
            copy: &raw const copy,
            armed: true,
        };
        let raw = getter.map_or(ptr::null(), |g| g as *const c_void);
        let real_cookie = reovim_cmd_getline_cookie(raw, cookie);
        let equal = |wanted| reovim_cmd_getline_equal(raw, cookie, wanted);
        let mut is_function = equal(normal_native::function_getter());
        if is_function
            && *super::execution::nesting() == super::ex_docmd_retired::func_level(real_cookie)
        {
            *super::execution::nesting() += 1;
            cmdline_cleanup.inc_nesting = true;
        }
        if is_function {
            name = super::ex_docmd_retired::func_name(real_cookie);
            breakpoint = super::ex_docmd_retired::func_breakpoint(real_cookie);
            debug_tick = super::ex_docmd_retired::func_dbg_tick(real_cookie);
        } else if equal(commandline_native::source_getter()) {
            name = super::ex_docmd_retired::reovim_commandline_source_name();
            breakpoint = crate::runtime::lines::reovim_source_breakpoint(real_cookie);
            debug_tick = crate::runtime::lines::reovim_source_dbg_tick(real_cookie);
        }
        if *commandline_native::recursive() == 0 {
            *ex.force_abort() = false;
            *life.suppress() = false;
        }
        if flags & 0x10 != 0 {
            reovim_save_debug(&mut saved_debug);
            cmdline_cleanup.restore_debug = true;
        }
        let initial_try = *ex.try_level();
        *ex.thrown() = false;
        *ex.errors() = 0;
        let ex_getter = normal_native::ex_getter().map_or(ptr::null(), |g| g as *const c_void);
        if flags & 8 == 0 && !equal(ex_getter) {
            *super::ex_docmd_retired::line_native::key_typed() = false;
        }
        let mut next = cmdline;
        loop {
            is_function = equal(normal_native::function_getter());
            if next.is_null()
                && !*ex.force_abort()
                && stack.index < 0
                && !(is_function && super::ex_docmd_retired::func_has_abort(real_cookie) != 0)
            {
                *ex.errors() = 0;
            }
            if stack.loop_level > 0 && current_line < lines.len {
                reovim_xfree(
                    copy.cast(),
                    super::ex_docmd_retired::line_native::allocation(),
                );
                copy = ptr::null_mut();
                if is_function {
                    if *normal_native::profiling() == *normal_native::ids().add(9) {
                        super::ex_docmd_retired::func_line_end(real_cookie);
                    }
                    if super::ex_docmd_retired::func_has_ended(real_cookie) != 0 {
                        result = 0;
                        break;
                    }
                } else if *normal_native::profiling() == *normal_native::ids().add(9)
                    && equal(commandline_native::source_getter())
                {
                    super::ex_docmd_retired::script_line_end();
                }
                if crate::runtime::lines::reovim_source_finished(getter, cookie) {
                    result = 0;
                    break;
                }
                if !breakpoint.is_null()
                    && !debug_tick.is_null()
                    && *debug_tick != *commandline_native::debug_tick()
                {
                    *breakpoint = commandline_native::find_breakpoint(
                        equal(commandline_native::source_getter()),
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *debug_tick = *commandline_native::debug_tick();
                }
                let stored = &*lines.data.cast::<StoredLine>().add(current_line as usize);
                next = stored.line;
                *super::ex_docmd_retired::reovim_commandline_source_line() = stored.number;
                if !breakpoint.is_null()
                    && *breakpoint != 0
                    && *breakpoint <= *super::ex_docmd_retired::reovim_commandline_source_line()
                {
                    commandline_native::breakpoint(
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *breakpoint = commandline_native::find_breakpoint(
                        equal(commandline_native::source_getter()),
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *debug_tick = *commandline_native::debug_tick();
                }
                if *normal_native::profiling() == *normal_native::ids().add(9) {
                    if is_function {
                        super::ex_docmd_retired::func_line_start(real_cookie);
                    } else if equal(commandline_native::source_getter()) {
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
                        super::ex_docmd_retired::ui_ext_cmdline_block_append(
                            0,
                            *commandline_native::last(),
                        );
                        did_block = true;
                    }
                    *normal_native::did_out() = true;
                }
                next = if let Some(get) = getter {
                    get(b':' as i32, cookie, indent, true)
                } else {
                    ptr::null_mut()
                };
                if next.is_null() {
                    if *super::ex_docmd_retired::line_native::key_typed() && flags & 4 == 0 {
                        *commandline_native::need_wait() = false;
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
                    reovim_xfree(
                        (*commandline_native::repeat()).cast(),
                        super::ex_docmd_retired::line_native::allocation(),
                    );
                    *commandline_native::repeat() = if count == 0 {
                        reovim_xstrdup(next, super::ex_docmd_retired::line_native::allocation())
                    } else {
                        ptr::null_mut()
                    };
                }
            } else if copy.is_null() {
                next = reovim_xstrdup(next, super::ex_docmd_retired::line_native::allocation());
            }
            copy = next;
            let mut before = 0;
            let (command_getter, command_cookie) =
                if stack.loop_level > 0 || reovim_has_loop_cmd(next, life.primitive()) {
                    loop_cookie.lines = &mut lines;
                    loop_cookie.current = current_line;
                    loop_cookie.getter = getter;
                    loop_cookie.cookie = cookie;
                    loop_cookie.repeating = (current_line < lines.len) as i32;
                    if current_line == lines.len {
                        reovim_cmd_store_line(&mut lines, next);
                    }
                    before = current_line;
                    (
                        commandline_native::loop_getter(),
                        (&mut loop_cookie as *mut Cookie).cast(),
                    )
                } else {
                    (getter, cookie)
                };
            *commandline_native::did_endif() = false;
            let previous_count = count;
            count += 1;
            if previous_count == 0 && flags & 2 == 0 && *commandline_native::recursive() == 0 {
                output_before = *normal_native::did_out();
                *commandline_native::did_any() = false;
                super::ex_docmd_retired::msg_start();
                *normal_native::scroll() = 1;
                *commandline_native::no_wait() += 1;
                *commandline_native::redraw_disabled() += 1;
                did_inc = true;
            }
            if (*life.verbose() >= 15
                && !super::ex_docmd_retired::reovim_commandline_source_name().is_null())
                || *life.verbose() >= 16
            {
                reovim_verbose_command(
                    *super::ex_docmd_retired::reovim_commandline_source_line(),
                    copy,
                );
            }
            *commandline_native::recursive() += 1;
            next = reovim_do_one_cmd(&mut copy, flags, &mut stack, command_getter, command_cookie);
            *commandline_native::recursive() -= 1;
            if command_cookie == (&mut loop_cookie as *mut Cookie).cast() {
                current_line = loop_cookie.current;
            }
            if next.is_null() {
                reovim_xfree(
                    copy.cast(),
                    super::ex_docmd_retired::line_native::allocation(),
                );
                copy = ptr::null_mut();
                if equal(ex_getter) && !(*commandline_native::new_last()).is_null() {
                    reovim_xfree(
                        (*commandline_native::last()).cast(),
                        super::ex_docmd_retired::line_native::allocation(),
                    );
                    *commandline_native::last() = *commandline_native::new_last();
                    *commandline_native::new_last() = ptr::null_mut();
                }
            } else {
                ptr::copy(next, copy, string_len(next) + 1);
                next = copy;
            }
            if *ex.errors() != 0
                && !*ex.force_abort()
                && equal(normal_native::function_getter())
                && super::ex_docmd_retired::func_has_abort(real_cookie) == 0
            {
                *ex.errors() = 0;
            }
            if stack.loop_level > 0 {
                current_line += 1;
                if stack.loop_flags & 6 != 0 {
                    stack.loop_flags &= !6;
                    if *ex.errors() == 0
                        && !*ex.interrupted()
                        && !*ex.thrown()
                        && stack.index >= 0
                        && stack.flags[stack.index as usize] & 24 != 0
                        && stack.lines[stack.index as usize] >= 0
                        && stack.flags[stack.index as usize] & 2 != 0
                    {
                        current_line = stack.lines[stack.index as usize];
                        stack.loop_flags |= 1;
                        super::ex_docmd_retired::line_breakcheck();
                        if !breakpoint.is_null() && lines.len > current_line {
                            *breakpoint = commandline_native::find_breakpoint(
                                equal(commandline_native::source_getter()),
                                name,
                                (*lines.data.cast::<StoredLine>().add(current_line as usize))
                                    .number
                                    - 1,
                            );
                            *debug_tick = *commandline_native::debug_tick();
                        }
                    } else if stack.index >= 0 {
                        reovim_rewind_conditionals(
                            (&mut stack as *mut ConditionalStack).cast(),
                            stack.index - 1,
                            24,
                            &mut stack.loop_level,
                            life.primitive(),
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
                    clear_lines(&mut lines);
                }
                current_line = 0;
            }
            if stack.loop_flags & 8 != 0 {
                stack.loop_flags &= !8;
                reovim_report_make_pending(
                    stack.pending[stack.index as usize] as i32 & 7,
                    if *ex.thrown() {
                        *ex.current()
                    } else {
                        ptr::null_mut()
                    },
                    (*commandline_native::cleanup()).pending(),
                );
                *ex.errors() = 0;
                *commandline_native::interrupted() = false;
                *ex.thrown() = false;
                stack.flags[stack.index as usize] |= 514;
            }
            *ex.try_level() = initial_try + stack.try_level;
            if *ex.try_level() == 0 && *ex.errors() == 0 && !*ex.interrupted() && !*ex.thrown() {
                *ex.force_abort() = false;
            }
            reovim_do_intthrow(
                (&mut stack as *mut ConditionalStack).cast(),
                normal_native::exceptions(),
            );
            if ((*ex.interrupted() || (*ex.errors() != 0 && *ex.force_abort()) || *ex.thrown())
                && stack.try_level == 0)
                || (*ex.errors() != 0
                    && (stack.try_level == 0 || *super::execution::syntax_error())
                    && used_getter
                    && equal(ex_getter))
                || (next.is_null() && stack.index < 0 && flags & 4 == 0)
            {
                break;
            }
        }
        reovim_xfree(
            copy.cast(),
            super::ex_docmd_retired::line_native::allocation(),
        );
        cmdline_cleanup.copy = ptr::null();
        *super::execution::syntax_error() = false;
        clear_lines(&mut lines);
        if stack.index >= 0 {
            if !*ex.interrupted()
                && !*ex.thrown()
                && !reovim_aborting(life.primitive())
                && ((equal(commandline_native::source_getter())
                    && !crate::runtime::lines::reovim_source_finished(getter, cookie))
                    || (equal(normal_native::function_getter())
                        && super::ex_docmd_retired::func_has_ended(real_cookie) == 0))
            {
                let active = stack.flags[stack.index as usize];
                (life.error())(commandline_error_text(if active & 256 != 0 {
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
                let mut index =
                    reovim_cleanup_conditionals(&mut stack, 0, 1, commandline_native::cleanup());
                if index >= 0 {
                    index -= 1;
                }
                reovim_rewind_conditionals(
                    (&mut stack as *mut ConditionalStack).cast(),
                    index,
                    24,
                    &mut stack.loop_level,
                    life.primitive(),
                );
                if stack.index < 0 {
                    break;
                }
            }
            *ex.try_level() = initial_try;
        }
        reovim_do_errthrow(
            (&mut stack as *mut ConditionalStack).cast(),
            if equal(normal_native::function_getter()) {
                c"endfunction".as_ptr().cast()
            } else {
                ptr::null()
            },
            normal_native::exceptions(),
        );
        if *ex.try_level() == 0 {
            if *ex.thrown() {
                reovim_handle_did_throw();
            } else if *ex.interrupted() || (*ex.errors() != 0 && *ex.force_abort()) {
                *life.suppress() = true;
            }
        }
        if *ex.thrown() {
            *ex.rethrow() = true;
        }
        if (equal(commandline_native::source_getter())
            && *super::execution::nesting()
                > crate::runtime::lines::reovim_source_level(real_cookie))
            || (equal(normal_native::function_getter())
                && *super::execution::nesting()
                    > super::ex_docmd_retired::func_level(real_cookie) + 1)
        {
            if !*ex.thrown() {
                *normal_native::check_stack() = true;
            }
        } else {
            if equal(normal_native::function_getter()) {
                *super::execution::nesting() -= 1;
            }
            if (equal(commandline_native::source_getter())
                || equal(normal_native::function_getter()))
                && *super::execution::nesting() < *commandline_native::debug_level()
            {
                super::ex_docmd_retired::reovim_commandline_debug(commandline_error_text(
                    if equal(commandline_native::source_getter()) {
                        5
                    } else {
                        6
                    },
                ));
            }
        }
        cmdline_cleanup.armed = false;
        if flags & 0x10 != 0 {
            reovim_restore_debug(&mut saved_debug);
        }
        *ex.messages() = saved_messages;
        let mut silent = stack.silent_states;
        while !silent.is_null() {
            let next = (*silent).next;
            reovim_xfree(
                silent.cast(),
                super::ex_docmd_retired::line_native::allocation(),
            );
            silent = next;
        }
        if did_inc {
            *commandline_native::redraw_disabled() -= 1;
            *commandline_native::no_wait() -= 1;
            *normal_native::scroll() = 0;
            if result == 0
                || (*commandline_native::did_endif()
                    && *super::ex_docmd_retired::line_native::key_typed()
                    && *ex.errors() == 0)
            {
                *commandline_native::need_wait() = false;
                *commandline_native::did_any() = false;
            } else if *commandline_native::need_wait() {
                *normal_native::did_out() |= output_before;
                commandline_native::wait_return(0);
            }
        }
        if did_block {
            super::ex_docmd_retired::ui_ext_cmdline_block_leave();
        }
        *commandline_native::did_endif() = false;
        reovim_do_cmdline_end(normal_native::services());
        result
    }
}

pub unsafe fn do_cmdline(
    cmdline: *mut u8,
    getter: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    unsafe { reovim_do_cmdline(cmdline, getter, cookie, flags) }
}

pub(crate) unsafe fn source_getter() -> *const c_void {
    commandline_native::source_getter()
}

pub(crate) unsafe fn source_getter_fn() -> Getter {
    unsafe { mem::transmute::<*const c_void, Getter>(source_getter()) }
}

/// `do_cmdline`'s shell around a user-function body for the compiled runner (RS-044):
/// the same prologue, per-command exception bookkeeping and epilogue as running the
/// body through `get_func_line`, without fetching or re-parsing lines.
pub(crate) struct CompiledBody {
    private: Box<*mut Message>,
    saved_messages: *mut *mut Message,
    initial_try: i32,
    stack: ConditionalStack,
    cookie: *mut c_void,
    entered_nesting: bool,
}

/// Error, interrupt and exception state set aside while a `:finally` clause runs.
pub(crate) struct PendingTry {
    errors: i32,
    interrupted: bool,
    thrown: bool,
    exception: *mut c_void,
}

impl CompiledBody {
    /// Prologue. `None` when the call is too deep (E169 reported, nothing to run).
    ///
    /// # Safety
    /// Main thread; `cookie` is the live `funccall` of the function being run.
    pub(crate) unsafe fn begin(cookie: *mut c_void) -> Option<Self> {
        unsafe {
            let life = &*normal_native::exceptions();
            let ex = &*life.primitive();
            let mut body = Self {
                private: Box::new(ptr::null_mut()),
                saved_messages: *ex.messages(),
                initial_try: 0,
                stack: mem::zeroed(),
                cookie,
                entered_nesting: false,
            };
            body.stack.index = -1;
            *ex.messages() = &mut *body.private;
            if reovim_do_cmdline_start(normal_native::services()) == 0 {
                (life.error())(commandline_error_text(0));
                reovim_do_errthrow(ptr::null_mut(), ptr::null(), normal_native::exceptions());
                *ex.messages() = body.saved_messages;
                return None;
            }
            if *super::execution::nesting() == super::ex_docmd_retired::func_level(cookie) {
                *super::execution::nesting() += 1;
                body.entered_nesting = true;
            }
            if *commandline_native::recursive() == 0 {
                *ex.force_abort() = false;
                *life.suppress() = false;
            }
            body.initial_try = *ex.try_level();
            *ex.thrown() = false;
            *ex.errors() = 0;
            *super::ex_docmd_retired::line_native::key_typed() = false;
            Some(body)
        }
    }

    /// The part of running one statement before it, as `do_one_cmd` would. `run_post`
    /// then applies `do_cmdline`'s per-command rules and returns `true` when the body must
    /// stop or unwind to `:finally`.
    ///
    /// # Safety
    /// Main thread, between `begin` and `end`.
    pub(crate) unsafe fn run_pre(&mut self) {
        unsafe {
            *commandline_native::recursive() += 1;
            *super::execution::nesting() += 1;
        }
    }

    /// The part of `run` after the statement: `name` is the NUL-terminated command name.
    ///
    /// # Safety
    /// Main thread, right after `run_pre` and the statement.
    pub(crate) unsafe fn run_post(&mut self, name: *const u8) -> bool {
        unsafe {
            let life = &*normal_native::exceptions();
            let ex = &*life.primitive();
            let stack = (&raw mut self.stack).cast::<c_void>();
            if *ex.rethrow() {
                (life.do_throw())(stack);
            }
            *ex.rethrow() = false;
            *normal_native::check_stack() = false;
            reovim_do_errthrow(stack, name, normal_native::exceptions());
            *super::execution::nesting() -= 1;
            *commandline_native::recursive() -= 1;
            if *ex.errors() != 0
                && !*ex.force_abort()
                && super::ex_docmd_retired::func_has_abort(self.cookie) == 0
            {
                *ex.errors() = 0;
            }
            *ex.try_level() = self.initial_try + self.stack.try_level;
            if *ex.try_level() == 0 && *ex.errors() == 0 && !*ex.interrupted() && !*ex.thrown() {
                *ex.force_abort() = false;
            }
            reovim_do_intthrow(stack, normal_native::exceptions());
            *ex.interrupted() || (*ex.errors() != 0 && *ex.force_abort()) || *ex.thrown()
        }
    }

    /// `:try`: errors inside now convert to exceptions.
    pub(crate) unsafe fn enter_try(&mut self) {
        unsafe {
            self.stack.try_level += 1;
            *(*(*normal_native::exceptions()).primitive()).try_level() =
                self.initial_try + self.stack.try_level;
        }
    }

    /// Entering `:finally`: set the pending state aside so the clause runs clean.
    pub(crate) unsafe fn enter_finally(&mut self) -> PendingTry {
        unsafe {
            let ex = &*(*normal_native::exceptions()).primitive();
            PendingTry {
                errors: mem::replace(&mut *ex.errors(), 0),
                interrupted: mem::replace(&mut *commandline_native::interrupted(), false),
                thrown: mem::replace(&mut *ex.thrown(), false),
                exception: *ex.current(),
            }
        }
    }

    /// Leaving a `:try` region (errors in its `:finally` were still inside it). At
    /// `:endtry` (`resume`) the pending state comes back unless the clause raised its
    /// own; leaving the clause by `:return`, an error or an exception discards it, as
    /// `cleanup_conditionals` does. Returns `true` when the body must stop.
    ///
    /// # Safety
    /// Main thread, between `begin` and `end`, once per `enter_try`.
    pub(crate) unsafe fn leave_try(&mut self, pending: Option<PendingTry>, resume: bool) -> bool {
        unsafe {
            let life = normal_native::exceptions();
            let ex = &*(*life).primitive();
            self.stack.try_level -= 1;
            *ex.try_level() = self.initial_try + self.stack.try_level;
            if let Some(pending) = pending {
                let own = *ex.errors() != 0 || *ex.interrupted() || *ex.thrown();
                if resume && !own {
                    *ex.errors() = pending.errors;
                    *commandline_native::interrupted() = pending.interrupted;
                    *ex.thrown() = pending.thrown;
                    if pending.thrown {
                        *ex.current() = pending.exception;
                    }
                } else if pending.thrown && !pending.exception.is_null() {
                    crate::ex_eval::lifecycle::reovim_discard_exception(
                        pending.exception.cast(),
                        false,
                        life,
                    );
                }
            }
            *ex.interrupted() || (*ex.errors() != 0 && *ex.force_abort()) || *ex.thrown()
        }
    }

    /// Epilogue, as at the end of `do_cmdline` for a function body.
    pub(crate) unsafe fn end(mut self) {
        unsafe {
            let life = &*normal_native::exceptions();
            let ex = &*life.primitive();
            *ex.try_level() = self.initial_try;
            reovim_do_errthrow(
                (&raw mut self.stack).cast(),
                c"endfunction".as_ptr().cast(),
                normal_native::exceptions(),
            );
            if *ex.try_level() == 0 {
                if *ex.thrown() {
                    reovim_handle_did_throw();
                } else if *ex.interrupted() || (*ex.errors() != 0 && *ex.force_abort()) {
                    *life.suppress() = true;
                }
            }
            if *ex.thrown() {
                *ex.rethrow() = true;
            }
            if self.entered_nesting {
                *super::execution::nesting() -= 1;
            }
            *ex.messages() = self.saved_messages;
            *commandline_native::did_endif() = false;
            reovim_do_cmdline_end(normal_native::services());
        }
    }
}
