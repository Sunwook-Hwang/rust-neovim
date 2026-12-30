//! What runs now: the scripts, functions, autocommands and other sources of commands, the outermost
//! first. An entry owns the name it shows, so nothing that runs can free it.
use super::{abi_types::ScriptContext, function::FunctionRef};
use core::{
    cell::RefCell,
    ffi::CStr,
    mem::ManuallyDrop,
    ops::Deref,
    sync::atomic::{AtomicI32, Ordering},
};
use std::rc::Rc;

/// `etype_T`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The entry below all other ones.
    Top,
    Script,
    Function,
    Autocmd,
    Modeline,
    /// The report of an exception that nothing caught.
    Exception,
    /// Commands of the command line that started the editor.
    Arguments,
    /// Commands of an environment variable.
    Environment,
    Spell,
}

/// A name that an entry shares with what runs.
#[derive(Clone)]
pub enum Name {
    Fixed(&'static CStr),
    Shared(Rc<CStr>),
    /// The one that `<SNR>` stands in, of a function that runs.
    Function(FunctionRef),
}

impl Deref for Name {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        match self {
            Self::Fixed(name) => name,
            Self::Shared(name) => name,
            Self::Function(function) => function.display_name(),
        }
    }
}

/// `estack_arg_T`: which text [`crate::upcalls_runtime::reovim_upcall_rt_estack_sfile`] gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceName {
    /// All entries, for a message.
    Here,
    /// `<sfile>`: the script, or all entries inside of a function.
    File,
    /// `<stack>`: all entries with their lines.
    Stack,
    /// `<script>`: the script that the innermost function or autocommand is from.
    Script,
}

#[derive(Clone)]
pub struct Frame {
    pub kind: Kind,
    pub name: Option<Name>,
    /// Where the autocommand that runs was defined.
    script: ScriptContext,
    /// The line where the next entry began. [`LINE`] is the one of the last entry.
    line: i32,
}

impl Frame {
    /// The function that runs in this entry.
    pub fn function(&self) -> Option<&FunctionRef> {
        match &self.name {
            Some(Name::Function(function)) => Some(function),
            _ => None,
        }
    }

    /// Where the function or the autocommand of this entry was defined.
    pub fn definition(&self) -> ScriptContext {
        self.function()
            .map_or(self.script, |function| function.script)
    }

    pub const fn line(&self) -> i32 {
        self.line
    }
}

thread_local! {
    /// It stays at the end of the thread: a function that ends then would ask for other tables.
    static FRAMES: ManuallyDrop<RefCell<Vec<Frame>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// `SOURCING_LNUM`: the line of the last entry. It stands alone because every line that runs sets it.
static LINE: AtomicI32 = AtomicI32::new(0);

/// The line that runs in the last entry.
#[inline]
pub fn line() -> i32 {
    LINE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_line(line: i32) {
    LINE.store(line, Ordering::Relaxed);
}

/// `SOURCING_NAME`: the name of the last entry.
#[inline]
pub fn name() -> Option<Name> {
    FRAMES.with(|frames| frames.borrow().last()?.name.clone())
}

#[inline]
pub fn has_name() -> bool {
    FRAMES.with(|frames| {
        frames
            .borrow()
            .last()
            .is_some_and(|frame| frame.name.is_some())
    })
}

fn push_frame(frame: Frame) {
    let line = frame.line;
    FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        if let Some(outer) = frames.last_mut() {
            outer.line = self::line();
        }
        frames.push(frame);
    });
    set_line(line);
}

pub fn push(kind: Kind, name: Option<Name>, line: i32) {
    push_frame(Frame {
        kind,
        name,
        script: ScriptContext {
            id: 0,
            sequence: 0,
            line: 0,
            channel: 0,
        },
        line,
    });
}

/// Adds the entry `frame`, which [`top`] gave earlier.
pub fn push_again(frame: Frame) {
    push_frame(frame);
}

/// Ends the last entry. The one below all other ones stays.
#[inline]
pub fn pop() {
    let ended = FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        if frames.len() <= 1 {
            return None;
        }
        let ended = frames.pop();
        if let Some(outer) = frames.last() {
            set_line(outer.line);
        }
        ended
    });
    // The end of the name can be the end of a function, which must find the stack free.
    drop(ended);
}

/// The last entry with its line.
pub fn top() -> Option<Frame> {
    FRAMES.with(|frames| {
        let mut frame = frames.borrow().last()?.clone();
        frame.line = line();
        Some(frame)
    })
}

/// Gives the last entry, an autocommand, the name of the pattern that matched. True when it had one.
pub fn replace_name(name: Option<Name>) -> bool {
    let old = FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        core::mem::replace(&mut frames.last_mut()?.name, name)
    });
    old.is_some()
}

/// The command of the last entry, an autocommand, was defined at `script`.
pub fn set_definition(script: ScriptContext) {
    FRAMES.with(|frames| {
        if let Some(frame) = frames.borrow_mut().last_mut() {
            frame.script = script;
        }
    });
}

/// All entries with their lines, the outermost first.
pub fn frames() -> Vec<Frame> {
    let mut frames = FRAMES.with(|frames| frames.borrow().clone());
    if let Some(last) = frames.last_mut() {
        last.line = line();
    }
    frames
}

/// The room to keep for `len` entries when more than 500 are unused.
fn shrink_target(len: usize, capacity: usize) -> Option<usize> {
    if capacity - len <= 500 {
        return None;
    }
    let target = len + (len / 2).max(50);
    (target < capacity).then_some(target)
}

/// Gives back the room that a deep recursion left.
pub fn shrink() {
    FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        if let Some(target) = shrink_target(frames.len(), frames.capacity()) {
            frames.shrink_to(target);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_keeps_its_line_while_another_one_runs() {
        push(Kind::Top, None, 0);
        pop();
        push(Kind::Script, Some(Name::Fixed(c"a.vim")), 3);
        set_line(7);
        push(Kind::Autocmd, None, 0);
        assert!(!has_name());
        assert!(!replace_name(Some(Name::Shared(c"pattern".into()))));
        set_line(2);
        let all = frames();
        assert_eq!(all.iter().map(Frame::line).collect::<Vec<_>>(), [0, 7, 2]);
        assert_eq!(name().as_deref(), Some(c"pattern"));
        assert!(replace_name(None));
        let again = top().expect("an entry runs");
        pop();
        assert_eq!((line(), name().as_deref()), (7, Some(c"a.vim")));
        push_again(again);
        assert_eq!(line(), 2);
        pop();
        pop();
        pop();
        assert_eq!((line(), frames().len()), (0, 1));
    }

    #[test]
    fn room_is_given_back_only_when_much_is_unused() {
        assert_eq!(shrink_target(100, 600), None);
        assert_eq!(shrink_target(100, 601), Some(150));
        assert_eq!(shrink_target(10, 600), Some(60));
        assert_eq!(shrink_target(1200, 1701), None);
    }
}
