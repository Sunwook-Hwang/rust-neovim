//! Conditional unwinding and error state around cleanup autocommands.
use super::retired::exc;
use super::{
    conditionals::{Conditional, ConditionalStack, flag, pending},
    current_exception,
    lifecycle::{Exception, discard_exception, finish_exception},
    messages,
    pending::{
        Held, reovim_report_discard_pending, reovim_report_make_pending,
        reovim_report_resume_pending,
    },
    reovim_aborting, reovim_discard_pending_return, replace_current_exception,
    set_current_exception,
};
use std::rc::Rc;
/// The error, interrupt or exception that was on its way when a cleanup started.
struct Cleanup {
    /// `CSTP_` flags.
    pending: i32,
    exception: Option<Rc<Exception>>,
}
/// Makes the conditionals inactive from the innermost out, up to the first `:try` whose clause must
/// still run, or one of `searched`, and drops what is pending there. Returns where it stopped, which
/// `inclusive` makes inactive too; `None` when it went through all of them.
pub fn cleanup_conditionals(
    stack: &mut ConditionalStack,
    searched: i32,
    inclusive: bool,
) -> Option<usize> {
    let mut stop = false;
    for (at, level) in stack.levels_mut().iter_mut().enumerate().rev() {
        if level.is(flag::TRY) {
            if reovim_base::editor_globals::did_emsg() != 0
                || reovim_base::editor_globals::got_int()
                || level.is(flag::FINALLY)
            {
                discard_pending(level);
            }
            if !level.is(flag::FINALLY) {
                if level.is(flag::ACTIVE) && level.is(flag::CAUGHT) && !level.is(flag::FINISHED) {
                    finish_exception(level.exception.clone());
                    level.flags |= flag::FINISHED;
                }
                if level.is(flag::TRUE) {
                    if searched == 0 && !inclusive {
                        return Some(at);
                    }
                    stop = true;
                }
            }
        }
        if level.is(searched) {
            if !inclusive {
                return Some(at);
            }
            stop = true;
        }
        level.flags &= !flag::ACTIVE;
        if stop && searched != flag::TRY | flag::SILENT {
            return Some(at);
        }
        if let Some(silent) = level.silent.take() {
            reovim_base::editor_globals::set_emsg_silent(silent);
        }
        if stop {
            return Some(at);
        }
    }
    None
}

/// Drops what the end of the `:finally` clause of `level` would go on with.
fn discard_pending(level: &mut Conditional) {
    match level.pending {
        pending::NONE => return,
        pending::CONTINUE | pending::BREAK | pending::FINISH => {
            reovim_report_discard_pending(Held::from_flags(i32::from(level.pending)));
        }
        pending::RETURN => {
            reovim_report_discard_pending(Held::Return(level.returned.as_ref()));
            reovim_discard_pending_return(level.returned.take());
        }
        _ if !level.is(flag::FINALLY) => return,
        waiting if waiting & pending::THROW != 0 && level.exception.is_some() => {
            discard_exception(level.exception.clone(), false);
        }
        waiting => {
            reovim_report_discard_pending(Held::from_flags(i32::from(waiting & !pending::THROW)))
        }
    }
    level.pending = pending::NONE;
}
/// Runs `call`, which cleans up after a command, without the error, interrupt or exception that may be
/// on its way. That goes on afterwards, unless `call` raised its own.
pub fn with_cleanup(call: impl FnOnce()) {
    let cleanup = Cleanup::enter();
    call();
    cleanup.leave();
}
impl Cleanup {
    fn enter() -> Self {
        use reovim_base::editor_globals as globals;
        let thrown = globals::did_throw() || globals::need_rethrow();
        let mut pending = i32::from(globals::did_emsg() != 0);
        pending |= i32::from(globals::got_int()) << 1;
        pending |= i32::from(thrown) << 2;
        let mut exception = None;
        if pending != 0 {
            if thrown {
                exception = replace_current_exception(None);
            } else if globals::did_emsg() != 0 {
                globals::set_force_abort(globals::force_abort() | exc::get_cause_abort());
                exc::set_cause_abort(false);
            }
            globals::set_need_rethrow(false);
            globals::set_did_throw(false);
            globals::set_got_int(false);
            globals::set_did_emsg(0);
            // Native intentionally reports the local CSTP_NONE, not what is pending.
            reovim_report_make_pending(Held::Nothing);
        }
        Self { pending, exception }
    }
    fn leave(self) {
        use reovim_base::editor_globals as globals;
        let Self { pending, exception } = self;
        if pending == 0 {
            return;
        }
        if reovim_aborting() || globals::need_rethrow() {
            if pending & 4 != 0 {
                discard_exception(exception, false);
            } else {
                reovim_report_discard_pending(Held::from_flags(pending));
            }
            drop(messages::take());
            return;
        }
        if pending & 4 != 0 {
            set_current_exception(exception);
        } else if pending & 1 != 0 {
            exc::set_cause_abort(globals::force_abort());
            globals::set_force_abort(false);
        }
        if pending & 1 != 0 {
            globals::set_did_emsg(1);
        }
        if pending & 2 != 0 {
            globals::set_got_int(true);
        }
        if pending & 4 != 0 {
            globals::set_need_rethrow(true);
        }
        reovim_report_resume_pending(Held::from_flags(pending));
    }
}
pub fn reovim_do_throw(stack: &mut ConditionalStack) {
    let stopped = cleanup_conditionals(stack, 0, false);
    if let Some(level) = stopped.and_then(|at| stack.level_mut(at)) {
        if !level.is(flag::CAUGHT) {
            if level.is(flag::ACTIVE) {
                level.flags |= flag::THROWN;
            } else {
                level.flags &= !flag::THROWN;
            }
        }
        level.flags &= !flag::ACTIVE;
        level.exception = current_exception();
    }
    reovim_base::editor_globals::set_did_throw(true);
}

/// Whether a `:finish` waits for the `:finally` clause of an open `:try`, which then resumes it.
pub fn finish_waits_for_finally(stack: &mut ConditionalStack) -> bool {
    let stopped = cleanup_conditionals(stack, 0, true);
    let Some(level) = stopped.and_then(|at| stack.level_mut(at)) else {
        return false;
    };
    level.pending = pending::FINISH;
    reovim_report_make_pending(Held::Finish);
    true
}

#[cfg(test)]
mod tests {
    use super::ConditionalStack;

    #[test]
    fn conditional_stack_default_is_empty() {
        let stack = ConditionalStack::default();
        assert!(stack.is_empty());
        assert_eq!(stack.loop_level, 0);
        assert_eq!(stack.try_level, 0);
        assert_eq!(stack.loop_flags, 0);
    }
}
