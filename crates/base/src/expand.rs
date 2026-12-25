//! State of one command-line completion (`expand_T`) and the kinds of thing it can complete.
use crate::{Position, options_consts::OptionContext};
use core::{
    cell::Cell,
    ffi::{CStr, c_int, c_void},
    mem::{offset_of, size_of},
    ptr,
};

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

/// `expand_T`: the state of one completion. The pattern and the line point into the text being
/// completed, which outlives the completion; the match list and the original text are owned and
/// released by `ExpandCleanup`.
///
/// Every field is a `Cell` because a completion is shared while it runs: the command line keeps a
/// reference to it, and a user's completion function reads it again through `getcmdcompltype()` or
/// `getcmdcomplpat()`.
#[repr(C)]
pub struct Expand {
    pub pattern: Cell<*const u8>,
    pub context: Cell<i32>,
    pub pattern_length: Cell<usize>,
    pub prefix: Cell<i32>,
    pub argument: Cell<*mut u8>,
    pub lua_ref: Cell<c_int>,
    /// Where a script-local completion function was defined.
    pub script_context: Cell<OptionContext>,
    pub backslash: Cell<i32>,
    pub shell: Cell<bool>,
    pub file_count: Cell<i32>,
    pub column: Cell<i32>,
    pub selected: Cell<i32>,
    pub original: Cell<*mut u8>,
    pub files: Cell<*mut *mut u8>,
    pub line: Cell<*const u8>,
    pub buffer: Cell<[u8; 256]>,
    pub search_direction: Cell<i32>,
    pub pre_incsearch_position: Cell<Position>,
}

const _: () = {
    assert!(size_of::<Expand>() == 392);
    assert!(offset_of!(Expand, context) == crate::options_consts::EXPAND_CONTEXT);
    assert!(offset_of!(Expand, pattern_length) == crate::options_consts::EXPAND_PATTERN_LENGTH);
    assert!(offset_of!(Expand, prefix) == crate::options_consts::EXPAND_PREFIX);
    assert!(offset_of!(Expand, argument) == crate::options_consts::EXPAND_ARGUMENT);
    assert!(offset_of!(Expand, script_context) == crate::options_consts::EXPAND_SCRIPT_CONTEXT);
    assert!(offset_of!(Expand, backslash) == crate::options_consts::EXPAND_BACKSLASH);
    assert!(offset_of!(Expand, shell) == crate::options_consts::EXPAND_SHELL);
    assert!(offset_of!(Expand, file_count) == crate::options_consts::EXPAND_FILE_COUNT);
    assert!(offset_of!(Expand, column) == crate::options_consts::EXPAND_COLUMN);
    assert!(offset_of!(Expand, selected) == crate::options_consts::EXPAND_SELECTED);
    assert!(offset_of!(Expand, original) == crate::options_consts::EXPAND_ORIGINAL);
    assert!(offset_of!(Expand, files) == crate::options_consts::EXPAND_FILES);
    assert!(offset_of!(Expand, line) == crate::options_consts::EXPAND_LINE);
    assert!(offset_of!(Expand, search_direction) == crate::options_consts::EXPAND_SEARCH_DIRECTION);
};

impl Expand {
    /// The all-zero state.
    pub const fn empty() -> Self {
        Self {
            pattern: Cell::new(ptr::null()),
            context: Cell::new(NOTHING),
            pattern_length: Cell::new(0),
            prefix: Cell::new(0),
            argument: Cell::new(ptr::null_mut()),
            lua_ref: Cell::new(0),
            script_context: Cell::new(OptionContext {
                id: 0,
                sequence: 0,
                line: 0,
                channel: 0,
            }),
            backslash: Cell::new(0),
            shell: Cell::new(false),
            file_count: Cell::new(0),
            column: Cell::new(0),
            selected: Cell::new(0),
            original: Cell::new(ptr::null_mut()),
            files: Cell::new(ptr::null_mut()),
            line: Cell::new(ptr::null()),
            buffer: Cell::new([0; 256]),
            search_direction: Cell::new(0),
            pre_incsearch_position: Cell::new(Position {
                line: 0,
                col: 0,
                extra: 0,
            }),
        }
    }

    /// The state before a command line is looked at: nothing to complete and no match list yet.
    pub const fn initial() -> Self {
        Self {
            file_count: Cell::new(-1),
            ..Self::empty()
        }
    }

    /// The initial state for a completion of `context`.
    pub const fn of(context: i32) -> Self {
        Self {
            context: Cell::new(context),
            ..Self::initial()
        }
    }

    /// The address of this completion, for the callers that still take an untyped `expand_T`.
    pub const fn as_raw(&self) -> *mut c_void {
        ptr::from_ref(self).cast_mut().cast()
    }

    /// Puts every field back to its initial value. The matches and the original text are not
    /// released: that is `ExpandCleanup`.
    pub fn reset(&self) {
        let Self {
            pattern,
            context,
            pattern_length,
            prefix,
            argument,
            lua_ref,
            script_context,
            backslash,
            shell,
            file_count,
            column,
            selected,
            original,
            files,
            line,
            buffer,
            search_direction,
            pre_incsearch_position,
        } = Self::initial();
        self.pattern.swap(&pattern);
        self.context.swap(&context);
        self.pattern_length.swap(&pattern_length);
        self.prefix.swap(&prefix);
        self.argument.swap(&argument);
        self.lua_ref.swap(&lua_ref);
        self.script_context.swap(&script_context);
        self.backslash.swap(&backslash);
        self.shell.swap(&shell);
        self.file_count.swap(&file_count);
        self.column.swap(&column);
        self.selected.swap(&selected);
        self.original.swap(&original);
        self.files.swap(&files);
        self.line.swap(&line);
        self.buffer.swap(&buffer);
        self.search_direction.swap(&search_direction);
        self.pre_incsearch_position.swap(&pre_incsearch_position);
    }

    /// Completes `context` with the text of `argument` from byte `offset` on as the pattern.
    pub fn complete(&self, context: i32, argument: &CStr, offset: usize) {
        self.context.set(context);
        self.set_pattern(argument, offset);
    }

    /// Makes the text of `argument` from byte `offset` on the pattern to complete.
    pub fn set_pattern(&self, argument: &CStr, offset: usize) {
        self.pattern
            .set(argument.to_bytes_with_nul()[offset..].as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_points_the_pattern_into_the_argument() {
        let xp = Expand::empty();
        let argument = c"messages en_US";
        xp.complete(LOCALES, argument, 9);
        assert_eq!(xp.context.get(), LOCALES);
        assert_eq!(xp.pattern.get(), argument.to_bytes()[9..].as_ptr());
        // The end of the argument is a valid, empty pattern.
        xp.set_pattern(argument, argument.count_bytes());
        assert_eq!(
            xp.pattern.get(),
            argument.to_bytes_with_nul()[14..].as_ptr()
        );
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
        published.reset();
        assert_eq!((xp.context.get(), xp.selected.get()), (NOTHING, 0));
        assert_eq!(xp.file_count.get(), -1);
        assert!(xp.pattern.get().is_null());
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
