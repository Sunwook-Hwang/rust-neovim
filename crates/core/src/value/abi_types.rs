//! Shared `#[repr(C)]` ABI data types and constants relocated to L1 (`R1a`) so lower layers
//! do not depend upward on `L3` (`regex`, `search`), `L4` (`command`, `expression`),
//! `L5` (`input`, `value::marks`), or `L6` (`screen`).

use crate::value::Callback;
use crate::value::mbyte::Position;
use core::ffi::c_void;
use reovim_base::SyncCell;

// --- L3 (`regex`, `search::patterns`) ---

pub use reovim_text::regex_types::Match;
pub use reovim_text::regex_types::Prog;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SearchOffset {
    pub(crate) dir: u8,
    pub(crate) line: bool,
    pub(crate) end: bool,
    pub(crate) amount: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SearchPattern {
    pub(crate) pattern: *mut u8,
    pub(crate) len: usize,
    pub(crate) magic: bool,
    pub(crate) no_scs: bool,
    /// Came after a `;` and without a closing delimiter ("/foo/;/bar"): nvim counts its NUL as
    /// part of it, so a message that shows the pattern ends there.
    pub(crate) unclosed: bool,
    pub(crate) timestamp: u64,
    pub(crate) offset: SearchOffset,
    pub(crate) additional: *mut c_void,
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
#[derive(Clone, Copy)]
pub struct InputBlock {
    pub next: *mut InputBlock,
    pub length: usize,
    pub string: [u8; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputBuffer {
    pub first: InputBlock,
    pub current: *mut InputBlock,
    pub index: usize,
    pub space: usize,
    pub create_block: bool,
}

#[repr(C)]
pub struct SavedRedo {
    pub redo: InputBuffer,
    pub old: InputBuffer,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TypeBuffer {
    pub bytes: *mut u8,
    pub noremap: *mut u8,
    pub capacity: i32,
    pub offset: i32,
    pub length: i32,
    pub mapped: i32,
    pub silent: i32,
    pub no_abbreviation: i32,
    pub changed: i32,
}

#[repr(C)]
pub struct SavedTypeahead {
    pub type_buffer: TypeBuffer,
    pub valid: bool,
    pub old_character: i32,
    pub old_modifiers: i32,
    pub read_one: InputBuffer,
    pub read_two: InputBuffer,
    pub input: OptionString,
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

#[repr(C)]
pub struct Exarg {
    pub arg: *mut u8,
    pub args: *mut *mut u8,
    pub arglens: *mut usize,
    pub argc: usize,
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
    pub ea_getline: *const c_void,
    pub cookie: *mut c_void,
    pub cstack: *mut c_void,
    /// The first NUL after the start of the command, when it is known, so that nobody has to look
    /// for it again. Whoever moves or cuts the text moves it too or sets it to null.
    pub line_end: *mut u8,
    /// The line that `do_cmdline` frees itself, so that a replacement of the line may not.
    pub line_kept: *mut u8,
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
pub struct WindowLine {
    pub line: i32,
    pub rows: u16,
    pub valid: bool,
    pub folded: bool,
    pub fold_end: i32,
    pub last_line: i32,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClickDefinition {
    pub kind: i32,
    pub tab: i32,
    pub function: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TerminalOptions {
    pub data: *mut c_void,
    pub width: u16,
    pub height: u16,
    pub read_pause_cb: *mut c_void,
    pub write_cb: *mut c_void,
    pub resize_cb: *mut c_void,
    pub resume_cb: *mut c_void,
    pub close_cb: *mut c_void,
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

// --- L6 `api::win_config` (`LinePosition`, `Config`) ---

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LinePosition {
    pub line: i32,
    pub col: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Config {
    pub window: i32,
    pub bufpos: LinePosition,
    pub height: i32,
    pub width: i32,
    pub row: f64,
    pub col: f64,
    pub anchor: i32,
    pub relative: i32,
    pub external: bool,
    pub focusable: bool,
    pub mouse: bool,
    pub split: i32,
    pub zindex: i32,
    pub style: i32,
    pub border: bool,
    pub shadow: bool,
    pub border_chars: [[u8; 32]; 8],
    pub border_hl_ids: [i32; 8],
    pub border_attr: [i32; 8],
    pub title: bool,
    pub title_pos: i32,
    pub title_chunks: NativeVec<VirtChunk>,
    pub title_width: i32,
    pub footer: bool,
    pub footer_pos: i32,
    pub footer_chunks: NativeVec<VirtChunk>,
    pub footer_width: i32,
    pub noautocmd: bool,
    pub fixed: bool,
    pub hide: bool,
    pub cmdline_offset: i32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window: 0,
            bufpos: LinePosition { line: -1, col: 0 },
            height: 0,
            width: 0,
            row: 0.0,
            col: 0.0,
            anchor: 0,
            relative: 0,
            external: false,
            focusable: true,
            mouse: true,
            split: 0,
            zindex: 50,
            style: 0,
            border: false,
            shadow: false,
            border_chars: [[0; 32]; 8],
            border_hl_ids: [0; 8],
            border_attr: [0; 8],
            title: false,
            title_pos: 0,
            title_chunks: NativeVec {
                size: 0,
                capacity: 0,
                items: core::ptr::null_mut(),
            },
            title_width: 0,
            footer: false,
            footer_pos: 0,
            footer_chunks: NativeVec {
                size: 0,
                capacity: 0,
                items: core::ptr::null_mut(),
            },
            footer_width: 0,
            noautocmd: false,
            fixed: false,
            hide: false,
            cmdline_offset: i32::MAX,
        }
    }
}

// --- L6 `api::autocmd` (`Pattern`, `Command`, `Commands`) ---

/// Names the program of one [`Pattern`]; the autocommand registry owns the program itself.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternRegex(pub core::num::NonZeroU32);

#[repr(C)]
pub struct Pattern {
    pub refs: usize,
    pub pattern: *mut u8,
    /// `None` for buffer-local patterns and those matched without a regex.
    pub regex: Option<PatternRegex>,
    pub group: i32,
    pub len: i32,
    pub buffer: i32,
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct YankRegister {
    pub lines: *mut crate::decoration::ApiString,
    pub count: usize,
    pub motion: i32,
    pub width: i32,
    pub timestamp: u64,
    pub additional: *mut c_void,
}

#[repr(C)]
pub struct BlockDefinition {
    pub start_spaces: i32,
    pub end_spaces: i32,
    pub text_length: i32,
    pub text: *mut u8,
    pub remaining_fields: [i32; 10],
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

#[allow(non_upper_case_globals)]
pub static Versions: SyncCell<[*mut u8; 5]> = SyncCell::new([
    c"8.1".as_ptr().cast_mut().cast(),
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

#[repr(C)]
pub struct SavedEvent {
    pub saved: bool,
    pub table: crate::hashtab::HashTable,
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
pub struct BufferReference {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}

#[repr(C)]
pub struct AutoCommandSave {
    pub window_index: i32,
    pub window_handle: i32,
    pub new_window: i32,
    pub previous_window: i32,
    pub buffer: BufferReference,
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

#[repr(C)]
pub struct ExCommand {
    pub arg: *mut u8,
    pub args: *mut *mut u8,
    pub arg_lengths: *mut usize,
    pub argc: usize,
    pub next: *mut u8,
    pub command: *mut u8,
    pub command_line: *mut *mut u8,
    pub command_line_free: *mut u8,
    pub index: i32,
    pub argument_flags: u32,
    pub skip: i32,
    pub force: i32,
    pub address_count: i32,
    pub firstline: i32,
    pub lastline: i32,
    pub address_type: i32,
    pub flags: i32,
    pub edit_command: *mut u8,
    pub edit_line: i32,
    pub append: i32,
    pub filter: i32,
    pub amount: i32,
    pub register: i32,
    pub force_binary: i32,
    pub read_edit: i32,
    pub mkdir: i32,
    pub file_format: i32,
    pub encoding: i32,
    pub bad_char: i32,
    pub user_index: i32,
    pub error: *mut u8,
    pub getline: Option<unsafe extern "C" fn(i32, *mut c_void, i32, bool) -> *mut u8>,
    pub cookie: *mut c_void,
    pub stack: *mut c_void,
    /// The first NUL after the start of the command, when it is known, so that nobody has to look
    /// for it again. Whoever moves or cuts the text moves it too or sets it to null.
    pub line_end: *mut u8,
    /// The line that `do_cmdline` frees itself, so that a replacement of the line may not.
    pub line_kept: *mut u8,
}

pub static G_CHARTAB: SyncCell<[u8; 256]> = SyncCell::new([0; 256]);

#[cfg(test)]
mod tests {
    use super::{CommandArguments, OperatorArguments};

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
