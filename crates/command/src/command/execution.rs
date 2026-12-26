//! One-command execution composes Rust parsing, range, argument and dispatch controllers.
use super::{
    arguments::*, dispatch::*, filename::*, lookup::*, normal::reovim_ex_profile_command,
    operations::cursor, parser::*, ranges::*,
};
use crate::command::ex_docmd_retired::dispatch_native;
use crate::command::ex_docmd_retired::normal_native;
use crate::ex_eval::retired::{exc as ex_exc, life as ex_life};
use crate::value::abi_types::SourceSlot;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    ex_eval::{
        cleanup::reovim_do_throw,
        conditionals::{ConditionalStack, flag},
        lifecycle::{reovim_do_errthrow, reovim_do_intthrow},
        pending::Return,
        reovim_aborting,
    },
    text::reovim_text_skipwhite,
};
use core::{ffi::c_void, ptr};
use reovim_base::line_source::{LineSource, SourceKind};
use reovim_features::ex_command::ExCommand;
fn error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"E464: Ambiguous use of user-defined command"
            .as_ptr()
            .cast(),
        1 => c"E492: Not an editor command".as_ptr().cast(),
        2 => c"E48: Not allowed in sandbox".as_ptr().cast(),
        3 => c"E21: Cannot make changes, 'modifiable' is off"
            .as_ptr()
            .cast(),
        4 => c"E11: Invalid in command-line window; <CR> executes, CTRL-C quits"
            .as_ptr()
            .cast(),
        5 => c"E481: No range allowed".as_ptr().cast(),
        6 => c"E477: No ! allowed".as_ptr().cast(),
        7 => c"E493: Backwards range given".as_ptr().cast(),
        8 => c"E474: Invalid argument".as_ptr().cast(),
        9 => c"E494: Use w or w>>".as_ptr().cast(),
        _ => c"E471: Argument required".as_ptr().cast(),
    }
}
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_command_execution_ids[i]
}
// Native globals formerly reached through ExecutionHost; casts match the retired initializer.
/// Copy `source` bytes into NUL-terminated `dst`, truncating to `dst.len() - 1`.
fn copy_error_bytes(source: &[u8], dst: &mut [u8]) {
    if dst.is_empty() {
        return;
    }
    let count = source.len().min(dst.len() - 1);
    dst[..count].copy_from_slice(&source[..count]);
    dst[count] = 0;
}
/// The frame every Ex command runs in, whether `do_one_cmd` dispatches it or it is one
/// statement of a compiled function body: one more `ex_nesting_level`, and the `@` register
/// execution state put back when it ends, so a `getchar()`/`input()` inside the command
/// cannot end the register that is running it.
#[must_use = "a CommandFrame must be left with `leave`"]
pub(crate) struct CommandFrame {
    reg_exec: reovim_base::editor_globals::RegExecState,
}

impl CommandFrame {
    pub(crate) fn enter() -> Self {
        reovim_base::editor_globals::add_ex_nesting_level(1);
        Self {
            reg_exec: reovim_base::editor_globals::reg_exec_state(),
        }
    }

    pub(crate) fn leave(self) {
        reovim_base::editor_globals::restore_reg_exec_state(self.reg_exec);
        reovim_base::editor_globals::add_ex_nesting_level(-1);
    }
}

/// # Safety
/// `*line_end` is the NUL that ends `*cmdline`; it is left as the end of the returned command, or null
/// when that is not known. The caller frees `*cmdline`, and also what the command replaced it with.
/// Command bytes and Native globals remain live throughout synchronous callbacks; modifiers are copied as raw bytes to preserve inactive capture storage.
pub(super) unsafe fn reovim_do_one_cmd(
    cmdline: *mut *mut u8,
    line_end: &mut *mut u8,
    flags: i32,
    stack: *mut ConditionalStack,
    source: Option<&dyn LineSource>,
) -> *mut u8 {
    unsafe {
        let frame = CommandFrame::enter();
        let mut e = crate::value::abi_types::Exarg::new();
        e.line1 = 1;
        e.line2 = 1;
        if *super::lifecycle::quit_more() != 0
            && !matches!(
                source.map(LineSource::kind),
                Some(SourceKind::Function | SourceKind::Autocommand)
            )
        {
            *super::lifecycle::quit_more() -= 1;
        }
        let mut saved_mods = super::ex_docmd_retired::empty_native_modifiers();
        ptr::copy_nonoverlapping(dispatch_native::modifiers(), &raw mut saved_mods, 1);
        let mut error: *const u8 = ptr::null();
        // The end of the next command when the argument is cut off from it.
        let mut rest_end: *mut u8 = ptr::null_mut();
        'command: {
            if **cmdline == b'#' && *(*cmdline).add(1) == b'!' {
                break 'command;
            }
            e.cmd = *cmdline;
            e.cmdlinep = cmdline;
            e.line_end = *line_end;
            e.line_kept = *cmdline;
            e.source = SourceSlot::lend(&source);
            e.cstack = stack.cast();
            ptr::write_bytes(dispatch_native::modifiers(), 0, 1);
            let mut mods = None;
            let parsed = reovim_parse_modifiers(&mut ExCommand::new(&mut e), &mut mods, false);
            if let Some(mods) = mods {
                mods.store(&mut *dispatch_native::modifiers());
            }
            if parsed != Ok(true) {
                if let Err(Some(text)) = parsed {
                    error = text.as_ptr().cast();
                }
                break 'command;
            }
            reovim_apply_cmdmod(dispatch_native::modifiers());
            let after_modifier = e.cmd;
            e.skip = (reovim_base::editor_globals::did_emsg() != 0
                || reovim_base::editor_globals::got_int()
                || reovim_base::editor_globals::did_throw()
                || (*stack).top().is_some_and(|level| !level.is(flag::ACTIVE)))
                as i32;
            let start = e.cmd;
            let after_name = reovim_cmd_after_range(&mut ExCommand::new(&mut e));
            let mut tail = after_name.map_or(ptr::null_mut(), |after| start.add(after));
            reovim_ex_profile_command(&e, &*stack, source);
            if !reovim_base::editor_globals::exiting() {
                super::ex_docmd_retired::dbg_check_breakpoint(&*(&raw const e).cast());
            }
            if e.skip == 0 && reovim_base::editor_globals::got_int() {
                e.skip = 1;
                reovim_do_intthrow(&mut *stack);
            }
            let after = || after_name.map(|at| &e.command_text().to_bytes()[at..]);
            if let Some(domain) = reovim_cmd_address_domain(e.cmdidx, after) {
                e.addr_type = domain;
            }
            if let Err(text) = reovim_parse_address(&mut ExCommand::new(&mut e), false) {
                if let Some(text) = text {
                    error = text.as_ptr().cast();
                }
                break 'command;
            }
            e.cmd = super::colon_white(e.cmd, true);
            if *e.cmd == 0 || *e.cmd == b'"' {
                if e.skip == 0 {
                    error = reovim_range_without_command(&mut ExCommand::new(&mut e));
                }
                break 'command;
            }
            e.nextcmd = reovim_cmd_check_nextcmd(e.cmd);
            if !e.nextcmd.is_null() {
                if e.skip == 0 {
                    error = reovim_range_without_command(&mut ExCommand::new(&mut e));
                }
                break 'command;
            }
            if !tail.is_null()
                && e.cmdidx == super::lookup::count()
                && e.skip == 0
                && (*e.cmd).is_ascii_uppercase()
                && crate::autocmd::dispatch::direct::has_event(id(15))
            {
                let mut end = e.cmd;
                while (*end).is_ascii_alphanumeric() {
                    end = end.add(1);
                }
                let name =
                    reovim_xmemdupz(e.cmd.cast(), end.offset_from(e.cmd) as usize).cast::<u8>();
                let result = i32::from(crate::autocmd::apply_autocmds(
                    id(15),
                    name,
                    name,
                    true,
                    ptr::null_mut(),
                ));
                reovim_xfree(name.cast());
                tail = if result != 0 && !reovim_aborting() {
                    let mut command = ExCommand::new(&mut e);
                    reovim_cmd_find_ex_command(command.cmd())
                        .store(&mut command)
                        .map_or(ptr::null_mut(), |length| e.cmd.add(length))
                } else {
                    e.cmd
                };
            }
            if tail.is_null() {
                if e.skip == 0 {
                    error = error_text(0);
                }
                break 'command;
            }
            if e.cmdidx == super::lookup::count() {
                if e.skip == 0 {
                    let io_buf = core::slice::from_raw_parts_mut(
                        crate::command::ex_docmd_retired::filename_native::io(),
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    );
                    copy_error_bytes(
                        core::ffi::CStr::from_ptr(error_text(1).cast()).to_bytes(),
                        io_buf,
                    );
                    let name = if after_modifier.is_null() {
                        *cmdline
                    } else {
                        after_modifier
                    };
                    if flags & id(0) == 0 {
                        reovim_append_command(name);
                    }
                    error = crate::command::ex_docmd_retired::filename_native::io();
                    reovim_base::editor_globals::set_did_emsg_syntax(true);
                    reovim_verify_command(core::ffi::CStr::from_ptr(name.cast()).to_bytes());
                }
                break 'command;
            }
            let ni = reovim_cmd_is_ni(e.cmdidx);
            let bang = should_parse_bang(e.cmdidx, *tail);
            e.forceit = i32::from(bang);
            if bang {
                tail = tail.add(1);
            }
            if e.cmdidx >= 0 {
                e.argt = super::lookup::commands()[e.cmdidx as usize].flags;
            }
            if e.skip == 0 {
                if reovim_base::editor_globals::sandbox() != 0 && e.argt & 0x40000 == 0 {
                    error = error_text(2);
                    break 'command;
                }
                let buffer = super::ranges::live_buffer();
                let terminal = buffer.read(reovim_state::typed_refs::buf::TERMINAL);
                if buffer.modifiable() == 0
                    && e.argt & 0x100000 != 0
                    && !(!terminal.is_null() && (e.cmdidx == id(1) || e.cmdidx == id(2)))
                {
                    error = error_text(3);
                    break 'command;
                }
                if e.cmdidx >= 0 {
                    if reovim_base::editor_globals::cmdwin_type() != 0 && e.argt & 0x80000 == 0 {
                        error = error_text(4);
                        break 'command;
                    }
                    if dispatch_native::text_locked() && e.argt & 0x1000000 == 0 {
                        error = crate::command::ex_docmd_retired::reovim_dispatch_locked_message();
                        break 'command;
                    }
                }
                if e.argt & 0x80000 == 0
                    && e.cmdidx != id(3)
                    && e.cmdidx != id(4)
                    && e.cmdidx != id(5)
                    && e.cmdidx >= 0
                    && dispatch_native::buffer_locked()
                {
                    break 'command;
                }
                if !ni && e.argt & 1 == 0 && e.addr_count > 0 {
                    error = error_text(5);
                    break 'command;
                }
            }
            if !ni && e.argt & 2 == 0 && e.forceit != 0 {
                error = error_text(6);
                break 'command;
            }
            if e.skip == 0 && !ni && e.argt & 1 != 0 {
                if reovim_base::editor_globals::global_busy() == 0 && e.line1 > e.line2 {
                    if reovim_base::editor_globals::msg_silent() == 0 {
                        if flags & id(0) != 0 || reovim_base::editor_globals::exmode_active() {
                            error = error_text(7);
                            break 'command;
                        }
                        if super::ex_docmd_retired::reovim_command_execution_ask() != b'y' as i32 {
                            break 'command;
                        }
                    }
                    core::mem::swap(&mut e.line1, &mut e.line2);
                }
                error = reovim_cmd_invalid_range(&e);
                if !error.is_null() {
                    break 'command;
                }
            }
            if AddrDomain::from_raw(e.addr_type) == Some(AddrDomain::Other) && e.addr_count == 0 {
                e.line2 = 1;
            }
            reovim_cmd_correct_range(&mut e);
            if (e.argt & 0x40 != 0 || e.addr_count >= 2)
                && reovim_base::editor_globals::global_busy() == 0
                && AddrDomain::from_raw(e.addr_type) == Some(AddrDomain::Lines)
            {
                crate::fold::has_folding(
                    super::ranges::live_window(),
                    e.line1,
                    Some(&mut e.line1),
                    None,
                );
                crate::fold::has_folding(
                    super::ranges::live_window(),
                    e.line2,
                    None,
                    Some(&mut e.line2),
                );
            }
            if super::filename::may_run_program(e.cmdidx) {
                tail = reovim_replace_makeprg(&mut e, tail, cmdline);
            }
            if tail.is_null() {
                break 'command;
            }
            e.arg = if e.cmdidx == id(6) {
                tail
            } else {
                reovim_text_skipwhite(tail)
            };
            if e.cmdidx == id(5) && *e.arg != 0 && dispatch_native::buffer_locked() {
                break 'command;
            }
            if e.argt & 0x20000 != 0 {
                while *e.arg == b'+' && *e.arg.add(1) == b'+' {
                    if reovim_cmd_getargopt((&mut e as *mut Exarg).cast()) == 0 && !ni {
                        error = error_text(8);
                        break 'command;
                    }
                }
            }
            if e.cmdidx == id(7) || e.cmdidx == id(8) {
                if *e.arg == b'>' {
                    e.arg = e.arg.add(1);
                    if *e.arg != b'>' {
                        error = error_text(9);
                        break 'command;
                    }
                    e.arg = reovim_text_skipwhite(e.arg.add(1));
                    e.append = 1;
                } else if *e.arg == b'!' && e.cmdidx == id(7) {
                    e.arg = e.arg.add(1);
                    e.usefilter = 1;
                }
            } else if e.cmdidx == id(9) {
                if e.forceit != 0 {
                    e.usefilter = 1;
                    e.forceit = 0;
                } else if *e.arg == b'!' {
                    e.arg = e.arg.add(1);
                    e.usefilter = 1;
                }
            } else if e.cmdidx == id(10) || e.cmdidx == id(11) {
                e.amount = 1;
                while *e.arg == *e.cmd {
                    e.arg = e.arg.add(1);
                    e.amount += 1;
                }
                e.arg = reovim_text_skipwhite(e.arg);
            }
            if e.argt & 0x4000 != 0 && e.usefilter == 0 {
                e.do_ecmd_cmd = reovim_cmd_getargcmd(&mut e.arg);
                if !e.do_ecmd_cmd.is_null() {
                    e.line_end = ptr::null_mut();
                }
            }
            if e.argt & 0x100 != 0 && e.usefilter == 0 {
                rest_end = reovim_separate_nextcmd(&mut ExCommand::new(&mut e));
            } else if e.cmdidx == id(6) || (12..15).any(|i| e.cmdidx == id(i)) || e.usefilter != 0 {
                let mut s = e.arg;
                while *s != 0 {
                    if *s == b'\\' && *s.add(1) == b'\n' {
                        super::filename::drop_byte(&mut e, s);
                    } else if *s == b'\n' {
                        e.nextcmd = s.add(1);
                        *s = 0;
                        rest_end = core::mem::replace(&mut e.line_end, ptr::null_mut());
                        break;
                    }
                    s = s.add(1);
                }
            }
            if e.argt & 0x20 != 0 && e.addr_count == 0 {
                reovim_cmd_all_range(&mut e);
            }
            reovim_cmd_parse_register(&mut ExCommand::new(&mut e));
            if let Err(text) = reovim_cmd_parse_count(&mut ExCommand::new(&mut e), true) {
                error = text;
                break 'command;
            }
            if e.argt & 0x200000 != 0 {
                reovim_cmd_get_flags(&mut ExCommand::new(&mut e));
            }
            if !ni
                && e.argt & 4 == 0
                && *e.arg != 0
                && *e.arg != b'"'
                && (*e.arg != b'|' || e.argt & 0x100 == 0)
            {
                error = super::services::reovim_ex_errmsg(
                    c"E488: Trailing characters: %s".as_ptr().cast(),
                    e.arg,
                );
                break 'command;
            }
            if !ni && e.argt & 0x80 != 0 && *e.arg == 0 {
                error = error_text(10);
                break 'command;
            }
            if reovim_skip_command(&e) {
                break 'command;
            }
            let mut result = 0;
            if reovim_execute_cmd_body(&mut result, &mut ExCommand::new(&mut e), &mut error, false)
                == 0
            {
                break 'command;
            }
            if reovim_base::editor_globals::need_rethrow() {
                reovim_do_throw(&mut *stack);
            } else if reovim_base::editor_globals::check_cstack() {
                let body = source.and_then(LineSource::body);
                if body.is_some_and(|body| body.is_script() && body.state.finished.get()) {
                    super::ex_docmd_retired::do_finish(&mut ExCommand::new(&mut e), true);
                } else if body.is_some_and(|body| body.is_function())
                    && super::ex_docmd_retired::current_func_returned()
                {
                    super::ex_docmd_retired::do_return(&mut *stack, Return::Again);
                }
            }
            reovim_base::editor_globals::set_need_rethrow(false);
            reovim_base::editor_globals::set_check_cstack(false);
        }
        let position = cursor();
        if (*position).line == 0 {
            (*position).line = 1;
            (*position).col = 0;
        }
        if !error.is_null() && *error != 0 && reovim_base::editor_globals::did_emsg() == 0 {
            if flags & id(0) != 0 {
                if error != crate::command::ex_docmd_retired::filename_native::io() {
                    let io_buf = core::slice::from_raw_parts_mut(
                        crate::command::ex_docmd_retired::filename_native::io(),
                        crate::command::ex_docmd_retired::filename_native::IO_SIZE,
                    );
                    copy_error_bytes(core::ffi::CStr::from_ptr(error.cast()).to_bytes(), io_buf);
                    error = crate::command::ex_docmd_retired::filename_native::io();
                }
                reovim_append_command(*e.cmdlinep);
            }
            crate::message::emsg_cstr(core::ffi::CStr::from_ptr(error.cast()));
        }
        reovim_do_errthrow(
            Some(&mut *stack),
            if e.cmdidx != super::lookup::count() && e.cmdidx >= 0 {
                super::lookup::commands()[e.cmdidx as usize]
                    .name
                    .as_ptr()
                    .cast()
            } else {
                ptr::null()
            },
        );
        reovim_undo_cmdmod(dispatch_native::modifiers());
        ptr::copy_nonoverlapping(&raw const saved_mods, dispatch_native::modifiers(), 1);
        if !e.nextcmd.is_null() && *e.nextcmd == 0 {
            e.nextcmd = ptr::null_mut();
        }
        if rest_end.is_null() {
            rest_end = e.line_end;
        }
        *line_end = if *cmdline == e.line_kept && (*cmdline..=rest_end).contains(&e.nextcmd) {
            rest_end
        } else {
            ptr::null_mut()
        };
        frame.leave();
        reovim_xfree(e.cmdline_tofree.cast());
        e.nextcmd
    }
}
