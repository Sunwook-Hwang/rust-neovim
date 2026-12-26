//! Conditional unwinding and error state around cleanup autocommands.
use super::retired::{clean, exc, life, pend};
use super::{
    conditionals::{Conditional, ConditionalStack, flag, pending},
    current_exception,
    lifecycle::{Exception, reovim_discard_exception, reovim_finish_exception},
    pending::{
        Held, reovim_report_discard_pending, reovim_report_make_pending,
        reovim_report_resume_pending,
    },
    reovim_aborting, reovim_discard_pending_return, reovim_free_global_msglist,
    set_current_exception,
};
use core::ptr;
#[repr(C)]
pub struct Cleanup {
    pub pending: i32,
    pub exception: *mut Exception,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            pending: 0,
            exception: ptr::null_mut(),
        }
    }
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
                    reovim_finish_exception(level.exception);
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
        waiting if waiting & pending::THROW != 0 && !level.exception.is_null() => {
            // SAFETY: An exception that is pending is live and has no other holder.
            unsafe { reovim_discard_exception(level.exception, false) };
        }
        waiting => {
            reovim_report_discard_pending(Held::from_flags(i32::from(waiting & !pending::THROW)))
        }
    }
    level.pending = pending::NONE;
}
pub fn reovim_enter_cleanup(cleanup: &mut Cleanup) {
    if reovim_base::editor_globals::did_emsg() != 0
        || reovim_base::editor_globals::got_int()
        || reovim_base::editor_globals::did_throw()
        || reovim_base::editor_globals::need_rethrow()
    {
        cleanup.pending = i32::from(reovim_base::editor_globals::did_emsg() != 0)
            | (i32::from(reovim_base::editor_globals::got_int()) << 1)
            | (i32::from(
                reovim_base::editor_globals::did_throw()
                    | reovim_base::editor_globals::need_rethrow(),
            ) << 2);
        if reovim_base::editor_globals::did_throw() || reovim_base::editor_globals::need_rethrow() {
            cleanup.exception = current_exception();
            set_current_exception(ptr::null_mut());
        } else {
            cleanup.exception = ptr::null_mut();
            if reovim_base::editor_globals::did_emsg() != 0 {
                reovim_base::editor_globals::set_force_abort(
                    reovim_base::editor_globals::force_abort() | exc::get_cause_abort(),
                );
                exc::set_cause_abort(false);
            }
        }
        reovim_base::editor_globals::set_need_rethrow(false);
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_got_int(false);
        reovim_base::editor_globals::set_did_emsg(0);
        // Native intentionally reports the local CSTP_NONE, not cleanup.pending.
        reovim_report_make_pending(Held::Nothing);
    } else {
        cleanup.pending = 0;
        cleanup.exception = ptr::null_mut();
    }
}
pub fn reovim_leave_cleanup(cleanup: &mut Cleanup) {
    // SAFETY: Exception globals are valid on the editor main thread.
    unsafe {
        let pending = cleanup.pending;
        if pending == 0 {
            return;
        }
        if reovim_aborting() || reovim_base::editor_globals::need_rethrow() {
            if pending & 4 != 0 {
                reovim_discard_exception(cleanup.exception, false);
            } else {
                reovim_report_discard_pending(Held::from_flags(pending));
            }
            if !(*exc::messages()).is_null() {
                reovim_free_global_msglist();
            }
        } else {
            if pending & 4 != 0 {
                set_current_exception(cleanup.exception);
            } else if pending & 1 != 0 {
                exc::set_cause_abort(reovim_base::editor_globals::force_abort());
                reovim_base::editor_globals::set_force_abort(false);
            }
            if pending & 1 != 0 {
                reovim_base::editor_globals::set_did_emsg(1);
            }
            if pending & 2 != 0 {
                reovim_base::editor_globals::set_got_int(true);
            }
            if pending & 4 != 0 {
                reovim_base::editor_globals::set_need_rethrow(true);
            }
            reovim_report_resume_pending(Held::from_flags(pending));
        }
    }
}
pub fn reovim_do_throw(stack: &mut ConditionalStack) {
    let mut inactivate = false;
    if clean::policy_checks() & 1 != 0
        && reovim_base::editor_globals::did_emsg() != 0
        && !(pend::errors_throw())()
    {
        inactivate = true;
        reovim_base::editor_globals::set_did_emsg(0);
    }
    if clean::policy_checks() & 2 != 0
        && reovim_base::editor_globals::got_int()
        && !(life::interrupt_throws())()
    {
        inactivate = true;
        reovim_base::editor_globals::set_got_int(false);
    }
    let stopped = cleanup_conditionals(stack, 0, inactivate);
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
    use super::{Cleanup, ConditionalStack};

    #[test]
    fn conditional_stack_and_cleanup_defaults_are_initialized() {
        let stack = ConditionalStack::default();
        assert!(stack.is_empty());
        assert_eq!(stack.loop_level, 0);
        assert_eq!(stack.try_level, 0);
        assert_eq!(stack.loop_flags, 0);

        let cleanup = Cleanup::default();
        assert_eq!(cleanup.pending, 0);
        assert!(cleanup.exception.is_null());
    }
}
