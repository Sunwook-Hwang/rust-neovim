//! Where the command-line loop reads its lines, and what it knows about the script or the function
//! whose lines it runs.
use crate::allocation::{xfree, xmemdupz};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ops::Deref,
    ptr::NonNull,
};

/// What a source reads, for the commands that behave differently in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// The `:` prompt of Ex mode.
    ExPrompt,
    Script,
    Function,
    Autocommand,
    Other,
}

/// A line as its source hands it over. The editor's allocator made it: a command may put another
/// such allocation in its place.
#[derive(Debug)]
pub struct SourceLine(NonNull<u8>);

impl SourceLine {
    /// A copy of `text`, with a NUL after it.
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        // SAFETY: `text` is readable for its length; `xmemdupz` never returns null.
        Self(unsafe { NonNull::new_unchecked(xmemdupz(text.as_ptr().cast(), text.len())) })
    }

    /// Takes over the line a getter returned, `None` at the end of the input.
    ///
    /// # Safety
    /// `line` is null or a NUL-terminated text from `xmalloc` that nothing else frees.
    #[must_use]
    pub unsafe fn from_raw(line: *mut u8) -> Option<Self> {
        NonNull::new(line).map(Self)
    }

    /// Its text, for a command that writes into it.
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0.as_ptr()
    }

    /// The allocation, which the caller frees.
    #[must_use]
    pub fn into_raw(self) -> *mut u8 {
        let line = self.0.as_ptr();
        core::mem::forget(self);
        line
    }
}

impl Deref for SourceLine {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        // SAFETY: It is NUL-terminated and lives as long as `self`.
        unsafe { CStr::from_ptr(self.0.as_ptr().cast()) }
    }
}

impl Drop for SourceLine {
    fn drop(&mut self) {
        // SAFETY: The allocation is this line's own.
        unsafe { xfree(self.0.as_ptr().cast()) };
    }
}

/// What a getter function of `kind` reads. Only unsafe code makes one, so that whoever gets it from a
/// source may rely on what it points to.
#[derive(Clone, Copy, Debug)]
pub struct SourceCookie {
    kind: SourceKind,
    cookie: *mut c_void,
}

impl SourceCookie {
    pub const NONE: Self = Self {
        kind: SourceKind::Other,
        cookie: core::ptr::null_mut(),
    };

    /// # Safety
    /// `cookie` belongs to a getter of `kind`, and what it points to lives while the source is read:
    /// the call that runs for a function, the state of the reader for a script.
    #[must_use]
    pub const unsafe fn new(kind: SourceKind, cookie: *mut c_void) -> Self {
        Self { kind, cookie }
    }

    pub fn kind(self) -> SourceKind {
        self.kind
    }

    /// The pointer for its getter.
    pub fn as_ptr(self) -> *mut c_void {
        self.cookie
    }

    /// The pointer when it is of `kind`, else null.
    pub fn of(self, kind: SourceKind) -> *mut c_void {
        if self.kind == kind {
            self.cookie
        } else {
            core::ptr::null_mut()
        }
    }
}

/// The lines a command reads: the ones after it, and those of `:append`, `:function` and here-documents.
///
/// A command may run others that read from the same source, so every method takes `&self`.
pub trait LineSource {
    /// The next line. `prompt` and `indent` are for sources that ask the user; with `join`,
    /// continuation lines are made one line.
    fn next_line(&self, prompt: i32, indent: i32, join: bool) -> Option<SourceLine>;

    /// A loop is of the kind of what it is in.
    fn kind(&self) -> SourceKind {
        SourceKind::Other
    }

    /// The script or function that is running, seen through the loops in it.
    fn body(&self) -> Option<RunningBody<'_>> {
        None
    }

    /// The number of the last line read, where the source itself counts lines: a script does, a loop
    /// in it does not.
    fn line_number(&self) -> Option<i32> {
        None
    }

    /// What the script or function getter reads, seen through loops. For the callers that still know
    /// a script or function by its cookie.
    fn cookie(&self) -> SourceCookie {
        SourceCookie::NONE
    }
}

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
    /// The number of the last line that was read. A script counts its lines, a function leaves 0.
    pub line: Cell<i32>,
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
            line: Cell::new(0),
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

    struct Function(BodyState, Cell<u8>);
    impl LineSource for Function {
        fn next_line(&self, _: i32, _: i32, _: bool) -> Option<SourceLine> {
            self.1.set(self.1.get() + 1);
            (self.1.get() == 1).then(|| SourceLine::copy_of(b"echo"))
        }
        fn kind(&self) -> SourceKind {
            SourceKind::Function
        }
        fn body(&self) -> Option<RunningBody<'_>> {
            Some(RunningBody {
                kind: BodyKind::Function {
                    name: c"F",
                    aborts: false,
                },
                state: &self.0,
            })
        }
    }

    #[test]
    fn a_source_is_read_while_its_body_is_held() {
        let function = Function(BodyState::default(), Cell::new(0));
        let source: &dyn LineSource = &function;
        let body = source.body().expect("in a function");
        assert_eq!(source.next_line(0, 0, true).as_deref(), Some(c"echo"));
        assert!(source.next_line(0, 0, true).is_none());
        body.state.finished.set(true);
        assert!(function.0.finished.get());
        assert_eq!(source.kind(), SourceKind::Function);
        assert_eq!(source.line_number(), None);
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
