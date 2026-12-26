//! The command line that is being entered (nvim's `CmdlineInfo ccline`), one record per level.
//!
//! A command line opened from another one (CTRL-R =, `input()` in a mapping) gets a new record that
//! keeps the outer one as `previous`; leaving it makes the outer record current again. A record is
//! shared and its fields are cells: callbacks that run while a line is drawn or coloured read and
//! change the same line.
use crate::value::{Callback, abi_types::Exarg, ex_command::ExCommand};
use reovim_base::command_text::EnteredText;
use reovim_base::expand::Expand;
use std::{
    cell::{Cell, Ref, RefCell},
    ffi::{CStr, CString},
    mem::ManuallyDrop,
    ops::Range,
    rc::Rc,
};

/// One coloured part of the command line, as byte columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommandColor {
    pub(super) start: i32,
    pub(super) end: i32,
    pub(super) highlight: i32,
}

/// The colours of the last text that was coloured.
#[derive(Default)]
pub(super) struct ColoredText {
    pub(super) prompt: u32,
    pub(super) text: Option<Vec<u8>>,
    pub(super) chunks: Vec<CommandColor>,
}

pub struct CommandLine {
    /// The bytes and their NUL.
    text: RefCell<Option<Vec<u8>>>,
    /// The text before the key that is running, to tell whether the key changed it.
    before_key: RefCell<Vec<u8>>,
    /// Bytes in use, without the NUL. It stays when the text is moved out.
    pub(super) length: Cell<i32>,
    pub(super) position: Cell<i32>,
    pub(super) screen_column: Cell<i32>,
    pub(super) first: Cell<i32>,
    pub(super) indent: Cell<i32>,
    pub(super) prompt: RefCell<Option<CString>>,
    pub(super) highlight: Cell<i32>,
    pub(super) overstrike: Cell<bool>,
    /// The expansion of the command line loop that is running on this record.
    pub(super) expansion: Cell<*const Expand>,
    pub(super) input_context: Cell<i32>,
    pub(super) input_argument: RefCell<Option<CString>>,
    pub(super) from_input: Cell<bool>,
    pub(super) replaced: Cell<bool>,
    pub(super) prompt_id: Cell<u32>,
    pub(super) highlight_callback: Cell<Callback>,
    pub(super) colored: RefCell<ColoredText>,
    pub(super) level: Cell<i32>,
    pub(super) previous: Option<Rc<CommandLine>>,
    /// The character shown at the cursor while CTRL-V, CTRL-K or CTRL-R waits for more keys, and
    /// whether the text after it is shifted.
    pub(super) special_char: Cell<i8>,
    pub(super) special_shift: Cell<bool>,
    pub(super) redraw_state: Cell<i32>,
    pub(super) one_key: Cell<bool>,
    /// Whether a mouse click answered the prompt; `None` when the caller does not ask for it.
    pub(super) mouse_used: Cell<Option<bool>>,
}

impl CommandLine {
    fn new(previous: Option<Rc<Self>>) -> Self {
        Self {
            text: RefCell::new(None),
            before_key: RefCell::new(Vec::new()),
            length: Cell::new(0),
            position: Cell::new(0),
            screen_column: Cell::new(0),
            first: Cell::new(0),
            indent: Cell::new(0),
            prompt: RefCell::new(None),
            highlight: Cell::new(0),
            overstrike: Cell::new(false),
            expansion: Cell::new(core::ptr::null()),
            input_context: Cell::new(0),
            input_argument: RefCell::new(None),
            from_input: Cell::new(false),
            replaced: Cell::new(false),
            prompt_id: Cell::new(0),
            highlight_callback: Cell::new(Callback::None),
            colored: RefCell::new(ColoredText::default()),
            level: Cell::new(0),
            previous,
            special_char: Cell::new(0),
            special_shift: Cell::new(false),
            redraw_state: Cell::new(0),
            one_key: Cell::new(false),
            mouse_used: Cell::new(None),
        }
    }

    /// Makes the record as new, for the next line; the buffer of `remember_text` is kept.
    fn reset(&mut self) {
        let mut before_key = self.before_key.take();
        before_key.clear();
        *self = Self::new(None);
        self.before_key = RefCell::new(before_key);
    }

    /// Whether this record has a text: a command line is being entered on it.
    pub fn is_active(&self) -> bool {
        self.text.borrow().is_some()
    }

    /// The text without its NUL; empty when there is none. Nothing that can change the command
    /// line may run while it is borrowed.
    pub(super) fn text(&self) -> Ref<'_, [u8]> {
        Ref::map(self.text.borrow(), |text| match text.as_deref() {
            Some([text @ .., _]) => text,
            _ => &[],
        })
    }

    /// The text up to its first NUL; see [`CommandLine::text`].
    pub(super) fn terminated_text(&self) -> Ref<'_, CStr> {
        Ref::map(self.text.borrow(), |text| {
            text.as_deref()
                .and_then(|text| CStr::from_bytes_until_nul(text).ok())
                .unwrap_or_default()
        })
    }

    /// The byte at `index`: 0 at the end of the text and after it.
    pub(super) fn byte(&self, index: i32) -> u8 {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.text().get(index).copied().unwrap_or(0)
    }

    /// Writes the byte at `index`, the closing NUL included, and returns the old one. The length
    /// stays.
    pub(super) fn replace_byte(&self, index: i32, byte: u8) -> u8 {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let mut text = self.text.borrow_mut();
        let place = text.as_mut().and_then(|text| text.get_mut(index));
        place.map_or(0, |place| core::mem::replace(place, byte))
    }

    /// Lends the text to `read` as the command line of `ex`; `None` when there is none. `read` may
    /// write over bytes of it. Nothing that reads the command line may run meanwhile.
    pub(super) fn with_command<R>(
        &self,
        ex: &mut Exarg,
        read: impl FnOnce(&mut ExCommand<'_>) -> R,
    ) -> Option<R> {
        let mut text = self.text.borrow_mut();
        let mut command = ExCommand::with_line(ex, text.as_mut()?, 0)?;
        Some(read(&mut command))
    }

    /// Puts `with` in place of the bytes in `range`, as far as the text has them.
    pub(super) fn replace_range(&self, range: Range<i32>, with: &[u8]) {
        let mut text = self.text.borrow_mut();
        let Some(text) = text.as_mut() else { return };
        let length = text.len() - 1;
        let end = usize::try_from(range.end).unwrap_or(0).min(length);
        let start = usize::try_from(range.start).unwrap_or(0).min(end);
        let old = text.len();
        let new = old - (end - start) + with.len();
        // The NUL moves with the text after the range.
        if new > old {
            text.resize(new, 0);
        }
        text.copy_within(end..old, start + with.len());
        text.truncate(new);
        text[start..start + with.len()].copy_from_slice(with);
        self.length.set(new as i32 - 1);
    }

    /// Puts the match `with` in place of the `typed` bytes from `start` on; the cursor and the text
    /// after it move along. Script code that ran since the match was looked for may have put another
    /// line here. That line gets as much longer or shorter as the match is than the typed text, and
    /// the match covers what it has from `start` on.
    pub(super) fn put_match(&self, start: usize, typed: usize, with: &[u8]) {
        let position = usize::try_from(self.position.get()).unwrap_or(0);
        if position == start + typed {
            self.replace_range(start as i32..position as i32, with);
            self.position.set((start + with.len()) as i32);
            return;
        }
        let mut line = self.text().to_vec();
        let moved = (position + with.len()).checked_sub(typed);
        let (Some(moved), Some(rest)) = (moved, line.get(position..).map(<[u8]>::to_vec)) else {
            return;
        };
        let length = moved + rest.len();
        line.resize(length.max(start + with.len()), 0);
        line[moved..length].copy_from_slice(&rest);
        line[start..start + with.len()].copy_from_slice(with);
        line.truncate(length);
        // What neither the line nor the match fills ends the line.
        let filled = line.iter().position(|&byte| byte == 0);
        line.truncate(filled.unwrap_or(length));
        self.replace_range(0..self.length.get(), &line);
        self.position.set(moved.min(line.len()) as i32);
    }

    /// A copy of the text as an allocated C string; null when there is none.
    pub(super) fn text_as_c_string(&self) -> *mut u8 {
        if self.is_active() {
            c_string(&self.text())
        } else {
            core::ptr::null_mut()
        }
    }

    /// Moves the text out, as the end of a command line does; the length stays.
    pub(super) fn take_text(&self) -> Option<EnteredText> {
        self.text.take().map(EnteredText::new)
    }

    /// The text for code that still reads it by address, up to its NUL; null when there is none.
    /// The address is good until the text changes its size.
    pub(super) fn text_ptr(&self) -> *const u8 {
        self.text
            .borrow()
            .as_ref()
            .map_or(core::ptr::null(), |text| text.as_ptr())
    }

    /// The prompt for code that reads it by address; null when there is none.
    pub(super) fn prompt_ptr(&self) -> *const u8 {
        address_of(&self.prompt)
    }

    /// The argument of the completion that `input()` asked for; null when there is none.
    pub(super) fn input_argument_ptr(&self) -> *const u8 {
        address_of(&self.input_argument)
    }

    /// The size of the text's buffer.
    pub(super) fn capacity(&self) -> i32 {
        self.text
            .borrow()
            .as_ref()
            .map_or(0, |text| text.capacity() as i32)
    }

    /// Replaces the content of `bytes` with the text.
    pub(super) fn read_into(&self, bytes: &mut Vec<u8>) {
        bytes.clear();
        bytes.extend_from_slice(&self.text());
    }

    /// Keeps the text as it is before a key.
    pub(super) fn remember_text(&self) {
        self.read_into(&mut self.before_key.borrow_mut());
    }

    /// Whether the text differs from the one `remember_text` kept.
    pub(super) fn text_changed(&self) -> bool {
        *self.text() != **self.before_key.borrow()
    }

    /// An empty text with room for `length` bytes and some typing.
    pub(super) fn allocate(&self, length: i32) {
        let mut text = Vec::with_capacity(buffer_size(length));
        text.push(0);
        *self.text.borrow_mut() = Some(text);
        self.length.set(0);
    }

    /// Makes room for `length` bytes, keeping the text. Returns the address the text had when it
    /// may have moved.
    pub(super) fn grow(&self, length: i32) {
        let mut text = self.text.borrow_mut();
        if let Some(text) = text.as_mut()
            && (length as usize) >= text.capacity()
        {
            text.reserve_exact(buffer_size(length) - text.len());
        }
    }

    /// Replaces the text, up to its first NUL.
    pub(super) fn set_text(&self, bytes: &[u8]) {
        let end = bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(bytes.len());
        let mut text = Vec::with_capacity(buffer_size(bytes.len() as i32));
        text.extend_from_slice(&bytes[..end]);
        text.resize(bytes.len() + 1, 0);
        *self.text.borrow_mut() = Some(text);
        self.length.set(bytes.len() as i32);
    }

    pub(super) fn clear_text(&self) {
        *self.text.borrow_mut() = None;
        self.length.set(0);
    }

    /// Gives up the text without touching the length, as the end of a command line does.
    pub(super) fn release_text(&self) {
        *self.text.borrow_mut() = None;
    }
}

/// The size of a buffer for `length` bytes and some typing.
fn buffer_size(length: i32) -> usize {
    if length < 80 {
        100
    } else {
        length as usize + 20
    }
}

fn address_of(text: &RefCell<Option<CString>>) -> *const u8 {
    text.borrow()
        .as_ref()
        .map_or(core::ptr::null(), |text| text.as_ptr().cast())
}

/// `text` as an allocated C string; it is freed with `xfree`.
fn c_string(text: &[u8]) -> *mut u8 {
    // SAFETY: `text` is readable for its length.
    unsafe { crate::allocation::xmemdupz(text.as_ptr().cast(), text.len()) }
}

/// The entered text for callers that keep a C string; null when the line was left.
pub(super) fn entered_c_string(text: Option<EnteredText>) -> *mut u8 {
    text.map_or(core::ptr::null_mut(), |text| c_string(text.bytes()))
}

/// The command lines of the editor.
struct Levels {
    /// The innermost one, which leads to the others.
    current: Option<Rc<CommandLine>>,
    /// The record of the last nested line that ended, unused, for the next one.
    spare: Option<Rc<CommandLine>>,
}

thread_local! {
    // Read for every key and every cell drawn: without a destructor the access is one load.
    static LEVELS: ManuallyDrop<RefCell<Levels>> =
        const { ManuallyDrop::new(RefCell::new(Levels { current: None, spare: None })) };
}

/// The record of the innermost command line; it has no text when none is being entered.
pub fn current() -> Rc<CommandLine> {
    LEVELS.with(|levels| {
        if let Some(line) = &levels.borrow().current {
            return Rc::clone(line);
        }
        let line = Rc::new(CommandLine::new(None));
        levels.borrow_mut().current = Some(Rc::clone(&line));
        line
    })
}

/// Lends the record of the innermost command line to `read`; none before the first one began.
/// `read` must not begin or end a command line.
pub(super) fn with_current<R>(read: impl FnOnce(&CommandLine) -> R) -> Option<R> {
    LEVELS.with(|levels| levels.borrow().current.as_deref().map(read))
}

/// Lends the line that has a text to `read`: the innermost one or, from a prompt that has no text
/// yet, the outer one. `read` must not begin or end a command line.
pub(super) fn with_active<R>(read: impl FnOnce(&CommandLine) -> R) -> Option<R> {
    LEVELS.with(|levels| {
        let levels = levels.borrow();
        let line = levels.current.as_ref()?;
        if line.is_active() {
            return Some(read(line));
        }
        line.previous
            .as_ref()
            .filter(|line| line.is_active())
            .map(|line| read(line))
    })
}

/// Makes a fresh record current. The line that was being entered, if any, becomes its `previous`
/// and is returned for `end`.
pub(super) fn begin() -> Option<Rc<CommandLine>> {
    LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        if let Some(line) = levels.current.as_mut().filter(|line| !line.is_active())
            && let Some(unused) = Rc::get_mut(line)
        {
            unused.reset();
            return None;
        }
        let outer = levels.current.take().filter(|line| line.is_active());
        let mut spare = levels.spare.take();
        let line = match spare.as_mut().and_then(Rc::get_mut) {
            Some(unused) => {
                unused.previous.clone_from(&outer);
                spare
            }
            None => Some(Rc::new(CommandLine::new(outer.clone()))),
        };
        levels.current = line;
        outer
    })
}

/// Ends `line` and goes back to the record `begin` returned.
pub(super) fn end(mut line: Rc<CommandLine>, outer: Rc<CommandLine>) {
    let ended = LEVELS.with(|levels| levels.borrow_mut().current.replace(outer));
    drop(ended);
    if let Some(unused) = Rc::get_mut(&mut line) {
        unused.reset();
        LEVELS.with(|levels| levels.borrow_mut().spare = Some(line));
    }
}
