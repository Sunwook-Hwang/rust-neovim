//! `:catch`, `:finally` and `:endtry`.
use super::{
    RewindTarget,
    cleanup::{cleanup_conditionals, reovim_do_throw},
    commands::{reovim_ex_break, reovim_ex_continue},
    conditionals::{Conditional, flag, loop_flag, pending},
    current_exception,
    lifecycle::{
        catch_exception, is_current, reovim_discard_current_exception, reovim_do_intthrow,
    },
    missing_end,
    pending::{Held, Return, reovim_report_discard_pending, reovim_report_resume_pending},
    reovim_discard_pending_return,
    retired::{self, CatchPattern},
    rewind_conditionals, set_current_exception,
    upcalls::reovim_upcall_l4e_x_do_return,
};
use crate::ex_command::{ExCommand, InCommandLoop};
use std::{ffi::CString, rc::Rc};

/// The offset of the command after the next `|` or line break of `text`.
fn next_command(text: &[u8]) -> Option<usize> {
    text.iter()
        .position(|byte| matches!(byte, b'|' | b'\n'))
        .map(|at| at + 1)
}

fn ends_command(text: &[u8]) -> bool {
    let first = text.first().copied().unwrap_or(0);
    reovim_base::text::ends_excmd_byte(i32::from(first))
}

fn interrupted_or_thrown() -> bool {
    reovim_base::editor_globals::did_emsg() != 0
        || reovim_base::editor_globals::got_int()
        || reovim_base::editor_globals::did_throw()
}

/// Whether the current exception matches the first `len` bytes of `text`. An error in that pattern
/// shows all of `text`.
fn exception_matches(text: &[u8], len: usize) -> bool {
    let blank_cpo = reovim_base::option_values::CPOPTIONS.blank();
    reovim_base::editor_globals::add_emsg_off(1);
    let compiled = CatchPattern::compile(&text[..len]);
    reovim_base::editor_globals::add_emsg_off(-1);
    drop(blank_cpo);
    let Some(mut compiled) = compiled else {
        retired::invalid_argument(&CString::new(text).unwrap_or_default());
        return false;
    };
    let interrupted = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    let matches = current_exception().is_some_and(|thrown| compiled.matches(thrown.text()));
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() || interrupted);
    matches
}

pub fn reovim_ex_catch(command: &mut ExCommand<'_>) {
    let mut give_up = false;
    let mut skip = false;
    let mut place = 0;
    let stack = command.conditionals();
    if stack.try_level <= 0 || stack.is_empty() {
        command.set_error(c"E603: :catch without :try");
        give_up = true;
    } else {
        place = stack.innermost_try().unwrap_or(0);
        let open = stack
            .top()
            .filter(|level| !level.is(flag::TRY))
            .map(missing_end);
        let after_finally = stack
            .level(place)
            .is_some_and(|level| level.is(flag::FINALLY));
        if after_finally {
            give_up = true;
        } else {
            rewind_conditionals(stack, place + 1, RewindTarget::Loop);
        }
        if let Some(message) = open {
            // Something in the try block is not ended.
            command.set_error(message);
            skip = true;
        }
        if after_finally {
            command.set_error(c"E604: :catch after :finally");
        }
    }

    // The argument: how far the pattern goes, delimiters included, or that there is none.
    let pattern_end = if ends_command(command.arg()) {
        let next = next_command(command.arg());
        command.set_next_in_arg(next);
        None
    } else {
        let end = retired::pattern_end(command.arg_cstr());
        give_up |= end.is_none();
        end
    };

    if !give_up {
        let level = command.conditionals().level(place);
        let flags = level.map_or(0, |level| level.flags);
        skip |= !reovim_base::editor_globals::did_throw()
            || flags & flag::TRUE == 0
            || reovim_base::late_error::waits();
        let mut caught = false;
        if !skip && flags & flag::THROWN != 0 && flags & flag::CAUGHT == 0 {
            if let Some(end) = pattern_end
                && let Some(after) = command.arg().get(end + 1..)
            {
                let blanks = after.iter().take_while(|&&b| matches!(b, b' ' | b'\t'));
                if !ends_command(&after[blanks.count()..]) {
                    let rest = CString::new(&command.arg()[end..]).unwrap_or_default();
                    retired::trailing_characters(&rest);
                    return;
                }
            }
            // The debugger may stop here, and an interrupt then replaces the exception.
            if !retired::reovim_ex_command_debug(command)
                || !reovim_do_intthrow(command.conditionals())
            {
                caught = match pattern_end {
                    Some(end) => exception_matches(&command.arg()[1..], end - 1),
                    None => exception_matches(b".*", 2),
                };
            }
        }
        let stack = command.conditionals();
        if caught {
            let exception = stack.level_mut(place).and_then(|level| {
                level.flags |= flag::ACTIVE | flag::CAUGHT;
                level.exception.clone()
            });
            reovim_base::editor_globals::set_did_emsg(0);
            reovim_base::editor_globals::set_got_int(false);
            reovim_base::editor_globals::set_did_throw(false);
            if let Some(exception) = &exception {
                catch_exception(Rc::clone(exception));
            }
            if !is_current(exception.as_ref()) {
                crate::message::internal_error(c"ex_catch()");
            }
        } else {
            cleanup_conditionals(stack, flag::TRY, true);
        }
    }
    if let Some(end) = pattern_end {
        let next = next_command(&command.arg()[end..]).map(|at| end + at);
        command.set_next_in_arg(next);
    }
}

pub fn reovim_ex_finally(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    let Some(place) = stack.innermost_try().filter(|_| stack.try_level > 0) else {
        command.set_error(c"E606: :finally without :try");
        return;
    };
    let open = stack
        .top()
        .filter(|level| !level.is(flag::TRY))
        .map(missing_end);
    if stack
        .level(place)
        .is_some_and(|level| level.is(flag::FINALLY))
    {
        command.set_error(c"E607: Multiple :finally");
        return;
    }
    if let Some(message) = open {
        // Something in the try block is not ended. That error is pending while the clause runs.
        command.set_error(message);
    }
    let stack = command.conditionals();
    rewind_conditionals(stack, place + 1, RewindTarget::Loop);
    // The clause runs whenever the try block did.
    if !stack.top_is(flag::TRUE) {
        return;
    }
    if retired::reovim_ex_command_debug(command) {
        reovim_do_intthrow(command.conditionals());
    }
    let stack = command.conditionals();
    cleanup_conditionals(stack, flag::TRY, false);
    if (open.is_some() || interrupted_or_thrown())
        && let Some(level) = stack.top_mut()
    {
        if level.pending == pending::RETURN {
            reovim_report_discard_pending(Held::Return(level.returned.as_ref()));
            reovim_discard_pending_return(level.returned.take());
        }
        let errors = reovim_base::editor_globals::did_emsg() != 0;
        let mut waiting = pending::NONE;
        if open.is_some() {
            waiting |= pending::ERROR;
        }
        // The missing end is thrown as an error exception once the command returns.
        if reovim_base::editor_globals::did_throw() || (open.is_some() && !errors) {
            waiting |= pending::THROW;
        }
        if errors {
            waiting |= pending::ERROR;
        }
        if reovim_base::editor_globals::got_int() {
            waiting |= pending::INTERRUPT;
        }
        level.pending = waiting;
        if reovim_base::editor_globals::did_throw() && !is_current(level.exception.as_ref()) {
            crate::message::internal_error(c"ex_finally()");
        }
    }
    // The command loop sets what is pending aside after it handled the error of this command.
    stack.loop_flags |= loop_flag::HAD_FINALLY;
}

pub fn reovim_ex_endtry(command: &mut ExCommand<'_>) {
    let stack = command.conditionals();
    let Some(place) = stack.innermost_try().filter(|_| stack.try_level > 0) else {
        command.set_error(c"E602: :endtry without :try");
        return;
    };
    // Nothing that was pending goes on when the try block did not run, or its clause failed.
    let mut skip = interrupted_or_thrown() || !stack.top_is(flag::TRUE);
    let mut rethrow = false;
    if let Some(message) = stack
        .top()
        .filter(|level| !level.is(flag::TRY))
        .map(missing_end)
    {
        rewind_conditionals(stack, place + 1, RewindTarget::Loop);
        command.set_error(message);
        skip = true;
        if reovim_base::editor_globals::did_throw() {
            reovim_discard_current_exception();
        }
        reovim_base::editor_globals::set_did_emsg(0);
    } else {
        // An exception that no clause took goes on after a try block without ":finally".
        rethrow = reovim_base::editor_globals::did_throw()
            && stack.top_is(flag::TRUE)
            && !stack.top_is(flag::FINALLY);
    }
    let (no_finally, waits) = command
        .conditionals()
        .level(place)
        .map_or((false, false), |level| {
            (!level.is(flag::FINALLY), level.pending != pending::NONE)
        });
    if (rethrow || (!skip && no_finally && !waits))
        && retired::reovim_ex_command_debug(command)
        && reovim_base::editor_globals::got_int()
    {
        // The debugger stopped here, and the interrupt replaces the exception.
        skip = true;
        reovim_do_intthrow(command.conditionals());
        rethrow = reovim_base::editor_globals::did_throw() && no_finally;
    }

    let stack = command.conditionals();
    let mut resumed = pending::NONE;
    if !skip && let Some(level) = stack.level_mut(place) {
        resumed = core::mem::replace(&mut level.pending, pending::NONE);
        if resumed != pending::RETURN && resumed & pending::THROW != 0 {
            if level.exception.is_some() {
                set_current_exception(level.exception.clone());
            } else {
                // The error of ":finally" did not become an exception.
                resumed &= !pending::THROW;
            }
        }
    }
    cleanup_conditionals(stack, flag::TRY | flag::SILENT, true);
    let closed = if stack.top_is(flag::TRY) {
        stack.pop()
    } else {
        None
    };
    stack.try_level -= 1;

    if !skip {
        reovim_report_resume_pending(if resumed == pending::RETURN {
            Held::Return(closed.as_ref().and_then(|level| level.returned.as_ref()))
        } else {
            Held::from_flags(i32::from(resumed))
        });
        match resumed {
            pending::NONE => {}
            pending::CONTINUE => reovim_ex_continue(command),
            pending::BREAK => reovim_ex_break(command),
            pending::RETURN => {
                let value = closed.and_then(|level| level.returned);
                reovim_upcall_l4e_x_do_return(command.conditionals(), Return::Resumed(value));
            }
            pending::FINISH => retired::resume_finish(command),
            _ => {
                if resumed & pending::ERROR != 0 {
                    reovim_base::editor_globals::set_did_emsg(1);
                }
                if resumed & pending::INTERRUPT != 0 {
                    reovim_base::editor_globals::set_got_int(true);
                }
                rethrow |= resumed & pending::THROW != 0;
            }
        }
    }
    if rethrow {
        reovim_do_throw(command.conditionals());
    }
}
