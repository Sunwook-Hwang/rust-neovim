//! The sources of command lines, and the lines a loop keeps to run them again.
use super::ex_docmd_retired::{line_native as native, normal_native};
use crate::{completion::boundary::reovim_getcmdline, value::abi_types::Exarg};
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::line_source::{LineSource, RunningBody, SourceCookie, SourceKind, SourceLine};
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;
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
/// A source that is still a getter function and what it reads: the keyboard, or a List.
pub(super) struct GetterSource {
    getter: Getter,
    cookie: *mut c_void,
}
impl GetterSource {
    /// # Safety
    /// `cookie` belongs to `getter`, and what it reads outlives this source.
    pub unsafe fn new(getter: Getter, cookie: *mut c_void) -> Self {
        Self { getter, cookie }
    }
}
impl LineSource for GetterSource {
    fn next_line(&self, prompt: i32, indent: i32, join: bool) -> Option<SourceLine> {
        // SAFETY: `new` was given the cookie of this getter, which returns null or a line of its own.
        unsafe { SourceLine::from_raw((self.getter)(prompt, self.cookie, indent, join)) }
    }
    fn kind(&self) -> SourceKind {
        if normal_native::ex_getter().is_some_and(|ex| ptr::fn_addr_eq(ex, self.getter)) {
            SourceKind::ExPrompt
        } else {
            SourceKind::Other
        }
    }
}
/// The getter of every running command: `cookie` is the `Option<&dyn LineSource>` it reads from.
///
/// # Safety
/// `cookie` is what `command_getter` made for a command that is still running.
unsafe extern "C-unwind" fn read_command_source(
    prompt: i32,
    cookie: *mut c_void,
    indent: i32,
    join: bool,
) -> *mut u8 {
    // SAFETY: As required above.
    unsafe { *cookie.cast::<Option<&dyn LineSource>>() }
        .and_then(|source| source.next_line(prompt, indent, join))
        .map_or(ptr::null_mut(), SourceLine::into_raw)
}
/// What `Exarg` keeps of `source`, which stays where it is while the command runs.
pub(super) fn command_getter(source: &Option<&dyn LineSource>) -> (*const c_void, *mut c_void) {
    let getter = if source.is_some() {
        read_command_source as *const c_void
    } else {
        ptr::null()
    };
    (getter, ptr::from_ref(source).cast_mut().cast())
}
/// The source that a command's getter and cookie stand for; `None` for any other getter.
///
/// # Safety
/// The command that `getter` and `cookie` were taken from runs during `'a`.
pub unsafe fn source_of_getter<'a>(
    getter: *const c_void,
    cookie: *mut c_void,
) -> Option<&'a dyn LineSource> {
    if getter != read_command_source as *const c_void {
        return None;
    }
    // SAFETY: Only `command_getter` hands out this getter, with a source that lives as long.
    unsafe { *cookie.cast::<Option<&'a dyn LineSource>>() }
}
/// Where the running command `e` reads its lines.
pub fn command_source(e: &Exarg) -> Option<&dyn LineSource> {
    // SAFETY: The record is lent only while its command runs.
    unsafe { source_of_getter(e.ea_getline, e.cookie) }
}
