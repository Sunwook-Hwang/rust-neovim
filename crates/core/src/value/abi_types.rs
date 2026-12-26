//! Shared `#[repr(C)]` ABI data types and constants relocated to L1 (`R1a`) so lower layers
//! do not depend upward on `L3` (`regex`, `search`), `L4` (`command`, `expression`),
//! `L5` (`input`, `value::marks`), or `L6` (`screen`).

use crate::value::Callback;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_void};
use reovim_base::{
    SyncCell,
    line_source::{LineSource, SourceKind},
};

// --- L3 (`regex`, `search::patterns`) ---

pub use reovim_text::regex_types::Match;
pub use reovim_text::regex_types::Prog;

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

/// `SearchPattern` of the C entry points; the editor keeps `search::patterns::Pattern`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SearchPattern {
    pub pattern: *mut u8,
    pub len: usize,
    pub magic: bool,
    pub no_scs: bool,
    pub timestamp: u64,
    pub offset: SearchOffset,
    pub additional: *mut c_void,
}

// --- L5 (`value::marks`, `input::buffer`) ---

pub use reovim_base::{Mark, MarkView};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ExtendedMark {
    pub mark: Mark,
    pub name: *mut u8,
}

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

/// The source of a command in the record of that command, which has no lifetime of its own and is
/// `repr(C)`: a pointer to the `Option<&dyn LineSource>` of whoever runs the command, null for none.
#[repr(transparent)]
#[derive(Debug)]
pub struct SourceSlot(*const c_void);

impl SourceSlot {
    /// A command that has no source: whatever needs more lines fails or asks the user.
    pub const NONE: Self = Self(core::ptr::null());

    /// # Safety
    /// The record is not used any more when `source` or what it refers to ends.
    #[must_use]
    pub unsafe fn lend(source: &Option<&dyn LineSource>) -> Self {
        Self(core::ptr::from_ref(source).cast())
    }

    #[inline]
    #[must_use]
    pub fn get(&self) -> Option<&dyn LineSource> {
        // SAFETY: Null, or what `lend` was given, which lives as long as the record is used.
        *unsafe { self.0.cast::<Option<&dyn LineSource>>().as_ref() }?
    }
}

/// Where the words of an argument are in the line of their command; never empty.
pub struct Words(Vec<core::ops::Range<usize>>);

#[repr(C)]
pub struct Exarg {
    pub arg: *mut u8,
    /// Where the words of the argument are in the line, when the caller gave them one by one and
    /// they are not to be split again.
    words: Option<Box<Words>>,
    pub nextcmd: *mut u8,
    pub cmd: *mut u8,
    pub cmdlinep: *mut *mut u8,
    pub cmdline_tofree: *mut u8,
    pub cmdidx: i32,
    pub argt: u32,
    pub skip: i32,
    pub forceit: i32,
    pub addr_count: i32,
    pub line1: i32,
    pub line2: i32,
    pub addr_type: i32,
    pub flags: i32,
    pub do_ecmd_cmd: *mut u8,
    pub do_ecmd_lnum: i32,
    pub append: i32,
    pub usefilter: i32,
    pub amount: i32,
    pub regname: i32,
    pub force_bin: i32,
    pub read_edit: i32,
    pub mkdir_p: i32,
    pub force_ff: i32,
    pub force_enc: i32,
    pub bad_char: i32,
    pub useridx: i32,
    pub errmsg: *mut u8,
    /// Where the command reads the lines that belong to it.
    pub source: SourceSlot,
    pub cstack: *mut c_void,
    /// The first NUL after the start of the command, when it is known, so that nobody has to look
    /// for it again. Whoever moves or cuts the text moves it too or sets it to null.
    pub line_end: *mut u8,
    /// The line that `do_cmdline` frees itself, so that a replacement of the line may not.
    pub line_kept: *mut u8,
}

/// The texts of a command.
#[derive(Clone, Copy)]
pub(super) enum Text {
    Arg,
    Cmd,
    Next,
    PlusCmd,
    /// The whole line that holds the command.
    Line,
}

/// The place `at` after `cut` bytes before it became `put` bytes.
const fn moved(at: usize, cut: usize, put: usize) -> usize {
    (at + put).saturating_sub(cut)
}

impl Exarg {
    /// A command without text, range, flags or source.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            arg: core::ptr::null_mut(),
            words: None,
            nextcmd: core::ptr::null_mut(),
            cmd: core::ptr::null_mut(),
            cmdlinep: core::ptr::null_mut(),
            cmdline_tofree: core::ptr::null_mut(),
            cmdidx: 0,
            argt: 0,
            skip: 0,
            forceit: 0,
            addr_count: 0,
            line1: 0,
            line2: 0,
            addr_type: 0,
            flags: 0,
            do_ecmd_cmd: core::ptr::null_mut(),
            do_ecmd_lnum: 0,
            append: 0,
            usefilter: 0,
            amount: 0,
            regname: 0,
            force_bin: 0,
            read_edit: 0,
            mkdir_p: 0,
            force_ff: 0,
            force_enc: 0,
            bad_char: 0,
            useridx: 0,
            errmsg: core::ptr::null_mut(),
            source: SourceSlot::NONE,
            cstack: core::ptr::null_mut(),
            line_end: core::ptr::null_mut(),
            line_kept: core::ptr::null_mut(),
        }
    }

    /// The text after the command name, up to its NUL; empty when there is none.
    #[must_use]
    pub fn argument(&self) -> &CStr {
        self.text(Text::Arg)
    }

    /// The words of the argument when the caller gave them one by one.
    #[must_use]
    pub fn words(&self) -> Option<impl ExactSizeIterator<Item = &[u8]>> {
        let line = self.start(Text::Line).cast_const();
        self.words.as_ref().map(|words| {
            words.0.iter().map(move |word| {
                // SAFETY: `set_words` and `move_words` keep every word inside the line that
                // `cmdlinep` points to; cutting the line in pieces does not make it shorter.
                unsafe { core::slice::from_raw_parts(line.add(word.start), word.len()) }
            })
        })
    }

    /// Says where the words of the argument are in `line`, the line of the command.
    pub fn set_words(&mut self, line: &[u8], words: Option<Vec<core::ops::Range<usize>>>) {
        if let Some(words) = &words {
            assert!(core::ptr::eq(line.as_ptr(), self.start(Text::Line)));
            assert!(words.iter().all(|word| line.get(word.clone()).is_some()));
        }
        self.words = words.map(|words| Box::new(Words(words)));
    }

    /// The `cut` bytes at `at` of the line became `put` bytes and `line` is the line now. Like in
    /// Neovim a word keeps its length, also the one that holds the change.
    pub fn move_words(&mut self, line: &[u8], at: usize, cut: usize, put: usize) {
        for word in self.words.iter_mut().flat_map(|words| &mut words.0) {
            if word.start > at {
                *word = moved(word.start, cut, put)..moved(word.end, cut, put);
            }
            word.end = word.end.min(line.len());
            word.start = word.start.min(word.end);
        }
    }

    /// Drops the first word; the argument starts at the next one, or after the last.
    fn drop_first_word(&mut self) {
        let line = self.start(Text::Line);
        if let Some(Words(words)) = self.words.as_deref_mut() {
            let first = words.remove(0);
            self.arg = line.wrapping_add(words.first().map_or(first.end, |next| next.start));
            if words.is_empty() {
                self.words = None;
            }
        }
    }

    /// The argument starts later now: a first word that ended before is dropped, else it loses
    /// what is before the argument.
    pub(super) fn words_follow_argument(&mut self) {
        let at = self.arg.addr().wrapping_sub(self.start(Text::Line).addr());
        match self.words.as_mut().and_then(|words| words.0.first_mut()) {
            Some(first) if at < first.end => first.start = at,
            Some(_) => self.drop_first_word(),
            None => {}
        }
    }

    /// Whether the caller gave the words of the argument one by one.
    #[must_use]
    pub const fn has_words(&self) -> bool {
        self.words.is_some()
    }

    /// Whether the command is read from a script that is being sourced.
    #[must_use]
    pub fn reads_script(&self) -> bool {
        self.source
            .get()
            .is_some_and(|source| source.kind() == SourceKind::Script)
    }

    /// The line from the command name on, up to its NUL; empty when there is none.
    #[must_use]
    pub fn command_text(&self) -> &CStr {
        self.text(Text::Cmd)
    }

    fn text(&self, text: Text) -> &CStr {
        self.text_from(text, 0)
    }

    /// `text` from byte `at` on, up to the NUL that comes next.
    fn text_from(&self, text: Text, at: usize) -> &CStr {
        let start = self.start(text);
        if start.is_null() {
            return c"";
        }
        // SAFETY: A command's text is null or points into its NUL-terminated line, which lives as
        // long as the record is used, and `at` is 0 or the place of a `++opt` value in that line.
        unsafe { CStr::from_ptr(start.add(at).cast()) }
    }
    /// Where `text` starts, or null when the command has no such text.
    pub(super) fn start(&self, text: Text) -> *mut u8 {
        match text {
            Text::Arg => self.arg,
            Text::Cmd => self.cmd,
            Text::Next => self.nextcmd,
            Text::PlusCmd => self.do_ecmd_cmd,
            // SAFETY: `cmdlinep` is null or points to the start of the line that holds the command.
            Text::Line => {
                unsafe { self.cmdlinep.as_ref() }.map_or(core::ptr::null_mut(), |line| *line)
            }
        }
    }

    /// The name that `++enc=` gives.
    #[must_use]
    pub fn forced_encoding(&self) -> Option<&CStr> {
        // Each value of a `++opt` ends in a NUL, so it can stand after the end of the first one.
        let at = usize::try_from(self.force_enc).ok().filter(|&at| at != 0)?;
        Some(self.text_from(Text::Cmd, at))
    }
}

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScreenGrid {
    pub handle: i32,
    pub chars: *mut u32,
    pub attrs: *mut i32,
    pub vcols: *mut i32,
    pub line_offset: *mut usize,
    pub dirty_col: *mut i32,
    pub rows: i32,
    pub cols: i32,
    pub valid: bool,
    pub throttled: bool,
    pub blending: bool,
    pub mouse_enabled: bool,
    pub zindex: i32,
    pub comp_row: i32,
    pub comp_col: i32,
    pub comp_width: i32,
    pub comp_height: i32,
    pub comp_index: usize,
    pub comp_disabled: bool,
    pub pending_comp_index_update: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GridView {
    pub target: *mut ScreenGrid,
    pub row: i32,
    pub col: i32,
}

/// The job of a terminal: its size, and what the terminal calls with `data`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TerminalOptions {
    pub data: *mut c_void,
    pub width: u16,
    pub height: u16,
    pub pause: unsafe extern "C" fn(bool, *mut c_void),
    pub write: unsafe extern "C" fn(*const u8, usize, *mut c_void),
    pub resize: unsafe extern "C" fn(u16, u16, *mut c_void),
    pub resume: unsafe extern "C" fn(*mut c_void),
    pub close: unsafe extern "C" fn(*mut c_void),
    pub force_crlf: bool,
}

pub const PATH_FLAGS: u32 = reovim_base::paths::HOST_PATH_FLAGS;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiClientHandler {
    pub name: *const u8,
    pub function: Option<unsafe extern "C" fn(crate::script::api_object::ApiArray)>,
}

// --- decoration (`NativeVec`, `VirtChunk`) ---

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeVec<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtChunk {
    pub text: *mut u8,
    pub highlight: i32,
}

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
    pub name: *mut u8,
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
pub const B_P_AI: usize = reovim_base::typed_refs::buf::AUTOINDENT.offset();
pub const B_P_LISP: usize = reovim_base::typed_refs::buf::LISP.offset();
pub const B_P_PI: usize = reovim_base::typed_refs::buf::PRESERVEINDENT.offset();
pub const B_P_TS: usize = reovim_base::typed_refs::buf::TABSTOP_VALUE.offset();
pub const B_P_VTS_ARRAY: usize = reovim_base::window_consts::CLEANUP_B_P_VTS_ARRAY;

pub const BUFFER_CHARTAB: usize = reovim_base::typed_refs::buf::CHARTAB.offset();
pub const W_VALID_CURSOR: usize = reovim_base::typed_refs::win::VALID_CURSOR.offset();
pub const W_BOTFILL: usize = reovim_base::typed_refs::win::BOTFILL.offset();

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HistoryEntry {
    pub number: i32,
    pub string: *mut u8,
    pub length: usize,
    pub timestamp: u64,
    pub additional: *mut c_void,
}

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
pub struct FuzzyString {
    pub index: i32,
    pub text: *mut u8,
    pub score: i32,
}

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

#[repr(C)]
pub struct PopupItem {
    pub text: *mut u8,
    pub kind: *mut u8,
    pub extra: *mut u8,
    pub info: *mut u8,
    pub source: i32,
    pub abbr_highlight: i32,
    pub kind_highlight: i32,
}

#[repr(C)]
pub struct ExCleanup {
    pub pending: i32,
    pub exception: *mut c_void,
}

#[allow(non_upper_case_globals)]
pub static exestack: SyncCell<crate::garray::GArray> = SyncCell::new(crate::garray::GArray {
    len: 0,
    maxlen: 0,
    itemsize: 32,
    growsize: 50,
    data: core::ptr::null_mut(),
});

#[allow(non_upper_case_globals)]
pub static script_items: SyncCell<crate::garray::GArray> = SyncCell::new(crate::garray::GArray {
    len: 0,
    maxlen: 0,
    itemsize: core::mem::size_of::<*mut core::ffi::c_void>() as i32,
    growsize: 20,
    data: core::ptr::null_mut(),
});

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Replacement {
    pub sub: *mut u8,
    pub timestamp: i64,
    pub additional_data: *mut c_void,
}

#[repr(transparent)]
pub struct VarNames<const N: usize>(pub [*const u8; N]);
// SAFETY: points only to static immutable C string literals.
unsafe impl<const N: usize> Sync for VarNames<N> {}

#[allow(non_upper_case_globals)]
pub static encode_bool_var_names: VarNames<2> =
    VarNames([c"v:false".as_ptr().cast(), c"v:true".as_ptr().cast()]);

#[allow(non_upper_case_globals)]
pub static encode_special_var_names: VarNames<1> = VarNames([c"v:null".as_ptr().cast()]);

#[allow(non_upper_case_globals)]
pub static eval_msgpack_type_lists: SyncCell<[*const crate::value::List; 8]> =
    SyncCell::new([core::ptr::null(); 8]);

#[repr(C)]
#[derive(Default)]
pub struct AutoCommandSave {
    pub window_index: i32,
    pub window_handle: i32,
    pub new_window: i32,
    pub previous_window: i32,
    pub buffer: reovim_base::buffer_store::BufferNumber,
    /// Id of the `globaldir` and `tp_localdir` stashed while the autocommand window runs
    /// (`reovim_events` keeps the strings). Callers pass this struct as raw,
    /// reusable `aco_save_T` scratch, so it holds plain data only.
    pub directories: u64,
    pub visual: bool,
    pub prompt: i32,
}

// Callers hand in `aco_save_T`-sized scratch (`CobAco`, option/terminal state).
const _: () = assert!(core::mem::size_of::<AutoCommandSave>() <= 56);
const _: () = assert!(core::mem::align_of::<AutoCommandSave>() == 8);

#[repr(C)]
pub struct CallbackReader {
    pub callback: crate::value::Callback,
    pub dict: *mut crate::value::Dict,
    pub buffer: crate::garray::GArray,
    pub eof: bool,
    pub buffered: bool,
    pub forward_error: bool,
    pub kind: *const u8,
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

#[repr(C)]
pub struct SavedCall {
    pub(crate) top: *mut c_void,
    pub(crate) next: *mut SavedCall,
}

pub static G_CHARTAB: SyncCell<[u8; 256]> = SyncCell::new([0; 256]);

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
