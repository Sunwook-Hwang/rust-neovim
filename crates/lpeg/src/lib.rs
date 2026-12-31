//! LPeg on the Lua stack of the editor. The crate that owns the Lua state
//! implements [`Stack`] and registers [`FUNCTIONS`] and [`match_pattern`].
//!
//! The analyses and the generator of the instructions follow LPeg 1.1. Its licence is in LICENSE.

mod api;
mod capture;
mod compile;
mod encoded;
mod stack;
mod tree;
mod vm;

use std::cell::Cell;

pub use api::{FUNCTIONS, Function, call, match_pattern};
pub use stack::{MatchError, Message, Stack, Type};

use tree::Key;

/// Errors of the analyses and of the compiler, which do not see the Lua stack.
pub(crate) enum LpErr {
    Text(&'static str),
    /// A call of the rule with this name outside of a grammar.
    OpenCall(Key),
}

thread_local! {
    /// Stack address at the outermost library call on this thread.
    static STACK_BASE: Cell<usize> = const { Cell::new(0) };
    /// How far down the stack of this thread may go, 0 when nobody has said it.
    static STACK_FLOOR: Cell<usize> = const { Cell::new(0) };
}

/// Stack space the recursive algorithms (analyses, code generation,
/// capture evaluation) may use, measured from the outermost library call.
/// Deeper patterns raise "pattern too complex" instead of overflowing. It is for
/// threads without a [`set_stack_floor`]: a script can choose how small their stack is.
const STACK_BUDGET: usize = 1 << 20;

/// Lets the library use the stack of this thread down to the address `floor`.
pub fn set_stack_floor(floor: usize) {
    STACK_FLOOR.set(floor);
}

fn stack_addr() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

/// Whether the stack budget still allows recursion.
pub(crate) fn stack_ok() -> bool {
    let here = stack_addr();
    STACK_BASE.with(|b| {
        let base = b.get();
        base == 0
            || base.abs_diff(here) < STACK_BUDGET
            || STACK_FLOOR.get() != 0 && here > STACK_FLOOR.get()
    })
}

/// Marks the outermost library call on this thread.
struct StackScope(bool);

impl StackScope {
    fn enter() -> StackScope {
        STACK_BASE.with(|b| {
            if b.get() == 0 {
                b.set(stack_addr());
                StackScope(true)
            } else {
                StackScope(false)
            }
        })
    }
}

impl Drop for StackScope {
    fn drop(&mut self) {
        if self.0 {
            STACK_BASE.with(|b| b.set(0));
        }
    }
}
