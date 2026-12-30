//! What the evaluator, a layer above, does for `:for` and `:return`.
use super::{
    conditionals::{ConditionalStack, LoopItems},
    pending::Return,
};
use crate::ex_command::ExCommand;
use std::ffi::CString;

// Rust values are lent here, so the Rust ABI is used; the definitions are in `reovim-expr`.
unsafe extern "Rust" {
    /// Evaluates the header of the `:for` that `command` is; `None` when that failed.
    pub safe fn reovim_upcall_l4e_x_loop_items(
        command: &mut ExCommand<'_>,
        skip: bool,
    ) -> Option<Box<dyn LoopItems>>;
    /// Whether the argument of `command` is true. `None` when `skip` only parses it, or it failed.
    pub safe fn reovim_upcall_l4e_x_eval_condition(
        command: &mut ExCommand<'_>,
        skip: bool,
    ) -> Option<bool>;
    /// The argument of `command` as a string, `None` when it is skipped or that failed.
    pub safe fn reovim_upcall_l4e_x_eval_string(command: &mut ExCommand<'_>) -> Option<CString>;
    /// Returns from the running function; false when a `:finally` clause must run first.
    pub safe fn reovim_upcall_l4e_x_do_return(stack: &mut ConditionalStack, from: Return) -> bool;
}
