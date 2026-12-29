//! State of one command-line completion (`expand_T`) and the kinds of thing it can complete.
use crate::{Position, found_names::FoundNames, options_consts::OptionContext};
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_int},
    ops::Deref,
};
use std::{ffi::CString, rc::Rc};

// `xp_context` values: what the text at the cursor completes to (`EXPAND_*` of cmdexpand_defs.h).
pub const UNSUCCESSFUL: i32 = -2;
pub const NOTHING: i32 = 0;
pub const COMMANDS: i32 = 1;
pub const FILES: i32 = 2;
pub const DIRECTORIES: i32 = 3;
pub const SETTINGS: i32 = 4;
pub const BOOL_SETTINGS: i32 = 5;
pub const TAGS: i32 = 6;
pub const OLD_SETTING: i32 = 7;
pub const HELP: i32 = 8;
pub const BUFFERS: i32 = 9;
pub const EVENTS: i32 = 10;
pub const MENUS: i32 = 11;
pub const SYNTAX: i32 = 12;
pub const HIGHLIGHT: i32 = 13;
pub const AUGROUP: i32 = 14;
pub const USER_VARS: i32 = 15;
pub const MAPPINGS: i32 = 16;
pub const TAGS_LISTFILES: i32 = 17;
pub const FUNCTIONS: i32 = 18;
pub const USER_FUNC: i32 = 19;
pub const EXPRESSION: i32 = 20;
pub const MENUNAMES: i32 = 21;
pub const ENV_VARS: i32 = 26;
pub const LANGUAGE: i32 = 27;
pub const USER_DEFINED: i32 = 30;
pub const USER_LIST: i32 = 31;
pub const SHELLCMD: i32 = 33;
pub const SIGN: i32 = 34;
pub const FILETYPE: i32 = 36;
pub const FILES_IN_PATH: i32 = 37;
pub const OWNSYNTAX: i32 = 38;
pub const LOCALES: i32 = 39;
pub const HISTORY: i32 = 40;
pub const USER: i32 = 41;
pub const SYNTIME: i32 = 42;
pub const ARGLIST: i32 = 47;
pub const BREAKPOINT: i32 = 49;
pub const SCRIPTNAMES: i32 = 50;
pub const STRING_SETTING: i32 = 52;
pub const SETTING_SUBTRACT: i32 = 53;
pub const ARGOPT: i32 = 54;
pub const KEYMAP: i32 = 55;
pub const DIRS_IN_CDPATH: i32 = 56;
pub const SHELLCMDLINE: i32 = 57;
pub const FINDFUNC: i32 = 58;
pub const FILETYPECMD: i32 = 59;
pub const PATTERN_IN_BUF: i32 = 60;

/// `xp_prefix`: the text before the pattern was "no" or "inv" (`:set noic`).
pub const PREFIX_NO: i32 = 1;
pub const PREFIX_INV: i32 = 2;

/// The user command that a name typed on the command line stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserCommandMatch {
    /// Defined in the current buffer; else for all buffers.
    pub buffer_local: bool,
    pub index: i32,
    pub flags: u32,
    pub address: i32,
    /// Bytes of the name that belong to the command (digits after them are its count), or `None`
    /// when the name also abbreviates another command.
    pub name_length: Option<usize>,
    /// The name is the command's full name.
    pub exact: bool,
}

/// The pattern of a completion: the text being completed, from the pattern on. It shares the text,
/// so it stays as it is while a callback runs that starts the same completion again.
pub struct Pattern {
    text: Rc<CString>,
    start: usize,
}

impl Deref for Pattern {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.text.as_bytes_with_nul()[self.start..])
            .expect("the text ends with a NUL")
    }
}

/// Where the name of a getter goes.
pub type TakeName<'a> = dyn FnMut(&CStr) + 'a;

/// `CompleteListItemGetter`: gives the name at an index to the third argument, once. False behind
/// the last name; an empty name is one to pass over.
pub type NameGetter = fn(&Expand, i32, &mut TakeName<'_>) -> bool;

/// A [`NameGetter`] that holds something of its own.
pub type NameSource<'a> = dyn Fn(&Expand, i32, &mut TakeName<'_>) -> bool + 'a;

/// Gives `name` to `take`; false when there is none.
pub fn give(name: Option<&CStr>, take: &mut TakeName<'_>) -> bool {
    name.map(take).is_some()
}

/// What a C entry returns for the name of `getter` at `index`: where it is, null behind the last.
/// The owner of the name decides how long it stays there; one that the getter puts together stays
/// until the next one. The caller's `expand_T` is not an [`Expand`], so there is one for all of them.
pub fn name_address(getter: NameGetter, index: i32) -> *mut u8 {
    thread_local!(static CALLER: Expand = const { Expand::empty() });
    let mut address = core::ptr::null_mut();
    CALLER.with(|xp| {
        getter(xp, index, &mut |name| {
            address = name.as_ptr().cast_mut().cast()
        })
    });
    address
}

/// `expand_T`: the state of one completion. It owns a copy of the text being completed, and the
/// pattern is an offset into it. A command line that changes after the copy was made is read by
/// its owner from that offset on.
///
/// Every field is a `Cell` because a completion is shared while it runs: the command line keeps a
/// reference to it, and a user's completion function reads it again through `getcmdcompltype()` or
/// `getcmdcomplpat()`.
///
/// No code reads a field by its offset.
pub struct Expand {
    /// The text being completed, also what is after the cursor (`xp_line`).
    text: RefCell<Option<Rc<CString>>>,
    /// Where the text that the context parsers see ends: at the cursor.
    end: Cell<usize>,
    /// Where the command that the context parsers look at starts.
    command: Cell<usize>,
    /// Where the pattern starts (`xp_pattern`); `None` before a parser found one.
    start: Cell<Option<usize>>,
    /// The first two bytes of the pattern, which the getters look at for every match.
    head: Cell<[u8; 2]>,
    pub context: Cell<i32>,
    pub pattern_length: Cell<usize>,
    pub prefix: Cell<i32>,
    /// The function of `custom` and `customlist`.
    argument: RefCell<Option<Rc<CStr>>>,
    pub lua_ref: Cell<c_int>,
    /// Where a script-local completion function was defined.
    pub script_context: Cell<OptionContext>,
    pub backslash: Cell<i32>,
    pub shell: Cell<bool>,
    pub column: Cell<i32>,
    pub selected: Cell<i32>,
    /// The text that the first match replaced, to go back to.
    original: RefCell<Option<Rc<CString>>>,
    /// What was found; `None` before a search and after its result was dropped. The popup menu
    /// shares it.
    matches: RefCell<Option<Rc<FoundNames>>>,
    /// The last search found names, also when they were dropped since.
    found: Cell<bool>,
    /// The name a getter made up last; see `give_name`.
    pub buffer: RefCell<[u8; 256]>,
    pub search_direction: Cell<i32>,
    pub pre_incsearch_position: Cell<Position>,
}

impl Expand {
    /// The state before a command line is looked at: nothing to complete and no match list yet.
    pub const fn empty() -> Self {
        Self {
            text: RefCell::new(None),
            end: Cell::new(0),
            command: Cell::new(0),
            start: Cell::new(None),
            head: Cell::new([0; 2]),
            context: Cell::new(NOTHING),
            pattern_length: Cell::new(0),
            prefix: Cell::new(0),
            argument: RefCell::new(None),
            lua_ref: Cell::new(0),
            script_context: Cell::new(OptionContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            }),
            backslash: Cell::new(0),
            shell: Cell::new(false),
            column: Cell::new(0),
            selected: Cell::new(0),
            original: RefCell::new(None),
            matches: RefCell::new(None),
            found: Cell::new(false),
            buffer: RefCell::new([0; 256]),
            search_direction: Cell::new(0),
            pre_incsearch_position: Cell::new(Position {
                line: 0,
                col: 0,
                extra: 0,
            }),
        }
    }

    /// The initial state for a completion of `context`.
    pub fn of(context: i32) -> Self {
        Self {
            context: Cell::new(context),
            ..Self::empty()
        }
    }

    /// Puts every field but the text back to its initial value.
    pub fn reset(&self) {
        let Self {
            text: _,
            end: _,
            command,
            start,
            head,
            context,
            pattern_length,
            prefix,
            argument,
            lua_ref,
            script_context,
            backslash,
            shell,
            column,
            selected,
            original,
            matches,
            found,
            buffer: _,
            search_direction,
            pre_incsearch_position,
        } = Self::empty();
        self.command.swap(&command);
        self.start.swap(&start);
        self.head.swap(&head);
        self.context.swap(&context);
        self.pattern_length.swap(&pattern_length);
        self.prefix.swap(&prefix);
        self.argument.swap(&argument);
        self.lua_ref.swap(&lua_ref);
        self.script_context.swap(&script_context);
        self.backslash.swap(&backslash);
        self.shell.swap(&shell);
        self.column.swap(&column);
        self.selected.swap(&selected);
        self.original.swap(&original);
        self.matches.swap(&matches);
        self.found.swap(&found);
        self.search_direction.swap(&search_direction);
        self.pre_incsearch_position.swap(&pre_incsearch_position);
    }

    /// The function that finds the names of a `custom` or `customlist` completion. It stays as it is
    /// when the function deletes the command that it completes.
    pub fn argument(&self) -> Option<Rc<CStr>> {
        self.argument.borrow().clone()
    }

    pub fn set_argument(&self, argument: Option<&CStr>) {
        self.argument.replace(argument.map(Rc::from));
    }

    /// How many names were found; -1 before a search.
    pub fn file_count(&self) -> i32 {
        self.matches
            .borrow()
            .as_ref()
            .map_or(-1, |found| found.len() as i32)
    }

    /// What was found; the list stays as it is while a callback completes something else.
    pub fn matches(&self) -> Option<Rc<FoundNames>> {
        self.matches.borrow().clone()
    }

    /// Makes `found` the result of the completion.
    pub fn set_matches(&self, found: FoundNames) {
        self.found.set(!found.is_empty());
        self.matches.replace(Some(Rc::new(found)));
    }

    /// Drops the result of the completion and the text it replaced.
    pub fn clear_matches(&self) {
        self.matches.take();
        self.original.take();
    }

    /// True when the last search found names, also after [`Expand::clear_matches`].
    pub fn found_names(&self) -> bool {
        self.found.get()
    }

    /// The text that the first match replaced.
    pub fn original(&self) -> Option<Rc<CString>> {
        self.original.borrow().clone()
    }

    /// Notes the text that the first match replaces.
    pub fn set_original(&self, original: Option<CString>) {
        self.original.replace(original.map(Rc::new));
    }

    /// Takes a copy of `text`, up to its first NUL, as the text to complete at byte `end`. The
    /// result is the part before `end`, which the context parsers look at.
    pub fn begin(&self, text: &[u8], end: usize) -> Rc<CString> {
        let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
        let end = end.min(text.len());
        let owned = |bytes: &[u8]| Rc::new(CString::new(bytes).expect("cut at the first NUL"));
        let whole = owned(text);
        self.end.set(end);
        self.start.set(None);
        self.head.set([0; 2]);
        self.text.replace(Some(Rc::clone(&whole)));
        if end == text.len() {
            whole
        } else {
            owned(&text[..end])
        }
    }

    /// Gives the name that `parts` make, one after the other, to `take`. What does not fit into
    /// the buffer of the names is cut off.
    pub fn give_name(&self, parts: [&[u8]; 2], take: &mut TakeName<'_>) {
        let mut buffer = self.buffer.borrow_mut();
        let mut length = 0;
        for part in parts {
            let part = &part[..part.len().min(buffer.len() - 1 - length)];
            buffer[length..length + part.len()].copy_from_slice(part);
            length += part.len();
        }
        buffer[length] = 0;
        take(CStr::from_bytes_until_nul(&buffer[..=length]).unwrap_or_default());
    }

    /// The text being completed.
    pub fn text(&self) -> Option<Rc<CString>> {
        self.text.borrow().clone()
    }

    /// Notes that `command`, the end of the text, is the command to look at next.
    pub fn set_command(&self, command: &CStr) {
        self.command.set(self.end.get() - command.count_bytes());
    }

    /// Where the pattern starts in the command that the parsers look at.
    pub fn start_in_command(&self) -> usize {
        self.start.get().unwrap_or(0) - self.command.get()
    }

    /// Where the pattern starts in the text.
    pub fn start(&self) -> Option<usize> {
        self.start.get()
    }

    /// Makes the text from byte `start` on the pattern.
    pub fn set_start(&self, start: usize) {
        let text = self.text.borrow();
        let pattern = text
            .as_ref()
            .map_or(&[][..], |text| &text.as_bytes()[start..]);
        let byte = |index| pattern.get(index).copied().unwrap_or(0);
        self.head.set([byte(0), byte(1)]);
        self.start.set(Some(start));
    }

    /// The pattern, with the text after the cursor.
    pub fn pattern(&self) -> Option<Pattern> {
        Some(Pattern {
            text: self.text()?,
            start: self.start.get()?,
        })
    }

    /// The first two bytes of the pattern, 0 where it is shorter.
    pub fn pattern_head(&self) -> [u8; 2] {
        self.head.get()
    }

    /// Completes `context` with the text of `argument` from byte `offset` on as the pattern.
    pub fn complete(&self, context: i32, argument: &CStr, offset: usize) {
        self.context.set(context);
        self.set_pattern(argument, offset);
    }

    /// Makes the text of `argument` from byte `offset` on the pattern to complete. `argument` is
    /// the end of the text that `begin` gave back. Without such a text it is the whole text.
    pub fn set_pattern(&self, argument: &CStr, offset: usize) {
        let length = argument.count_bytes();
        if self.text.borrow().is_none() {
            self.begin(argument.to_bytes(), length);
        }
        self.set_start(self.end.get() - (length - offset));
    }

    /// Moves the start of the pattern by `bytes`. A negative number takes text before the pattern
    /// back into it, at most to the start of the text.
    pub fn move_pattern(&self, bytes: isize) {
        if let Some(start) = self.start.get() {
            self.set_start(start.saturating_add_signed(bytes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(xp: &Expand) -> Vec<u8> {
        xp.pattern().expect("a pattern").to_bytes().to_vec()
    }

    #[test]
    fn a_written_name_is_cut_to_the_room() {
        let xp = Expand::empty();
        let name = |parts: [&[u8]; 2]| {
            let mut given = Vec::new();
            xp.give_name(parts, &mut |name| given.extend_from_slice(name.to_bytes()));
            given
        };
        assert_eq!(name([b"-", b"BufRead"]), b"-BufRead");
        assert_eq!(name([b"@", b""]), b"@");
        let long = name([&[b'x'; 200], &[b'y'; 200]]);
        assert_eq!((long.len(), long[199], long[254]), (255, b'x', b'y'));
    }

    #[test]
    fn complete_makes_the_end_of_the_argument_the_pattern() {
        let xp = Expand::empty();
        let argument = c"messages en_US";
        xp.complete(LOCALES, argument, 9);
        assert_eq!(xp.context.get(), LOCALES);
        assert_eq!((pattern(&xp), xp.start()), (b"en_US".to_vec(), Some(9)));
        assert_eq!(xp.pattern_head(), *b"en");
        // The end of the argument is a valid, empty pattern.
        xp.set_pattern(argument, argument.count_bytes());
        assert_eq!((pattern(&xp), xp.start()), (Vec::new(), Some(14)));
        assert_eq!(xp.pattern_head(), [0, 0]);
    }

    #[test]
    fn a_parser_sees_the_text_before_the_cursor_and_the_pattern_goes_on_after_it() {
        let xp = Expand::empty();
        let seen = xp.begin(b"echo|set bg=dark", 12);
        assert_eq!(seen.to_bytes(), b"echo|set bg=");
        let command = c"set bg=";
        xp.set_command(command);
        xp.set_pattern(command, 7);
        assert_eq!((pattern(&xp), xp.start()), (b"dark".to_vec(), Some(12)));
        assert_eq!(xp.start_in_command(), 7);
    }

    #[test]
    fn a_pattern_outlives_a_new_start_of_its_completion() {
        let xp = Expand::empty();
        xp.begin(b"edit a", 6);
        xp.set_start(5);
        let old = xp.pattern().expect("a pattern");
        xp.begin(b"b\0c", 9);
        assert!(xp.pattern().is_none());
        assert_eq!(old.to_bytes(), b"a");
        assert_eq!(xp.text().expect("a text").to_bytes(), b"b");
    }

    #[test]
    fn move_pattern_moves_the_start_within_the_text() {
        let xp = Expand::empty();
        xp.set_pattern(c"lua vim.api.nvim_", 4);
        xp.move_pattern(8);
        assert_eq!(pattern(&xp), b"nvim_");
        xp.move_pattern(-4);
        assert_eq!(pattern(&xp), b"api.nvim_");
        xp.move_pattern(-90);
        assert_eq!(xp.start(), Some(0));
    }

    #[test]
    fn a_shared_state_is_changed_and_reset_through_any_reference() {
        let xp = Expand::of(FILES);
        let published = &xp;
        xp.complete(HELP, c"help me", 5);
        xp.selected.set(3);
        assert_eq!(
            (published.context.get(), published.selected.get()),
            (HELP, 3)
        );
        let mut found = FoundNames::default();
        found.push(b"help");
        published.set_matches(found);
        published.set_original(Some(c"he".to_owned()));
        assert_eq!(xp.file_count(), 1);
        published.reset();
        assert_eq!((xp.context.get(), xp.selected.get()), (NOTHING, 0));
        assert_eq!((xp.file_count(), xp.original()), (-1, None));
        assert!(xp.pattern().is_none());
    }
}

/// How a prompt may be answered other than with a line that ends with <CR>.
#[derive(Default)]
pub struct PromptKeys<'a> {
    /// The first key is the answer.
    pub one_key: bool,
    /// The caller takes mouse clicks; set when a click was the answer.
    pub mouse_used: Option<&'a mut bool>,
}
