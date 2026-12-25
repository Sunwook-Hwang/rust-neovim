//! The command line that is being entered (nvim's `CmdlineInfo ccline`), one record per level.
//!
//! A command line opened from another one (CTRL-R =, `input()` in a mapping) gets a new record that
//! keeps the outer one as `previous`; leaving it makes the outer record current again. A record is
//! shared and its fields are cells: callbacks that run while a line is drawn or coloured read and
//! change the same line.
use crate::value::Callback;
use reovim_base::expand::Expand;
use std::{
    cell::{Cell, RefCell},
    ffi::CString,
    mem::ManuallyDrop,
    rc::Rc,
};

/// The bytes of a command line, NUL-terminated within a buffer that has room to type.
pub type CommandText = Rc<[Cell<u8>]>;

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
    text: RefCell<Option<CommandText>>,
    /// Bytes in use, without the NUL.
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

    /// Whether this record has a text: a command line is being entered on it.
    pub fn is_active(&self) -> bool {
        self.text.borrow().is_some()
    }

    pub(super) fn text(&self) -> Option<CommandText> {
        self.text.borrow().clone()
    }

    /// The text for code that still walks it by address; null when there is none. The address is
    /// good until the text is reallocated.
    pub(super) fn text_ptr(&self) -> *mut u8 {
        self.text
            .borrow()
            .as_ref()
            .map_or(core::ptr::null_mut(), |text| {
                text.as_ptr().cast_mut().cast()
            })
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
            .map_or(0, |text| text.len() as i32)
    }

    /// Replaces the content of `bytes` with the first `length` bytes.
    pub(super) fn read_into(&self, bytes: &mut Vec<u8>) {
        bytes.clear();
        if let Some(text) = self.text.borrow().as_ref() {
            let length = usize::try_from(self.length.get()).unwrap_or(0);
            bytes.extend(text[..length].iter().map(Cell::get));
        }
    }

    /// An empty text with room for `length` bytes and some typing.
    pub(super) fn allocate(&self, length: i32) {
        let size = if length < 80 {
            100
        } else {
            length as usize + 20
        };
        *self.text.borrow_mut() = Some(std::iter::repeat_n(Cell::new(0), size).collect());
    }

    /// Makes room for `length` bytes, keeping the text. Returns the old text when it moved.
    pub(super) fn grow(&self, length: i32) -> Option<CommandText> {
        let old = self.text()?;
        if (length as usize) < old.len() {
            return None;
        }
        self.allocate(length);
        if let Some(new) = self.text() {
            for (to, from) in new.iter().zip(&old[..self.length.get() as usize]) {
                to.set(from.get());
            }
        }
        Some(old)
    }

    /// Replaces the text, up to its first NUL.
    pub(super) fn set_text(&self, bytes: &[u8]) {
        let end = bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(bytes.len());
        let padding = std::iter::repeat_n(0, bytes.len() + 1 - end);
        let text = bytes[..end].iter().copied().chain(padding).map(Cell::new);
        *self.text.borrow_mut() = Some(text.collect());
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

fn address_of(text: &RefCell<Option<CString>>) -> *const u8 {
    text.borrow()
        .as_ref()
        .map_or(core::ptr::null(), |text| text.as_ptr().cast())
}

thread_local! {
    // Read for every key and every cell drawn: without a destructor the access is one load.
    static CURRENT: ManuallyDrop<RefCell<Option<Rc<CommandLine>>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
}

/// The record of the innermost command line; it has no text when none is being entered.
pub fn current() -> Rc<CommandLine> {
    CURRENT.with(|current| {
        Rc::clone(
            current
                .borrow_mut()
                .get_or_insert_with(|| Rc::new(CommandLine::new(None))),
        )
    })
}

fn set_current(line: Rc<CommandLine>) {
    CURRENT.with(|current| current.replace(Some(line)));
}

/// Makes a fresh record current. The line that was being entered, if any, becomes its `previous`
/// and is returned for `end`.
pub(super) fn begin() -> Option<Rc<CommandLine>> {
    CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        if let Some(line) = current.as_mut().filter(|line| !line.is_active())
            && let Some(unused) = Rc::get_mut(line)
        {
            *unused = CommandLine::new(None);
            return None;
        }
        let outer = current.take().filter(|line| line.is_active());
        *current = Some(Rc::new(CommandLine::new(outer.clone())));
        outer
    })
}

/// Goes back to the record `begin` returned.
pub(super) fn end(outer: Rc<CommandLine>) {
    set_current(outer);
}
