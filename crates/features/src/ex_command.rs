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
    fn in_own_loop<R>(&mut self, run: impl FnOnce(&mut ExCommand<'_>) -> R) -> R;
}

impl InCommandLoop for ExCommand<'_> {
    fn conditionals(&mut self) -> &mut ConditionalStack {
        self.stack()
            .and_then(|stack| stack.downcast_mut())
            .expect("a command loop runs the command")
    }

    fn in_own_loop<R>(&mut self, run: impl FnOnce(&mut ExCommand<'_>) -> R) -> R {
        let mut stack = ConditionalStack::default();
        run(&mut self.in_loop(&mut stack))
    }
}
