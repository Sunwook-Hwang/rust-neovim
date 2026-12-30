//! Where the command-line loop reads its lines, and what it knows about the script or the function
//! whose lines it runs.
use core::{any::Any, cell::Cell, ffi::CStr, ops::Deref};
use std::ffi::CString;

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

/// A line as its source hands it over: a text of its own that ends in a NUL. The command loop runs its
/// commands in that same text.
pub struct SourceLine(Vec<u8>);

impl SourceLine {
    /// A line with a copy of `text`.
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        let mut line = Vec::with_capacity(text.len() + 1);
        line.extend_from_slice(text);
        line.push(0);
        Self(line)
    }

    /// The start of the line, for a reader that still cuts it in place.
    pub fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0.as_mut_ptr()
    }

    /// The bytes of the line with the NUL at their end.
    #[must_use]
    pub fn into_bytes_with_nul(self) -> Vec<u8> {
        self.0
    }
}

impl Deref for SourceLine {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }
}

/// A text that ends in a NUL whose place is known, as a part of a command line is: the rest of the line
/// from any place on costs nothing. A `CStr` of it is made only for a message, as that reads all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineText<'a>(&'a [u8]);

impl<'a> LineText<'a> {
    /// The text of `bytes`, whose last byte is the NUL that ends it; an empty text when it is not.
    #[inline]
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        match bytes {
            [.., 0] => Self(bytes),
            _ => Self(b"\0"),
        }
    }

    #[inline]
    #[must_use]
    pub const fn to_bytes_with_nul(self) -> &'a [u8] {
        self.0
    }

    #[inline]
    #[must_use]
    pub fn to_bytes(self) -> &'a [u8] {
        &self.0[..self.0.len() - 1]
    }

    /// The first byte; 0 when the text is empty.
    #[inline]
    #[must_use]
    pub const fn first(self) -> u8 {
        self.0[0]
    }

    /// The text from byte `at` on.
    ///
    /// # Panics
    /// When the text is shorter than `at`.
    #[inline]
    #[must_use]
    pub fn after(self, at: usize) -> Self {
        assert!(at < self.0.len());
        Self(&self.0[at..])
    }
}

impl<'a> From<&'a CStr> for LineText<'a> {
    #[inline]
    fn from(text: &'a CStr) -> Self {
        Self(text.to_bytes_with_nul())
    }
}

impl<'a> From<&'a CString> for LineText<'a> {
    #[inline]
    fn from(text: &'a CString) -> Self {
        Self(text.as_bytes_with_nul())
    }
}

impl AsRef<CStr> for LineText<'_> {
    fn as_ref(&self) -> &CStr {
        (*self).into()
    }
}

impl<'a> From<LineText<'a>> for &'a CStr {
    fn from(text: LineText<'a>) -> Self {
        CStr::from_bytes_until_nul(text.0).unwrap_or_default()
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

    /// `:scriptencoding`: converts the lines that are still to be read from the encoding `name`,
    /// which is canonical, or no more when it is empty. `false` for what is no script.
    fn set_script_encoding(&self, _name: &CStr) -> bool {
        false
    }

    /// The function whose lines these are, seen through loops. The layers above know its type.
    fn function(&self) -> Option<&dyn Any> {
        None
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
