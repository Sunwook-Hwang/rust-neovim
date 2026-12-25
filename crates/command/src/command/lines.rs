//! The sources of command lines, and the lines a loop keeps to run them again.
use super::ex_docmd_retired::line_native as native;
use crate::completion::boundary::reovim_getcmdline;
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
};
use reovim_base::line_source::{LineSource, RunningBody, SourceCookie, SourceKind, SourceLine};
/// A line of a `:while` or `:for` loop, kept to run it again.
pub struct StoredLine {
    text: Box<CStr>,
    pub number: i32,
}
impl StoredLine {
    pub(super) fn new(text: &CStr, number: i32) -> Self {
        Self {
            text: text.into(),
            number,
        }
    }
    pub(super) fn text(&self) -> &CStr {
        &self.text
    }
}
/// The number of the line that runs, after it became `number` when there is one.
fn source_line(number: Option<i32>) -> i32 {
    // SAFETY: Main-thread execution stack has an active entry.
    unsafe {
        let stack = native::stack();
        let line: *mut i32 = (*stack)
            .data
            .add(((*stack).len - 1) as usize * native::STACK_ENTRY_SIZE + native::STACK_LINE_OFFSET)
            .cast();
        if let Some(number) = number {
            *line = number;
        }
        *line
    }
}
/// The lines of a `:while` or `:for` loop: those kept so far, then those of the source the loop is in.
pub(super) struct LoopSource<'a> {
    pub lines: RefCell<Vec<StoredLine>>,
    /// The index of the line that runs.
    pub current: Cell<usize>,
    /// The loop runs again: it ends at its last kept line.
    pub repeating: Cell<bool>,
    /// The keyboard when there is none.
    inner: Option<&'a dyn LineSource>,
}
impl<'a> LoopSource<'a> {
    pub fn new(inner: Option<&'a dyn LineSource>) -> Self {
        Self {
            lines: RefCell::default(),
            current: Cell::new(0),
            repeating: Cell::new(false),
            inner,
        }
    }
}
impl LineSource for LoopSource<'_> {
    fn next_line(&self, prompt: i32, indent: i32, join: bool) -> Option<SourceLine> {
        let next = self.current.get() + 1;
        if let Some(stored) = self.lines.borrow().get(next) {
            reovim_base::editor_globals::set_key_typed(false);
            self.current.set(next);
            source_line(Some(stored.number));
            return Some(SourceLine::copy_of(stored.text().to_bytes()));
        }
        if self.repeating.get() {
            return None;
        }
        let line = match self.inner {
            Some(inner) => inner.next_line(prompt, indent, join),
            // SAFETY: The prompt returns null or a line of its own.
            None => unsafe { SourceLine::from_raw(reovim_getcmdline(prompt, 0, indent)) },
        }?;
        let kept = StoredLine::new(&line, source_line(None));
        self.lines.borrow_mut().push(kept);
        self.current.set(next);
        Some(line)
    }
    fn kind(&self) -> SourceKind {
        self.inner.map_or(SourceKind::Other, LineSource::kind)
    }
    fn body(&self) -> Option<RunningBody<'_>> {
        self.inner?.body()
    }
    fn cookie(&self) -> SourceCookie {
        self.inner.map_or(SourceCookie::NONE, LineSource::cookie)
    }
}
