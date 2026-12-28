//! Shared `#[repr(C)]` ABI data types and constants relocated to L1 (`R1a`) so lower layers
//! do not depend upward on `L3` (`regex`, `search`), `L4` (`command`, `expression`),
//! `L5` (`input`, `value::marks`), or `L6` (`screen`).

use crate::value::Callback;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};
use reovim_base::SyncCell;

// --- L3 (`regex`, `search::patterns`) ---

pub use reovim_text::regex_engine::Program;
pub use reovim_text::regex_types::Match;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SearchOffset {
    /// `/` or `?`.
    pub dir: u8,
    pub line: bool,
    pub end: bool,
    pub amount: i64,
}

impl SearchOffset {
    pub(crate) const FORWARD: Self = Self {
        dir: b'/',
        ..Self::NONE
    };
    pub(crate) const NONE: Self = Self {
        dir: 0,
        line: false,
        end: false,
        amount: 0,
    };
}

// --- L5 (`value::marks`, `input::buffer`) ---

pub use reovim_base::{Mark, MarkView};

#[repr(C)]
pub struct OperatorArguments {
    pub operation: i32,
    pub register: i32,
    pub motion: i32,
    pub force: i32,
    pub use_register_one: bool,
    pub inclusive: bool,
    pub end_adjusted: bool,
    pub start: Position,
    pub end: Position,
    pub cursor_start: Position,
    pub line_count: i32,
    pub empty: bool,
    pub visual: bool,
    pub start_column: i32,
    pub end_column: i32,
    pub previous_operator_count: i32,
    pub previous_count: i32,
    pub exclude_whitespace: bool,
}

/// The operator a Normal-mode command works for, the command itself and its counts.
///
/// The command owns the operator arguments, so whoever may use the command may use them too.
#[repr(C)]
pub struct CommandArguments {
    pub operator: OperatorArguments,
    pub prefix: i32,
    pub character: i32,
    pub next: i32,
    pub composing: [u8; 32],
    pub composing_length: i32,
    pub extra: i32,
    pub operator_count: i32,
    pub count: i32,
    pub count_one: i32,
    pub argument: i32,
    pub result: i32,
    pub search: *mut u8,
}

impl CommandArguments {
    pub const fn empty() -> Self {
        Self {
            operator: OperatorArguments::empty(),
            prefix: 0,
            character: 0,
            next: 0,
            composing: [0; 32],
            composing_length: 0,
            extra: 0,
            operator_count: 0,
            count: 0,
            count_one: 0,
            argument: 0,
            result: 0,
            search: core::ptr::null_mut(),
        }
    }

    /// Start the next command; the operator that waits for a motion stays.
    pub fn next_command(&mut self) {
        let operator = core::mem::replace(&mut self.operator, OperatorArguments::empty());
        *self = Self {
            operator,
            ..Self::empty()
        };
    }
}

/// Which lines of a file are read, and where they go in the current buffer.
#[derive(Clone, Copy)]
pub struct LinesToRead {
    /// The line of the buffer that they go below.
    pub below: i32,
    /// How many lines of the file come before the first one.
    pub skip: i32,
    /// At most this many.
    pub count: i32,
}

impl LinesToRead {
    /// All lines, below line `below`.
    pub const fn all(below: i32) -> Self {
        Self {
            below,
            skip: 0,
            count: i32::MAX,
        }
    }
}

impl Default for CommandArguments {
    fn default() -> Self {
        Self::empty()
    }
}

impl OperatorArguments {
    pub const fn empty() -> Self {
        const ZERO: Position = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        Self {
            operation: 0,
            register: 0,
            motion: 0,
            force: 0,
            use_register_one: false,
            inclusive: false,
            end_adjusted: false,
            start: ZERO,
            end: ZERO,
            cursor_start: ZERO,
            line_count: 0,
            empty: false,
            visual: false,
            start_column: 0,
            end_column: 0,
            previous_operator_count: 0,
            previous_count: 0,
            exclude_whitespace: false,
        }
    }
}

// --- L4 (`value::expression::evaluator::parser`, `command::ranges`) ---

pub use reovim_base::options_consts::OptionContext as ScriptContext;

pub use super::ex_command::Exarg;

impl Default for Exarg {
    fn default() -> Self {
        Self::new()
    }
}

// --- L6 (`screen`) ---

pub const WIN_RIGHTLEFT: usize = reovim_base::typed_refs::win::RIGHTLEFT.offset();

/// Transparent wrapper marking raw-pointer-bearing statics as `Sync` for Neovim's single-threaded
/// main-loop globals.
#[repr(transparent)]
pub struct SyncWrap<T>(pub T);

// SAFETY: Neovim editor state tables wrapped in `SyncWrap` are accessed on the main editor thread.
unsafe impl<T> Sync for SyncWrap<T> {}

// --- L2 (`storage::updates`) ---

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UpdateCallbacks {
    pub lines: i32,
    pub bytes: i32,
    pub tick: i32,
    pub detach: i32,
    pub reload: i32,
    pub utf_sizes: bool,
    pub preview: bool,
    /// Engine owning the five refs above (one listener never mixes engines).
    pub engine: crate::script::ScriptEngine,
}

pub use reovim_base::screen_grid::{GridView, ScreenGrid};

/// What a terminal tells its job. The channel of the job may close, or go, in each of these.
pub trait TerminalJob {
    fn pause(&self, _pause: bool) {}
    fn write(&self, bytes: &[u8]);
    fn resize(&self, _width: u16, _height: u16) {}
    fn resume(&self) {}
    /// The terminal ends, and calls nothing here after this.
    fn close(&self);
}

/// The job of a terminal and the size of the terminal.
#[derive(Clone)]
pub struct TerminalOptions {
    pub job: std::rc::Rc<dyn TerminalJob>,
    pub width: u16,
    pub height: u16,
    pub force_crlf: bool,
}

pub const PATH_FLAGS: u32 = reovim_base::paths::HOST_PATH_FLAGS;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiClientHandler {
    pub name: *const u8,
    pub function: Option<unsafe extern "C" fn(crate::script::api_object::ApiArray)>,
}

pub use reovim_base::marktree::decor::{NativeVec, VirtChunk};

// --- L6 `api::autocmd` (`Pattern`, `Command`, `Commands`) ---

/// Names the program of one [`Pattern`]; the autocommand registry owns the program itself.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternRegex(pub core::num::NonZeroU32);

/// What an autocommand pattern is compared with: file names, or one buffer (`<buffer=N>`). It is
/// nvim's `buflocal_nr`, whose 0 is no buffer number, so it cannot be mistaken for a buffer here.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternScope(Option<core::num::NonZeroI32>);

impl PatternScope {
    pub const FILE_NAMES: Self = Self(None);

    /// The scope of `<buffer=number>`.
    pub const fn buffer_local(number: i32) -> Self {
        Self(core::num::NonZeroI32::new(number))
    }

    /// The buffer of a buffer-local pattern.
    pub const fn buffer(self) -> Option<i32> {
        match self.0 {
            Some(number) => Some(number.get()),
            None => None,
        }
    }

    /// Whether this is the pattern of buffer `number`. A pattern for file names is of no buffer.
    pub fn is_of_buffer(self, number: i32) -> bool {
        self.buffer() == Some(number)
    }
}

#[repr(C)]
pub struct Pattern {
    pub refs: usize,
    pub pattern: *mut u8,
    /// `None` for buffer-local patterns and those matched without a regex.
    pub regex: Option<PatternRegex>,
    pub group: i32,
    pub len: i32,
    pub scope: PatternScope,
    pub allow_dirs: i8,
    /// `<event> Autocommands for "<pattern>"`, built when the pattern first
    /// fires; the execution stack borrows it while holding a reference.
    /// What the execution stack shows while a command of it runs, made at the first match.
    pub name: Option<std::rc::Rc<core::ffi::CStr>>,
}

#[repr(C)]
pub struct Command {
    pub pattern: *mut Pattern,
    pub id: i64,
    pub desc: *mut u8,
    pub command: *mut u8,
    pub callback: Callback,
    pub script: ScriptContext,
    pub once: bool,
    pub nested: bool,
}

#[repr(C)]
pub struct Commands {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Command,
}

/// What `nvim_create_autocmd()` defines for one event and one pattern.
pub struct AutocmdRequest<'a> {
    pub id: i64,
    pub event: i32,
    pub pattern: &'a [u8],
    pub group: i32,
    pub once: bool,
    pub nested: bool,
    pub desc: Option<&'a [u8]>,
    pub action: AutocmdAction<'a>,
}

/// What a new autocommand does. The callback is copied, the caller keeps its own.
#[derive(Clone, Copy)]
pub enum AutocmdAction<'a> {
    Command(&'a [u8]),
    Callback(&'a Callback),
}

/// Which autocommands of an event a list shows. `None` and no pattern at all ask for every one.
#[derive(Clone, Copy)]
pub struct AutocmdFilter<'a> {
    pub group: Option<i32>,
    pub id: Option<i64>,
    pub patterns: &'a [&'a [u8]],
}

/// One autocommand in a list. The texts are copies in the arena of the caller.
pub struct AutocmdRow {
    pub id: i64,
    pub group: i32,
    /// `None` outside of a group.
    pub group_name: Option<crate::script::api_object::ApiString>,
    pub desc: Option<crate::script::api_object::ApiString>,
    pub action: AutocmdRowAction,
    pub pattern: crate::script::api_object::ApiString,
    pub once: bool,
    /// The buffer of a buffer-local autocommand.
    pub buffer: Option<i32>,
}

/// What a listed autocommand does. The number of a script reference stays with the autocommand.
pub enum AutocmdRowAction {
    Command(crate::script::api_object::ApiString),
    /// The name of a Vimscript function or partial.
    Function(crate::script::api_object::ApiString),
    Script(crate::script::ScriptEngine, i32),
}
pub const B_P_AI: usize = reovim_base::typed_refs::buf::AUTOINDENT.offset();
pub const B_P_LISP: usize = reovim_base::typed_refs::buf::LISP.offset();
pub const B_P_PI: usize = reovim_base::typed_refs::buf::PRESERVEINDENT.offset();
pub const B_P_TS: usize = reovim_base::typed_refs::buf::TABSTOP_VALUE.offset();
pub const B_P_VTS_ARRAY: usize = reovim_base::window_consts::CLEANUP_B_P_VTS_ARRAY;

pub const BUFFER_CHARTAB: usize = reovim_base::typed_refs::buf::CHARTAB.offset();
pub const W_VALID_CURSOR: usize = reovim_base::typed_refs::win::VALID_CURSOR.offset();
pub const W_BOTFILL: usize = reovim_base::typed_refs::win::BOTFILL.offset();

pub use reovim_base::yank_register::YankRegister;

/// The part of one line that an operator works on: columns of a block, or the text between two
/// positions.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockSpan {
    /// Extra cells before the first and after the last character.
    pub startspaces: i32,
    pub endspaces: i32,
    /// Bytes of the text and the column it starts at.
    pub textlen: i32,
    pub textcol: i32,
    /// Screen columns of the first character in the block and after the last one.
    pub start_vcol: i32,
    pub end_vcol: i32,
    /// The line is too short to fit in the block.
    pub is_short: bool,
    /// The block lies within one character.
    pub is_one_char: bool,
    /// Cells and bytes of the white space before the block.
    pub pre_whitesp: i32,
    pub pre_whitesp_c: i32,
    /// Cells of the last and of the first character.
    pub end_char_vcols: i32,
    pub start_char_vcols: i32,
}

impl BlockSpan {
    /// Offset of the text in a line of `length` bytes; a column past the line counts from its start.
    pub fn offset(&self, length: usize) -> usize {
        usize::try_from(self.textcol).map_or(0, |col| if col <= length { col } else { 0 })
    }

    /// The text in `line`, a line without its NUL. A span can end past the line; its text cannot.
    pub fn text<'a>(&self, line: &'a [u8]) -> &'a [u8] {
        let from = &line[self.offset(line.len())..];
        &from[..from.len().min(usize::try_from(self.textlen).unwrap_or(0))]
    }
}

pub const LINE_COUNT_OFFSET: usize = reovim_base::typed_refs::buf::LINES.offset();

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandContextRule {
    pub action: i32,
    pub context: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CommandKeyRule {
    pub key: i32,
    pub action: i32,
}

#[repr(C)]
pub struct CommandExprError {
    pub message: *const u8,
    pub argument: *const u8,
    pub argument_length: i32,
}

#[repr(C)]
pub struct CommandExprAst {
    pub error: CommandExprError,
    pub root: *mut c_void,
}

/// The version of Vim that is written to swap files, the first of [`Versions`].
pub(crate) const VIM_VERSION: &CStr = c"8.1";

#[allow(non_upper_case_globals)]
pub static Versions: SyncCell<[*mut u8; 5]> = SyncCell::new([
    VIM_VERSION.as_ptr().cast_mut().cast(),
    c"8.2".as_ptr().cast_mut().cast(),
    c"9.0".as_ptr().cast_mut().cast(),
    c"9.1".as_ptr().cast_mut().cast(),
    c"9.2".as_ptr().cast_mut().cast(),
]);

#[allow(non_upper_case_globals)]
pub static longVersion: SyncCell<*mut u8> =
    SyncCell::new(crate::NVIM_LONG_VERSION.as_ptr().cast_mut().cast());

#[allow(non_upper_case_globals)]
pub static eval_msgpack_type_lists: SyncCell<[*const crate::value::List; 8]> =
    SyncCell::new([core::ptr::null(); 8]);

/// What to go back to after a buffer was entered for its autocommands; by default nothing.
#[derive(Default)]
#[repr(C)]
pub struct AutoCommandSave {
    /// `None`: no temporary window. No window has the handle 0.
    pub window_index: Option<reovim_base::aucmd_windows::AucmdSlot>,
    pub window_handle: i32,
    pub new_window: i32,
    pub previous_window: i32,
    pub buffer: reovim_base::buffer_store::BufferNumber,
    /// Id of the `globaldir` and `tp_localdir` stashed while the autocommand window runs
    /// (`reovim_events` keeps the strings).
    pub directories: u64,
    pub visual: bool,
    pub prompt: i32,
}

/// What reads the output of a channel: a callback, or a dictionary that gets all of it at the end.
#[derive(Debug, Default)]
pub struct CallbackReader {
    pub callback: crate::option_callbacks::HeldCallback,
    pub dict: Option<crate::value::owned::OwnedDict>,
    pub buffered: bool,
    pub forward_error: bool,
}

/// Where the bytes of a channel go to and come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelKind {
    Job,
    Socket,
    Stdio,
    Stderr,
    Internal,
}

/// What a channel is at this moment.
#[derive(Clone, Copy)]
pub struct ChannelFacts {
    pub kind: ChannelKind,
    /// The process of a job.
    pub process: Option<crate::event::proc::ProcId>,
    pub events: Option<crate::event::multiqueue::Queue>,
    pub is_rpc: bool,
    pub term: Option<reovim_base::terminal_id::TerminalId>,
}

/// A job for a new channel.
#[derive(Debug, Default)]
pub struct JobRequest {
    pub argv: Vec<std::ffi::CString>,
    /// The program, when it is not the first word.
    pub exepath: Option<std::ffi::CString>,
    pub out: CallbackReader,
    pub err: CallbackReader,
    pub on_exit: crate::option_callbacks::HeldCallback,
    pub pty: bool,
    pub rpc: bool,
    pub overlapped: bool,
    pub detach: bool,
    /// The job gets no pipe for its input.
    pub no_input: bool,
    pub cwd: Option<std::ffi::CString>,
    /// The size of a pseudo terminal; 0 takes the usual one.
    pub width: u16,
    pub height: u16,
    /// `None` for the environment of the editor.
    pub env: Option<crate::value::owned::OwnedDict>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeString {
    pub data: *mut u8,
    pub len: usize,
}

pub use reovim_base::options_consts::{OptionData, OptionString, OptionValue};

#[repr(C)]
#[derive(Clone, Copy)]
pub union EvalFuncData {
    pub float_func: unsafe extern "C" fn(f64) -> f64,
    pub api_handler: *const c_void,
    pub null: *const c_void,
}

#[cfg(test)]
mod tests {
    use super::{BlockSpan, CommandArguments, OperatorArguments};

    #[test]
    fn span_text_stays_in_the_line() {
        let span = |textcol, textlen| BlockSpan {
            textcol,
            textlen,
            ..BlockSpan::default()
        };
        assert_eq!(span(1, 2).text(b"abcd"), b"bc");
        assert_eq!(span(2, 9).text(b"abcd"), b"cd");
        assert_eq!(span(4, 1).text(b"abcd"), b"");
        // A column past the line reads from its start.
        assert_eq!(span(5, 2).text(b"abcd"), b"ab");
        assert_eq!(span(0, 1).text(b""), b"");
    }

    #[test]
    fn next_command_keeps_the_operator_only() {
        let mut command = CommandArguments {
            operator: OperatorArguments {
                operation: 3,
                register: 97,
                previous_count: 4,
                ..OperatorArguments::empty()
            },
            character: 100,
            count: 7,
            composing_length: 2,
            ..CommandArguments::empty()
        };
        command.next_command();
        assert_eq!(command.operator.operation, 3);
        assert_eq!(command.operator.register, 97);
        assert_eq!(command.operator.previous_count, 4);
        assert_eq!((command.character, command.count), (0, 0));
        assert_eq!(command.composing_length, 0);
        assert!(command.search.is_null());
    }
}
