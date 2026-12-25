//! What the command-line loop knows about the script or the function whose lines it runs.
use core::{cell::Cell, ffi::CStr};

/// What the debugger and the line loop keep about a script or function while its commands run.
/// Those commands write here (`:finish`, `:return`, `:breakadd`) while the loop reads it, and borrow
/// what it is a part of: all of it is in cells, so that the loop may hold it at the same time.
#[repr(C)]
#[derive(Debug, Default)]
pub struct BodyState {
    /// `ex_nesting_level` when it started.
    pub level: Cell<i32>,
    /// `:finish` or `:return` ran: no more lines are read.
    pub finished: Cell<bool>,
    /// The line of its next breakpoint, 0 for none.
    pub breakpoint: Cell<i32>,
    /// The `debug_tick` at which `breakpoint` was looked up.
    pub debug_tick: Cell<i32>,
}

impl BodyState {
    /// A body that starts now, with its first breakpoint at line `breakpoint`.
    #[must_use]
    pub fn start(breakpoint: i32) -> Self {
        Self {
            level: Cell::new(crate::editor_globals::ex_nesting_level()),
            finished: Cell::new(false),
            breakpoint: Cell::new(breakpoint),
            debug_tick: Cell::new(crate::editor_globals::debug_tick()),
        }
    }

    /// Whether breakpoints were added or deleted since `breakpoint` was looked up.
    pub fn is_outdated(&self) -> bool {
        self.debug_tick.get() != crate::editor_globals::debug_tick()
    }

    /// `breakpoint` is the next one as of now.
    pub fn set_breakpoint(&self, breakpoint: i32) {
        self.breakpoint.set(breakpoint);
        self.debug_tick.set(crate::editor_globals::debug_tick());
    }

    /// Whether the debugger stops at `line`, which is only asked for when there is a breakpoint.
    pub fn stops_at(&self, line: impl FnOnce() -> i32) -> bool {
        let breakpoint = self.breakpoint.get();
        breakpoint != 0 && breakpoint <= line()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum BodyKind<'a> {
    /// The debugger knows it by the name of the line that runs.
    Script,
    /// `aborts`: an error ends it.
    Function { name: &'a CStr, aborts: bool },
}

/// The script or function a line belongs to.
#[derive(Clone, Copy, Debug)]
pub struct RunningBody<'a> {
    pub kind: BodyKind<'a>,
    pub state: &'a BodyState,
}

impl RunningBody<'_> {
    pub fn is_script(&self) -> bool {
        matches!(self.kind, BodyKind::Script)
    }

    pub fn is_function(&self) -> bool {
        matches!(self.kind, BodyKind::Function { .. })
    }

    /// Whether an error ends it.
    pub fn aborts(&self) -> bool {
        matches!(self.kind, BodyKind::Function { aborts: true, .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_change_the_state_the_loop_holds() {
        let state = BodyState::start(0);
        let body = RunningBody {
            kind: BodyKind::Function {
                name: c"F",
                aborts: true,
            },
            state: &state,
        };
        assert!(body.is_function() && body.aborts() && !body.is_script());
        assert!(!body.state.stops_at(|| 7));
        state.set_breakpoint(7);
        state.finished.set(true);
        assert!(!body.state.stops_at(|| 6));
        assert!(body.state.stops_at(|| 7) && body.state.finished.get());
        assert!(!body.state.is_outdated());
    }

    #[test]
    fn an_error_does_not_end_a_script() {
        let state = BodyState::default();
        let body = RunningBody {
            kind: BodyKind::Script,
            state: &state,
        };
        assert!(body.is_script() && !body.aborts());
    }
}
