//! What the command loop adds to the Ex command a handler runs for.
use crate::ex_eval::conditionals::ConditionalStack;
pub use crate::value::{
    abi_types::Exarg,
    ex_command::{ExCommand, FileOption},
};

/// The part of a running command that belongs to its command loop.
pub trait InCommandLoop {
    /// The open conditionals of the command loop that runs this command.
    ///
    /// # Panics
    /// When no command loop runs it.
    fn conditionals(&mut self) -> &mut ConditionalStack;

    /// Calls `run` with this command in a command loop of its own.
    fn in_own_loop<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R;
}

impl InCommandLoop for ExCommand<'_> {
    fn conditionals(&mut self) -> &mut ConditionalStack {
        // SAFETY: Both constructors of `ExCommand` require `cstack` to be null or the stack of the
        // command loop, and the borrow of the command keeps a second one from being lent.
        unsafe { self.cstack.cast::<ConditionalStack>().as_mut() }
            .expect("a command loop runs the command")
    }

    fn in_own_loop<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let mut stack = ConditionalStack::default();
        let outer = self.replace_stack((&raw mut stack).cast());
        let result = run(self);
        self.replace_stack(outer);
        result
    }
}
