//! The open `:if`, `:while`, `:for` and `:try` commands of one command loop.
use super::lifecycle::Exception;
use crate::{
    ex_command::ExCommand, upcalls_l4_eval as l4e, value::Value, value::expr_types::EvalArg,
};
use core::{
    ffi::{CStr, c_void},
    ptr::{self, NonNull},
};

/// What a [`Conditional`] is and how far it ran.
pub mod flag {
    /// The condition was true once.
    pub const TRUE: i32 = 1;
    /// The commands of this part run.
    pub const ACTIVE: i32 = 2;
    /// `:else` was seen.
    pub const ELSE: i32 = 4;
    pub const WHILE: i32 = 8;
    pub const FOR: i32 = 16;
    pub const LOOP: i32 = WHILE | FOR;
    pub const TRY: i32 = 256;
    /// `:finally` was seen.
    pub const FINALLY: i32 = 512;
    /// An exception was thrown in the try block.
    pub const THROWN: i32 = 2048;
    /// A `:catch` took that exception.
    pub const CAUGHT: i32 = 4096;
    /// The commands of that `:catch` are done.
    pub const FINISHED: i32 = 8192;
    /// `:try` set `:silent!` aside.
    pub const SILENT: i32 = 16384;
}

/// What the commands of a loop asked the command loop to do.
pub mod loop_flag {
    /// The line jumped back to is the one of `:while` or `:for`.
    pub const HAD_LOOP: i32 = 1;
    pub const HAD_ENDLOOP: i32 = 2;
    pub const HAD_CONTINUE: i32 = 4;
    pub const HAD_FINALLY: i32 = 8;
}

/// What waits for the end of a `:finally` clause: `CSTP_*`, of which the first three combine.
pub mod pending {
    pub const NONE: i8 = 0;
    pub const ERROR: i8 = 1;
    pub const INTERRUPT: i8 = 2;
    pub const THROW: i8 = 4;
    pub const BREAK: i8 = 8;
    pub const CONTINUE: i8 = 16;
    pub const RETURN: i8 = 24;
    pub const FINISH: i8 = 32;
}

/// The items `:for` walks; the loop variables get the next one with each round.
pub struct ForItems(NonNull<c_void>);

impl ForItems {
    /// Evaluates the header of the `:for` that `command` is. `Err` when that failed; the items it
    /// has by then are given back.
    pub(super) fn of(command: &mut ExCommand<'_>, skip: bool) -> Result<Self, ()> {
        let mut failed = false;
        let mut context = EvalArg::for_command(skip);
        let header = command.arg;
        // SAFETY: `header` is the NUL-terminated argument of the live command record, and the
        // evaluator hands over the state it allocates.
        let items = unsafe {
            NonNull::new(l4e::reovim_upcall_l4e_x_iteration_eval(
                ptr::null(),
                header,
                &mut failed,
                command.as_mut_ptr().cast(),
                &mut context,
            ))
        };
        items.map(Self).filter(|_| !failed).ok_or(())
    }

    /// Gives the variables of `header` the next item; false when there is none or that failed.
    pub(super) fn assign_next(&mut self, header: &CStr) -> bool {
        // SAFETY: The state is live until `drop`, and `header` ends in a NUL.
        unsafe {
            l4e::reovim_upcall_l4e_x_iteration_next(
                ptr::null(),
                self.0.as_ptr(),
                header.as_ptr().cast_mut().cast(),
            )
        }
    }
}

impl Drop for ForItems {
    fn drop(&mut self) {
        // SAFETY: The state came from `iteration_eval` and has this one owner.
        unsafe { l4e::reovim_upcall_l4e_x_iteration_free(ptr::null(), self.0.as_ptr()) };
    }
}

/// One open `:if`, `:while`, `:for` or `:try`.
pub struct Conditional {
    pub flags: i32,
    /// For `:try`: what goes on after `:endtry`.
    pub pending: i8,
    /// For `:try`: the exception it caught or that is pending.
    pub exception: *mut Exception,
    /// For `:try`: the value of a pending `:return`.
    pub returned: *mut Value,
    /// For a loop: the line it starts at, -1 before the first round.
    pub line: i32,
    pub(super) items: Option<ForItems>,
    /// The `:silent!` count that this `:try` set aside.
    pub(super) silent: Option<i32>,
}

impl Conditional {
    /// The value of the pending `:return`, when it has one.
    pub fn returned(&self) -> Option<&Value> {
        // SAFETY: The conditional owns the value until the `:return` goes on or is dropped.
        unsafe { self.returned.as_ref() }
    }

    pub fn new(flags: i32) -> Self {
        Self {
            flags,
            pending: pending::NONE,
            exception: ptr::null_mut(),
            returned: ptr::null_mut(),
            line: -1,
            items: None,
            silent: None,
        }
    }

    /// The line where the next round of this loop starts; `None` when there is no next round.
    pub fn next_round(&self) -> Option<i32> {
        (self.is(flag::LOOP) && self.is(flag::ACTIVE) && self.line >= 0).then_some(self.line)
    }

    /// Whether one of `flags` is set.
    pub fn is(&self, flags: i32) -> bool {
        self.flags & flags != 0
    }
}

/// `cstack_T`: the open conditionals, the innermost last.
#[derive(Default)]
pub struct ConditionalStack {
    levels: Vec<Conditional>,
    pub loop_level: i32,
    pub try_level: i32,
    pub loop_flags: i32,
}

impl ConditionalStack {
    /// `CSTACK_LEN`
    const DEPTH: usize = 50;

    /// A stack with no conditional of its own, inside `try_level` `:try` commands.
    pub fn inside_tries(try_level: i32) -> Self {
        Self {
            try_level,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn is_full(&self) -> bool {
        self.levels.len() == Self::DEPTH
    }

    pub fn push(&mut self, level: Conditional) {
        self.levels.push(level);
    }

    pub fn pop(&mut self) -> Option<Conditional> {
        self.levels.pop()
    }

    /// The innermost conditional.
    pub fn top(&self) -> Option<&Conditional> {
        self.levels.last()
    }

    pub fn top_mut(&mut self) -> Option<&mut Conditional> {
        self.levels.last_mut()
    }

    pub fn level(&self, at: usize) -> Option<&Conditional> {
        self.levels.get(at)
    }

    pub fn level_mut(&mut self, at: usize) -> Option<&mut Conditional> {
        self.levels.get_mut(at)
    }

    pub(super) fn levels_mut(&mut self) -> &mut [Conditional] {
        &mut self.levels
    }

    /// Whether the innermost conditional is one of `flags`.
    pub fn top_is(&self, flags: i32) -> bool {
        self.top().is_some_and(|level| level.is(flags))
    }

    /// The place of the innermost `:try`.
    pub(super) fn innermost_try(&self) -> Option<usize> {
        self.levels.iter().rposition(|level| level.is(flag::TRY))
    }

    /// Whether the innermost conditional stands in a part that does not run, or an error, an
    /// interrupt or an exception stops the commands.
    pub fn skips(&self) -> bool {
        reovim_base::editor_globals::did_emsg() != 0
            || reovim_base::editor_globals::got_int()
            || reovim_base::editor_globals::did_throw()
            || self
                .levels
                .iter()
                .nth_back(1)
                .is_some_and(|around| !around.is(flag::ACTIVE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_around_the_innermost_conditional_decides() {
        let mut stack = ConditionalStack::default();
        assert!(stack.is_empty() && stack.top().is_none());
        stack.push(Conditional::new(flag::TRUE));
        assert!(!stack.top_is(flag::ACTIVE));
        stack.push(Conditional::new(flag::TRY));
        stack.push(Conditional::new(flag::WHILE));
        assert_eq!(stack.innermost_try(), Some(1));
        assert_eq!(stack.pop().map(|level| level.flags), Some(flag::WHILE));
        assert_eq!(stack.len(), 2);
    }

    #[test]
    fn the_stack_is_full_at_the_depth_nvim_reports() {
        let mut stack = ConditionalStack::inside_tries(2);
        while !stack.is_full() {
            stack.push(Conditional::new(0));
        }
        assert_eq!((stack.len(), stack.try_level), (50, 2));
    }
}
