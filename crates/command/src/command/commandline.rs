//! Command-line loops, conditional unwinding and error environments remain in Rust.
use super::{
    execution::reovim_do_one_cmd,
    lines::{Cookie, Getter, StoredLine, reovim_cmd_getline_cookie, reovim_cmd_getline_equal},
    normal::{
        DebugState, reovim_handle_did_throw, reovim_restore_debug, reovim_save_debug,
        reovim_verbose_command,
    },
    services::{reovim_do_cmdline_end, reovim_do_cmdline_start},
};
use crate::command::ex_docmd_retired::{commandline_native, normal_native};
use crate::ex_eval::retired::{exc as ex_exc, life as ex_life};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    ex_eval::{
        Message, RewindTarget,
        cleanup::{ConditionalStack, reovim_cleanup_conditionals},
        has_loop_cmd,
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        pending::{Held, reovim_report_make_pending},
        reovim_aborting, rewind_conditionals,
    },
    garray::string_len,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
fn commandline_error_text(kind: i32) -> &'static CStr {
    match kind {
        0 => c"E169: Command too recursive",
        1 => c"E600: Missing :endtry",
        2 => c"E170: Missing :endwhile",
        3 => c"E170: Missing :endfor",
        4 => c"E171: Missing :endif",
        5 => c"End of sourced file",
        _ => c"End of function",
    }
}
/// The line whose commands run now. They write into it, and may put another allocation in its place.
struct WorkingLine {
    text: *mut u8,
    /// The size of the allocation when it is known; a line of a loop goes where the last one was.
    capacity: usize,
    in_use: bool,
}
impl WorkingLine {
    const NONE: Self = Self {
        text: ptr::null_mut(),
        capacity: 0,
        in_use: false,
    };
    /// Puts a copy of `line` here, and returns its start and the NUL that ends it.
    fn hold(&mut self, line: &CStr) -> (*mut u8, *mut u8) {
        let line = line.to_bytes_with_nul();
        // SAFETY: `text` is this line's own allocation of `capacity` bytes, and `line` lies outside it.
        unsafe {
            if self.capacity < line.len() {
                reovim_xfree(self.text.cast());
                self.text = reovim_xmalloc(line.len()).cast();
                self.capacity = line.len();
            }
            ptr::copy_nonoverlapping(line.as_ptr(), self.text, line.len());
            self.in_use = true;
            (self.text, self.text.add(line.len() - 1))
        }
    }
    /// Takes over the `xmalloc` allocation `text` when it is not the one held already.
    fn adopt(&mut self, text: *mut u8) {
        if text != self.text {
            *self = Self { text, ..Self::NONE };
        }
        self.in_use = true;
    }
}
impl Drop for WorkingLine {
    fn drop(&mut self) {
        // SAFETY: The allocation is this line's own.
        unsafe { reovim_xfree(self.text.cast()) };
    }
}
/// # Safety
/// Native command/error globals and callback cookies remain live; every stack/cookie passed to a recursive callback has function scope lifetime.
pub unsafe fn reovim_do_cmdline(
    cmdline: *mut u8,
    getter: Option<Getter>,
    cookie: *mut c_void,
    flags: i32,
) -> i32 {
    // SAFETY: Caller satisfies `reovim_do_cmdline` invariants; main-thread globals are live.
    unsafe {
        let mut copy = WorkingLine::NONE;
        let mut used_getter = false;
        let mut output_before = false;
        let mut count = 0;
        let mut did_inc = false;
        let mut did_block = false;
        let mut result = 1;
        let mut stack = ConditionalStack::default();
        let mut lines: Vec<StoredLine> = Vec::new();
        let mut current_line = 0;
        let mut name = ptr::null_mut();
        let mut breakpoint = ptr::null_mut();
        let mut debug_tick = ptr::null_mut();
        let mut saved_debug = DebugState::default();
        let mut private_messages: *mut Message = ptr::null_mut();
        let mut loop_cookie = Cookie::default();
        let saved_messages = *ex_exc::messages();
        *ex_exc::messages() = &mut private_messages;
        if reovim_do_cmdline_start() == 0 {
            crate::message::emsg_cstr(commandline_error_text(0));
            reovim_do_errthrow(ptr::null_mut(), ptr::null());
            *ex_exc::messages() = saved_messages;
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
                    if self.inc_nesting {
                        reovim_base::editor_globals::add_ex_nesting_level(-1);
                    }
                    if self.restore_debug {
                        reovim_restore_debug(self.saved_debug);
                    }
                    if !(*self.private_messages).is_null() {
                        crate::ex_eval::reovim_free_global_msglist();
                    }
                    *ex_exc::messages() = self.saved_messages;
                    let mut silent = (*self.stack).silent_states;
                    while !silent.is_null() {
                        let next = (*silent).next;
                        reovim_xfree(silent.cast());
                        silent = next;
                    }
                    if *self.did_inc {
                        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
                        reovim_base::editor_globals::adjust_no_wait_return(-1);
                        reovim_base::editor_globals::set_msg_scroll(0);
                    }
                    if *self.did_block {
                        super::ex_docmd_retired::ui_ext_cmdline_block_leave();
                    }
                    reovim_base::editor_globals::set_did_endif(false);
                    reovim_do_cmdline_end();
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
            armed: true,
        };
        let raw = getter.map_or(ptr::null(), |g| g as *const c_void);
        let real_cookie = reovim_cmd_getline_cookie(raw, cookie);
        let equal = |wanted| reovim_cmd_getline_equal(raw, cookie, wanted);
        let mut is_function = equal(normal_native::function_getter());
        if is_function
            && reovim_base::editor_globals::ex_nesting_level()
                == super::ex_docmd_retired::func_level(real_cookie)
        {
            reovim_base::editor_globals::add_ex_nesting_level(1);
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
            reovim_base::editor_globals::set_force_abort(false);
            reovim_base::editor_globals::set_suppress_errthrow(false);
        }
        if flags & 0x10 != 0 {
            reovim_save_debug(&mut saved_debug);
            cmdline_cleanup.restore_debug = true;
        }
        let initial_try = reovim_base::editor_globals::trylevel();
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_did_emsg(0);
        let ex_getter = normal_native::ex_getter().map_or(ptr::null(), |g| g as *const c_void);
        if flags & 8 == 0 && !equal(ex_getter) {
            reovim_base::editor_globals::set_key_typed(false);
        }
        // `next` is the rest of the line `copy` has in use; it ends at `line_end`, null when not known.
        let mut next = cmdline;
        let mut line_end: *mut u8 = ptr::null_mut();
        loop {
            is_function = equal(normal_native::function_getter());
            if next.is_null()
                && !reovim_base::editor_globals::force_abort()
                && stack.index < 0
                && !(is_function && super::ex_docmd_retired::func_has_abort(real_cookie) != 0)
            {
                reovim_base::editor_globals::set_did_emsg(0);
            }
            if stack.loop_level > 0 && current_line < lines.len() as i32 {
                if is_function {
                    if reovim_base::editor_globals::do_profiling() == *normal_native::ids().add(9) {
                        super::ex_docmd_retired::func_line_end(real_cookie);
                    }
                    if super::ex_docmd_retired::func_has_ended(real_cookie) != 0 {
                        result = 0;
                        break;
                    }
                } else if reovim_base::editor_globals::do_profiling()
                    == *normal_native::ids().add(9)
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
                    && *debug_tick != reovim_base::editor_globals::debug_tick()
                {
                    *breakpoint = commandline_native::find_breakpoint(
                        equal(commandline_native::source_getter()),
                        name,
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    );
                    *debug_tick = reovim_base::editor_globals::debug_tick();
                }
                let stored = &lines[current_line as usize];
                (next, line_end) = copy.hold(stored.text());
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
                    *debug_tick = reovim_base::editor_globals::debug_tick();
                }
                if reovim_base::editor_globals::do_profiling() == *normal_native::ids().add(9) {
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
                        let last = reovim_base::editor_globals::LAST_CMDLINE.get();
                        super::ex_docmd_retired::ui_ext_cmdline_block_append(
                            0,
                            last.as_deref()
                                .map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast()),
                        );
                        did_block = true;
                    }
                    reovim_base::editor_globals::set_msg_didout(true);
                }
                next = if let Some(get) = getter {
                    get(b':' as i32, cookie, indent, true)
                } else {
                    ptr::null_mut()
                };
                if next.is_null() {
                    if reovim_base::editor_globals::key_typed() && flags & 4 == 0 {
                        reovim_base::editor_globals::set_need_wait_return(false);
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
                    reovim_base::editor_globals::REPEAT_CMDLINE.replace(
                        (count == 0).then(|| core::ffi::CStr::from_ptr(next.cast()).to_owned()),
                    );
                }
                copy.adopt(next);
            } else if !copy.in_use {
                (next, line_end) = copy.hold(CStr::from_ptr(next.cast()));
            }
            if line_end.is_null() {
                line_end = next.add(string_len(next));
            }
            let mut before = 0;
            let (command_getter, command_cookie) = if stack.loop_level > 0
                || has_loop_cmd(core::slice::from_raw_parts(
                    next,
                    line_end.offset_from(next) as usize,
                )) {
                loop_cookie.lines = &mut lines;
                loop_cookie.current = current_line;
                loop_cookie.getter = getter;
                loop_cookie.cookie = cookie;
                loop_cookie.repeating = (current_line < lines.len() as i32) as i32;
                if current_line == lines.len() as i32 {
                    lines.push(StoredLine::new(
                        CStr::from_ptr(next.cast()),
                        *super::ex_docmd_retired::reovim_commandline_source_line(),
                    ));
                }
                before = current_line;
                (
                    commandline_native::loop_getter(),
                    (&mut loop_cookie as *mut Cookie).cast(),
                )
            } else {
                (getter, cookie)
            };
            reovim_base::editor_globals::set_did_endif(false);
            let previous_count = count;
            count += 1;
            if previous_count == 0 && flags & 2 == 0 && *commandline_native::recursive() == 0 {
                output_before = reovim_base::editor_globals::msg_didout();
                reovim_base::editor_globals::set_msg_didany(false);
                super::ex_docmd_retired::msg_start();
                reovim_base::editor_globals::set_msg_scroll(1);
                reovim_base::editor_globals::adjust_no_wait_return(1);
                reovim_base::editor_globals::adjust_redrawing_disabled(1);
                did_inc = true;
            }
            if (reovim_base::option_values::VERBOSE.get() >= 15
                && !super::ex_docmd_retired::reovim_commandline_source_name().is_null())
                || reovim_base::option_values::VERBOSE.get() >= 16
            {
                reovim_verbose_command(
                    *super::ex_docmd_retired::reovim_commandline_source_line(),
                    next,
                );
            }
            *commandline_native::recursive() += 1;
            let kept = next;
            let mut line = next;
            next = reovim_do_one_cmd(
                &mut line,
                &mut line_end,
                flags,
                &mut stack,
                command_getter,
                command_cookie,
            );
            if line != kept {
                copy.adopt(line);
            }
            *commandline_native::recursive() -= 1;
            if command_cookie == (&mut loop_cookie as *mut Cookie).cast() {
                current_line = loop_cookie.current;
            }
            if next.is_null() {
                copy.in_use = false;
                line_end = ptr::null_mut();
                if equal(ex_getter)
                    && let Some(new_last) = reovim_base::editor_globals::NEW_LAST_CMDLINE.take()
                {
                    reovim_base::editor_globals::LAST_CMDLINE.replace(Some(new_last));
                }
            } else if line_end.is_null() {
                ptr::copy(next, copy.text, string_len(next) + 1);
                next = copy.text;
            }
            if reovim_base::editor_globals::did_emsg() != 0
                && !reovim_base::editor_globals::force_abort()
                && equal(normal_native::function_getter())
                && super::ex_docmd_retired::func_has_abort(real_cookie) == 0
            {
                reovim_base::editor_globals::set_did_emsg(0);
            }
            if stack.loop_level > 0 {
                current_line += 1;
                if stack.loop_flags & 6 != 0 {
                    stack.loop_flags &= !6;
                    if reovim_base::editor_globals::did_emsg() == 0
                        && !reovim_base::editor_globals::got_int()
                        && !reovim_base::editor_globals::did_throw()
                        && stack.index >= 0
                        && stack.flags[stack.index as usize] & 24 != 0
                        && stack.lines[stack.index as usize] >= 0
                        && stack.flags[stack.index as usize] & 2 != 0
                    {
                        current_line = stack.lines[stack.index as usize];
                        stack.loop_flags |= 1;
                        super::ex_docmd_retired::line_breakcheck();
                        if !breakpoint.is_null() && lines.len() as i32 > current_line {
                            *breakpoint = commandline_native::find_breakpoint(
                                equal(commandline_native::source_getter()),
                                name,
                                lines[current_line as usize].number - 1,
                            );
                            *debug_tick = reovim_base::editor_globals::debug_tick();
                        }
                    } else if stack.index >= 0 {
                        let next_index = stack.index - 1;
                        rewind_conditionals(&mut stack, next_index, RewindTarget::Loop);
                    }
                } else if stack.loop_flags & 1 != 0 {
                    stack.loop_flags &= !1;
                    stack.lines[stack.index as usize] = before;
                }
            }
            if stack.loop_level == 0 {
                if let Some(last) = lines.last() {
                    *super::ex_docmd_retired::reovim_commandline_source_line() = last.number;
                    lines.clear();
                }
                current_line = 0;
            }
            if stack.loop_flags & 8 != 0 {
                stack.loop_flags &= !8;
                let pending = stack.pending[stack.index as usize] as i32 & 7;
                reovim_report_make_pending(if pending & 4 != 0 {
                    Held::Exception(core::ffi::CStr::from_ptr(
                        (*(*ex_exc::current())
                            .cast::<reovim_features::ex_eval::lifecycle::Exception>())
                        .value
                        .cast(),
                    ))
                } else {
                    Held::without_value(pending)
                });
                reovim_base::editor_globals::set_did_emsg(0);
                reovim_base::editor_globals::set_got_int(false);
                reovim_base::editor_globals::set_did_throw(false);
                stack.flags[stack.index as usize] |= 514;
            }
            reovim_base::editor_globals::set_trylevel(initial_try + stack.try_level);
            if reovim_base::editor_globals::trylevel() == 0
                && reovim_base::editor_globals::did_emsg() == 0
                && !reovim_base::editor_globals::got_int()
                && !reovim_base::editor_globals::did_throw()
            {
                reovim_base::editor_globals::set_force_abort(false);
            }
            reovim_do_intthrow((&mut stack as *mut ConditionalStack).cast());
            if ((reovim_base::editor_globals::got_int()
                || (reovim_base::editor_globals::did_emsg() != 0
                    && reovim_base::editor_globals::force_abort())
                || reovim_base::editor_globals::did_throw())
                && stack.try_level == 0)
                || (reovim_base::editor_globals::did_emsg() != 0
                    && (stack.try_level == 0 || reovim_base::editor_globals::did_emsg_syntax())
                    && used_getter
                    && equal(ex_getter))
                || (next.is_null() && stack.index < 0 && flags & 4 == 0)
            {
                break;
            }
        }
        drop(copy);
        reovim_base::editor_globals::set_did_emsg_syntax(false);
        lines.clear();
        if stack.index >= 0 {
            if !reovim_base::editor_globals::got_int()
                && !reovim_base::editor_globals::did_throw()
                && !reovim_aborting()
                && ((equal(commandline_native::source_getter())
                    && !crate::runtime::lines::reovim_source_finished(getter, cookie))
                    || (equal(normal_native::function_getter())
                        && super::ex_docmd_retired::func_has_ended(real_cookie) == 0))
            {
                let active = stack.flags[stack.index as usize];
                crate::message::emsg_cstr(commandline_error_text(if active & 256 != 0 {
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
                let mut index = reovim_cleanup_conditionals(&mut stack, 0, 1);
                if index >= 0 {
                    index -= 1;
                }
                rewind_conditionals(&mut stack, index, RewindTarget::Loop);
                if stack.index < 0 {
                    break;
                }
            }
            reovim_base::editor_globals::set_trylevel(initial_try);
        }
        reovim_do_errthrow(
            (&mut stack as *mut ConditionalStack).cast(),
            if equal(normal_native::function_getter()) {
                c"endfunction".as_ptr().cast()
            } else {
                ptr::null()
            },
        );
        if reovim_base::editor_globals::trylevel() == 0 {
            if reovim_base::editor_globals::did_throw() {
                reovim_handle_did_throw();
            } else if reovim_base::editor_globals::got_int()
                || (reovim_base::editor_globals::did_emsg() != 0
                    && reovim_base::editor_globals::force_abort())
            {
                reovim_base::editor_globals::set_suppress_errthrow(true);
            }
        }
        if reovim_base::editor_globals::did_throw() {
            reovim_base::editor_globals::set_need_rethrow(true);
        }
        if (equal(commandline_native::source_getter())
            && reovim_base::editor_globals::ex_nesting_level()
                > crate::runtime::lines::reovim_source_level(real_cookie))
            || (equal(normal_native::function_getter())
                && reovim_base::editor_globals::ex_nesting_level()
                    > super::ex_docmd_retired::func_level(real_cookie) + 1)
        {
            if !reovim_base::editor_globals::did_throw() {
                reovim_base::editor_globals::set_check_cstack(true);
            }
        } else {
            if equal(normal_native::function_getter()) {
                reovim_base::editor_globals::add_ex_nesting_level(-1);
            }
            if (equal(commandline_native::source_getter())
                || equal(normal_native::function_getter()))
                && reovim_base::editor_globals::ex_nesting_level()
                    < reovim_base::editor_globals::debug_break_level()
            {
                super::ex_docmd_retired::reovim_commandline_debug(
                    commandline_error_text(if equal(commandline_native::source_getter()) {
                        5
                    } else {
                        6
                    })
                    .as_ptr()
                    .cast(),
                );
            }
        }
        cmdline_cleanup.armed = false;
        if flags & 0x10 != 0 {
            reovim_restore_debug(&mut saved_debug);
        }
        *ex_exc::messages() = saved_messages;
        let mut silent = stack.silent_states;
        while !silent.is_null() {
            let next = (*silent).next;
            reovim_xfree(silent.cast());
            silent = next;
        }
        if did_inc {
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            reovim_base::editor_globals::adjust_no_wait_return(-1);
            reovim_base::editor_globals::set_msg_scroll(0);
            if result == 0
                || (reovim_base::editor_globals::did_endif()
                    && reovim_base::editor_globals::key_typed()
                    && reovim_base::editor_globals::did_emsg() == 0)
            {
                reovim_base::editor_globals::set_need_wait_return(false);
                reovim_base::editor_globals::set_msg_didany(false);
            } else if reovim_base::editor_globals::need_wait_return() {
                reovim_base::editor_globals::set_msg_didout(
                    reovim_base::editor_globals::msg_didout() | output_before,
                );
                commandline_native::wait_return(0);
            }
        }
        if did_block {
            super::ex_docmd_retired::ui_ext_cmdline_block_leave();
        }
        reovim_base::editor_globals::set_did_endif(false);
        reovim_do_cmdline_end();
        result
    }
}

pub use self::reovim_do_cmdline as do_cmdline;

pub fn source_getter() -> *const c_void {
    commandline_native::source_getter()
}

pub(crate) fn source_getter_fn() -> Getter {
    // SAFETY: `source_getter()` returns the `Getter` function pointer for sourced scripts.
    unsafe { core::mem::transmute::<*const c_void, Getter>(source_getter()) }
}

/// `do_cmdline`'s shell around a user-function body for the compiled runner (RS-044):
/// the same prologue, per-command exception bookkeeping and epilogue as running the
/// body through `get_func_line`, without fetching or re-parsing lines.
pub(crate) struct CompiledBody {
    private: *mut Message,
    saved_messages: *mut *mut Message,
    initial_try: i32,
    stack: ConditionalStack,
    cookie: *mut c_void,
    entered_nesting: bool,
    /// The frame of the statement between `run_pre` and `run_post`.
    statement: Option<super::execution::CommandFrame>,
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
    /// Main thread; `cookie` is the live `funccall` of the function being run.
    pub(crate) fn begin(cookie: *mut c_void) -> Option<Box<Self>> {
        // SAFETY: Main-thread command/exception globals and `cookie` funccall are valid.
        unsafe {
            // Built where it stays: the conditional stack is more than a kilobyte.
            let mut body = Box::write(
                Box::new_uninit(),
                Self {
                    private: ptr::null_mut(),
                    saved_messages: *ex_exc::messages(),
                    initial_try: 0,
                    stack: ConditionalStack::default(),
                    cookie,
                    entered_nesting: false,
                    statement: None,
                },
            );
            *ex_exc::messages() = &raw mut body.private;
            if reovim_do_cmdline_start() == 0 {
                crate::message::emsg_cstr(commandline_error_text(0));
                reovim_do_errthrow(ptr::null_mut(), ptr::null());
                *ex_exc::messages() = body.saved_messages;
                return None;
            }
            if reovim_base::editor_globals::ex_nesting_level()
                == super::ex_docmd_retired::func_level(cookie)
            {
                reovim_base::editor_globals::add_ex_nesting_level(1);
                body.entered_nesting = true;
            }
            if *commandline_native::recursive() == 0 {
                reovim_base::editor_globals::set_force_abort(false);
                reovim_base::editor_globals::set_suppress_errthrow(false);
            }
            body.initial_try = reovim_base::editor_globals::trylevel();
            reovim_base::editor_globals::set_did_throw(false);
            reovim_base::editor_globals::set_did_emsg(0);
            reovim_base::editor_globals::set_key_typed(false);
            Some(body)
        }
    }

    /// The part of running one statement before it, as `do_one_cmd` would. `run_post`
    /// then applies `do_cmdline`'s per-command rules and returns `true` when the body must
    /// stop or unwind to `:finally`.
    ///
    /// # Safety
    /// Main thread, between `begin` and `end`.
    pub(crate) fn run_pre(&mut self) {
        // SAFETY: Main-thread command recursion counter is initialized.
        unsafe {
            *commandline_native::recursive() += 1;
        }
        self.statement = Some(super::execution::CommandFrame::enter());
    }

    /// The part of `run` after the statement: `name` is the NUL-terminated command name.
    ///
    /// Main thread, right after `run_pre` and the statement.
    pub(crate) fn run_post(&mut self, name: *const u8) -> bool {
        // SAFETY: Main-thread command/exception globals and NUL-terminated `name` are valid.
        unsafe {
            let stack = (&raw mut self.stack).cast::<c_void>();
            if reovim_base::editor_globals::need_rethrow() {
                (ex_life::do_throw())(stack);
            }
            reovim_base::editor_globals::set_need_rethrow(false);
            reovim_base::editor_globals::set_check_cstack(false);
            reovim_do_errthrow(stack, name);
            if let Some(frame) = self.statement.take() {
                frame.leave();
            }
            *commandline_native::recursive() -= 1;
            if reovim_base::editor_globals::did_emsg() != 0
                && !reovim_base::editor_globals::force_abort()
                && super::ex_docmd_retired::func_has_abort(self.cookie) == 0
            {
                reovim_base::editor_globals::set_did_emsg(0);
            }
            reovim_base::editor_globals::set_trylevel(self.initial_try + self.stack.try_level);
            if reovim_base::editor_globals::trylevel() == 0
                && reovim_base::editor_globals::did_emsg() == 0
                && !reovim_base::editor_globals::got_int()
                && !reovim_base::editor_globals::did_throw()
            {
                reovim_base::editor_globals::set_force_abort(false);
            }
            reovim_do_intthrow(stack);
            reovim_base::editor_globals::got_int()
                || (reovim_base::editor_globals::did_emsg() != 0
                    && reovim_base::editor_globals::force_abort())
                || reovim_base::editor_globals::did_throw()
        }
    }

    /// `:try`: errors inside now convert to exceptions.
    pub(crate) fn enter_try(&mut self) {
        self.stack.try_level += 1;
        reovim_base::editor_globals::set_trylevel(self.initial_try + self.stack.try_level);
    }

    /// Entering `:finally`: set the pending state aside so the clause runs clean.
    pub(crate) fn enter_finally(&mut self) -> PendingTry {
        // SAFETY: Main-thread exception globals are initialized.
        unsafe {
            PendingTry {
                errors: reovim_base::editor_globals::take_did_emsg(),
                interrupted: reovim_base::editor_globals::take_got_int(),
                thrown: {
                    let thrown = reovim_base::editor_globals::did_throw();
                    reovim_base::editor_globals::set_did_throw(false);
                    thrown
                },
                exception: *ex_exc::current(),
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
    pub(crate) fn leave_try(&mut self, pending: Option<PendingTry>, resume: bool) -> bool {
        // SAFETY: Main-thread exception globals and `self.stack` are initialized.
        unsafe {
            self.stack.try_level -= 1;
            reovim_base::editor_globals::set_trylevel(self.initial_try + self.stack.try_level);
            if let Some(pending) = pending {
                let own = reovim_base::editor_globals::did_emsg() != 0
                    || reovim_base::editor_globals::got_int()
                    || reovim_base::editor_globals::did_throw();
                if resume && !own {
                    reovim_base::editor_globals::set_did_emsg(pending.errors);
                    reovim_base::editor_globals::set_got_int(pending.interrupted);
                    reovim_base::editor_globals::set_did_throw(pending.thrown);
                    if pending.thrown {
                        *ex_exc::current() = pending.exception;
                    }
                } else if pending.thrown && !pending.exception.is_null() {
                    crate::ex_eval::lifecycle::reovim_discard_exception(
                        pending.exception.cast(),
                        false,
                    );
                }
            }
            reovim_base::editor_globals::got_int()
                || (reovim_base::editor_globals::did_emsg() != 0
                    && reovim_base::editor_globals::force_abort())
                || reovim_base::editor_globals::did_throw()
        }
    }

    /// Epilogue, as at the end of `do_cmdline` for a function body.
    pub(crate) fn end(mut self: Box<Self>) {
        // SAFETY: Main-thread exception globals and `self.stack` are initialized.
        unsafe {
            reovim_base::editor_globals::set_trylevel(self.initial_try);
            reovim_do_errthrow((&raw mut self.stack).cast(), c"endfunction".as_ptr().cast());
            if reovim_base::editor_globals::trylevel() == 0 {
                if reovim_base::editor_globals::did_throw() {
                    reovim_handle_did_throw();
                } else if reovim_base::editor_globals::got_int()
                    || (reovim_base::editor_globals::did_emsg() != 0
                        && reovim_base::editor_globals::force_abort())
                {
                    reovim_base::editor_globals::set_suppress_errthrow(true);
                }
            }
            if reovim_base::editor_globals::did_throw() {
                reovim_base::editor_globals::set_need_rethrow(true);
            }
            if self.entered_nesting {
                reovim_base::editor_globals::add_ex_nesting_level(-1);
            }
            *ex_exc::messages() = self.saved_messages;
            reovim_base::editor_globals::set_did_endif(false);
            reovim_do_cmdline_end();
        }
    }
}
