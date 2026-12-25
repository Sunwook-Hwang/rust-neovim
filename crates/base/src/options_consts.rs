//! Compile-time values of the former `OptionHost` offset and scalar fields (Phase 3B Wave 2).
//! Each was filled with the literal below by the `reovim_option_host` initializer; the doc comment
//! names the C expression it equals (`tests/options_window_offset_const_verify.py`).
use core::cell::Cell;
use core::ffi::CStr;
use core::marker::PhantomData;

use crate::typed_refs::{LiveBufferMut, LiveWindowMut};

use crate::char_options::GlyphRun;
use crate::option_slot::OptionSlot;
use crate::option_values::{BoolOption, NumberOption, StringOption};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionString {
    pub data: *mut u8,
    pub size: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union OptionData {
    pub boolean: i32,
    pub number: i64,
    pub string: OptionString,
}
/// What the callback of an option gets when the option is set.
#[repr(C)]
pub struct OptionSet<'a> {
    /// The value that was set; it holds the new value already.
    pub variable: OptionSlot<'a>,
    pub index: i32,
    pub flags: i32,
    pub old: OldValue<'a>,
    pub value_checked: bool,
    pub value_changed: bool,
    pub restore_chartab: bool,
    /// For the message of a callback that builds one.
    pub error: ErrorRoom<'a>,
    pub window: LiveWindowMut<'a>,
    pub buffer: LiveBufferMut<'a>,
}
impl<'a> OptionSet<'a> {
    /// The value that was set, in the callback of a text option.
    pub fn text(&self) -> &'a StringOption {
        let OptionSlot::Text(text) = self.variable else {
            unreachable!("the option is not a text");
        };
        text
    }

    /// The value that was set, in the callback of a number option.
    pub fn number(&self) -> &'a NumberOption {
        let OptionSlot::Number(number) = self.variable else {
            unreachable!("the option is not a number");
        };
        number
    }

    /// The value that was set, in the callback of a boolean option.
    pub fn boolean(&self) -> &'a BoolOption {
        let OptionSlot::Boolean(boolean) = self.variable else {
            unreachable!("the option is not a boolean");
        };
        boolean
    }
}
/// The value that an option had before it was set.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum OldValue<'a> {
    /// No value, or a text without an allocation.
    Unset,
    Boolean(i32),
    Number(i64),
    Text(OldText<'a>),
}
impl<'a> OldValue<'a> {
    /// The value of a boolean option: -1 when a local value was not set.
    pub fn boolean(self) -> i32 {
        match self {
            Self::Boolean(value) => value,
            _ => unreachable!("the option is not a boolean"),
        }
    }

    pub fn number(self) -> i64 {
        match self {
            Self::Number(value) => value,
            _ => unreachable!("the option is not a number"),
        }
    }

    pub fn text(self) -> &'a [u8] {
        match self {
            Self::Text(text) => text.0.get(),
            Self::Unset => b"",
            _ => unreachable!("the option is not a text"),
        }
    }
}
/// `&'a [T]` in the form that `OptionSet` can pass between the crates.
#[repr(C)]
pub struct SharedSlice<'a, T> {
    start: *const T,
    size: usize,
    items: PhantomData<&'a [T]>,
}
impl<T> Clone for SharedSlice<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for SharedSlice<'_, T> {}
impl<'a, T> SharedSlice<'a, T> {
    pub const fn new(items: &'a [T]) -> Self {
        Self {
            start: items.as_ptr(),
            size: items.len(),
            items: PhantomData,
        }
    }

    pub const fn get(self) -> &'a [T] {
        // SAFETY: `new` took the two from a slice that is borrowed for `'a`.
        unsafe { core::slice::from_raw_parts(self.start, self.size) }
    }
}
/// The text that an option had before it was set.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct OldText<'a>(SharedSlice<'a, u8>);
impl<'a> OldText<'a> {
    pub const fn new(text: &'a [u8]) -> Self {
        Self(SharedSlice::new(text))
    }
}
/// Room for an error message, without any when nobody reads the message. It is made of cells because
/// a callback that sets another option may write to the same static buffer.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct ErrorRoom<'a>(SharedSlice<'a, Cell<u8>>);
impl<'a> ErrorRoom<'a> {
    pub const fn new(cells: &'a [Cell<u8>]) -> Self {
        Self(SharedSlice::new(cells))
    }

    pub const fn is_empty(self) -> bool {
        self.0.size == 0
    }

    /// Writes `format` with `argument` in the place of its `%s` or `%c`, cut to the room, and
    /// returns the message: the empty text when there is no room.
    pub fn write(self, format: &CStr, argument: &[u8]) -> *const u8 {
        let cells = self.0.get();
        let Some((end, room)) = cells.split_last() else {
            return c"".as_ptr().cast();
        };
        let format = format.to_bytes();
        let hole = format.iter().position(|&byte| byte == b'%');
        let (before, argument, after) = match hole {
            Some(at) => (
                &format[..at],
                argument,
                format.get(at + 2..).unwrap_or_default(),
            ),
            None => (format, &[][..], &[][..]),
        };
        let mut free = room.iter();
        let message = before.iter().chain(argument).chain(after);
        // The text comes first, so that `zip` does not take a cell for the end of it.
        for (&byte, cell) in message.zip(&mut free) {
            cell.set(byte);
        }
        free.next().unwrap_or(end).set(0);
        cells.as_ptr().cast()
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionValue {
    pub kind: i32,
    pub data: OptionData,
}
/// The characters of 'listchars' that a window draws. 0 stands for a field that is not set.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListChars {
    pub eol: u32,
    pub extends: u32,
    pub precedes: u32,
    pub nbsp: u32,
    pub space: u32,
    pub tab1: u32,
    pub tab2: u32,
    pub tab3: u32,
    pub leadtab1: u32,
    pub leadtab2: u32,
    pub leadtab3: u32,
    pub lead: u32,
    pub trail: u32,
    pub multispace: Option<&'static GlyphRun>,
    pub leadmultispace: Option<&'static GlyphRun>,
    pub conceal: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FillChars {
    pub characters: [u32; 21],
}
pub type OptionGetter = unsafe extern "C-unwind" fn(&crate::expand::Expand, i32) -> *mut u8;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionContext {
    pub id: i32,
    pub sequence: i32,
    pub line: i32,
    pub channel: u64,
}
#[repr(C)]
pub struct OptionCompletionState {
    pub index: *mut i32,
    pub start_column: *mut i32,
    pub flags: *mut i32,
    pub append: *mut bool,
    pub name: *mut u8,
}
// SAFETY: `OptionCompletionState` is only accessed on the main editor thread.
unsafe impl Sync for OptionCompletionState {}

/// `offsetof(buf_T, b_p_script_ctx)`
pub const BUFFER_SCRIPT_CONTEXTS: usize = 7896;
/// `sizeof(reovim_status_option_error)`
pub const STATUS_ERROR_CAPACITY: usize = 80;
/// `offsetof(win_T,w_p_scl)`
pub const WINDOW_SIGN_OPTION: usize = 1144;
/// `offsetof(win_T,w_minscwidth)`
pub const WINDOW_MIN_SIGN_WIDTH: usize = 676;
/// `offsetof(win_T,w_maxscwidth)`
pub const WINDOW_MAX_SIGN_WIDTH: usize = 680;
/// `offsetof(win_T,w_scwidth)`
pub const WINDOW_SIGN_WIDTH: usize = 672;
/// `kOptViewoptions`
pub const VIEW_INDEX: i32 = 342;
/// `kOptSessionoptions`
pub const SESSION_INDEX: i32 = 253;
/// `kOptFileformats`
pub const FILEFORMATS_INDEX: i32 = 95;
/// `kOptFileformat`
pub const FILEFORMAT_INDEX: i32 = 94;
/// `ARRAY_SIZE(reovim_string_option_indices)`
pub const STRING_OPTION_COUNT: usize = 17;
/// `kOptAmbiwidth`
pub const AMBIWIDTH_INDEX: i32 = 2;
/// `offsetof(win_T,w_p_briopt)`
pub const WINDOW_BRIOPT: usize = 816;
/// `offsetof(win_T,w_briopt_list)`
pub const WINDOW_BRIOPT_LIST: usize = 4112;
/// `offsetof(win_T,w_nrwidth_line_count)`
pub const WINDOW_NRWIDTH_LINES: usize = 10912;
/// `offsetof(buf_T,b_p_cot)`
pub const BUFFER_COMPLETE: usize = 10240;
/// `offsetof(buf_T,b_cot_flags)`
pub const BUFFER_COMPLETE_FLAGS: usize = 10248;
/// `offsetof(win_T,w_p_culopt)`
pub const WINDOW_CURSORLINE_OPTION: usize = 1048;
/// `offsetof(win_T,w_p_sbr)`
pub const WINDOW_SHOWBREAK: usize = 1064;
/// `offsetof(buf_T,terminal)`
pub const BUFFER_TERMINAL: usize = 12480;
/// `offsetof(exarg_T,force_ff)`
pub const COMMAND_FORCE_FORMAT: usize = 144;
/// `offsetof(exarg_T,force_bin)`
pub const COMMAND_FORCE_BINARY: usize = 132;
/// `offsetof(win_T,w_p_so)`
pub const WINDOW_SCROLLOFF: usize = 1160;
/// `offsetof(buf_T,b_p_bkc)`
pub const BUFFER_BACKUPCOPY: usize = 10120;
/// `offsetof(buf_T,b_bkc_flags)`
pub const BUFFER_BACKUP_FLAGS: usize = 10128;
/// `offsetof(buf_T,b_p_tc)`
pub const BUFFER_TAGCASE: usize = 10864;
/// `offsetof(buf_T,b_tc_flags)`
pub const BUFFER_TAG_FLAGS: usize = 10872;
/// `offsetof(buf_T,b_p_vsts_array)`
pub const BUFFER_SOFT_TABSTOPS: usize = 10760;
/// `offsetof(buf_T,b_p_vts_array)`
pub const BUFFER_TABSTOPS: usize = 10784;
/// `offsetof(win_T,w_p_ve)`
pub const WINDOW_VIRTUALEDIT: usize = 960;
/// `offsetof(win_T,w_ve_flags)`
pub const WINDOW_VIRTUAL_FLAGS: usize = 968;
/// `offsetof(win_T,w_virtcol)`
pub const WINDOW_VIRTUAL_COLUMN: usize = 596;
/// `offsetof(synblock_T,b_p_spo_flags)`
pub const SYNTAX_SPELL_FLAGS: usize = 1120;
/// `offsetof(buf_T,b_changed)`
pub const BUFFER_CHANGED: usize = 208;
/// `K_KENTER`
pub const KEY_ENTER: i32 = -16715;
/// `offsetof(buf_T,b_p_bl)`
pub const BUFFER_LISTED: usize = 10172;
/// `offsetof(buf_T,b_modified_was_set)`
pub const BUFFER_MODIFIED_WAS_SET: usize = 7741;
/// `offsetof(buf_T,b_p_ro)`
pub const BUFFER_READONLY: usize = 10616;
/// `offsetof(buf_T,b_did_warn)`
pub const BUFFER_WARNED: usize = 11169;
/// `offsetof(buf_T,b_p_sw)`
pub const BUFFER_SHIFTWIDTH: usize = 10624;
/// `offsetof(buf_T,b_p_swf)`
pub const BUFFER_SWAPFILE: usize = 10672;
/// `offsetof(buf_T,b_p_smc)`
pub const BUFFER_SYNMAXCOL: usize = 10680;
/// `offsetof(buf_T,b_p_ul)`
pub const BUFFER_UNDOLEVELS: usize = 10928;
/// `offsetof(buf_T,b_help)`
pub const BUFFER_HELP: usize = 11170;
/// `offsetof(win_T,w_p_pvw)`
pub const WINDOW_PREVIEW: usize = 996;
/// `offsetof(win_T,w_p_scb)`
pub const WINDOW_SCROLLBIND: usize = 1096;
/// `offsetof(win_T,w_p_sms)`
pub const WINDOW_SMOOTHSCROLL: usize = 1032;
/// `offsetof(win_T,w_p_winbl)`
pub const WINDOW_BLEND: usize = 1192;
/// `offsetof(win_T,w_p_lcs)`
pub const WINDOW_LISTCHARS: usize = 1176;
/// `offsetof(win_T,w_p_fcs)`
pub const WINDOW_FILLCHARS: usize = 1184;
/// `offsetof(buf_T,b_p_ma)`
pub const BUFFER_MODIFIABLE: usize = 10584;
/// `ARRAY_SIZE(lcs_tab)`
pub const LIST_CHAR_TABLE_COUNT: usize = 12;
/// `ARRAY_SIZE(fcs_tab)`
pub const FILL_CHAR_TABLE_COUNT: usize = 21;
/// `offsetof(win_T,w_p_lcs_chars)`
pub const WINDOW_LIST_CHAR_STATE: usize = 200;
/// `offsetof(win_T,w_p_fcs_chars)`
pub const WINDOW_FILL_CHAR_STATE: usize = 280;
/// `ARRAY_SIZE(reovim_buffer_strings_before_cino)`
pub const BUFFER_STRINGS_BEFORE_CINO_COUNT: usize = 29;
/// `ARRAY_SIZE(reovim_buffer_strings_after_cino)`
pub const BUFFER_STRINGS_AFTER_CINO_COUNT: usize = 28;
/// `MAXPATHL`
pub const PATH_CAPACITY: usize = 4096;
/// `kOptModeline`
pub const MODELINE_INDEX: i32 = 191;
/// `kOptAutocomplete`
pub const AUTOCOMPLETE_INDEX: i32 = 6;
/// `kOptAutoread`
pub const AUTOREAD_INDEX: i32 = 10;
/// `kOptFsync`
pub const FSYNC_INDEX: i32 = 118;
/// `kOptScrolloff`
pub const SCROLLOFF_INDEX: i32 = 247;
/// `kOptSidescrolloff`
pub const SIDESCROLLOFF_INDEX: i32 = 276;
/// `kOptUndolevels`
pub const UNDOLEVELS_INDEX: i32 = 333;
/// `offsetof(buf_T,b_p_keymap)`
pub const BUFFER_KEYMAP: usize = 10792;
/// `offsetof(buf_T,b_p_iminsert)`
pub const BUFFER_INSERT_MODE: usize = 7840;
/// `offsetof(buf_T,b_p_imsearch)`
pub const BUFFER_SEARCH_MODE: usize = 7848;
/// `offsetof(buf_T,b_p_bt)`
pub const BUFFER_TYPE: usize = 10152;
/// `offsetof(win_T,w_p_winhl)`
pub const WINDOW_HIGHLIGHT: usize = 1168;
/// `MAXLNUM`
pub const MAX_LINE: i32 = 2147483647;
/// `kOptComments`
pub const COMMENTS_INDEX: i32 = 48;
/// `IOSIZE`
pub const IO_CAPACITY: usize = 1025;
/// `kOptStatusline`
pub const STATUSLINE_INDEX: i32 = 294;
/// `kOptCount`
pub const OPTION_COUNT: usize = 374;
/// `sizeof(winopt_T)`
pub const WINDOW_OPTIONS_SIZE: usize = 1640;
/// `offsetof(buf_T,b_p_wm)`
pub const BUFFER_WRAPMARGIN: usize = 10728;
/// `kOptWrap`
pub const WRAP_INDEX: i32 = 367;
/// `offsetof(win_T,w_p_diff)`
pub const WINDOW_DIFF: usize = 824;
/// `offsetof(win_T,w_grid_alloc.blending)`
pub const WINDOW_GRID_BLENDING: usize = 10378;
/// `offsetof(buf_T,b_p_vsts)`
pub const BUFFER_SOFT_TABSTOP_TEXT: usize = 10752;
/// `offsetof(buf_T,b_p_vts)`
pub const BUFFER_TABSTOP_TEXT: usize = 10776;
/// `offsetof(win_T,w_ns_hl)`
pub const WINDOW_HIGHLIGHT_NAMESPACE: usize = 24;
/// `offsetof(win_T,w_ns_hl_winhl)`
pub const WINDOW_WINHL_NAMESPACE: usize = 28;
/// `offsetof(win_T,w_hl_needs_update)`
pub const WINDOW_HIGHLIGHT_DIRTY: usize = 100;
/// `kOptLines`
pub const LINES_INDEX: i32 = 169;
/// `kOptColumns`
pub const COLUMNS_INDEX: i32 = 47;
/// `kOptPumblend`
pub const PUMBLEND_INDEX: i32 = 222;
/// `kOptScrolljump`
pub const SCROLLJUMP_INDEX: i32 = 246;
/// `kOptScroll`
pub const SCROLL_INDEX: i32 = 243;
/// `MIN_COLUMNS`
pub const MIN_COLUMNS: i32 = 12;
/// `K_ZERO`
pub const ZERO_KEY: i32 = -22783;
/// `offsetof(buf_T,b_p_syn)`
pub const BUFFER_SYNTAX_OPTION: usize = 10688;
/// `offsetof(buf_T,b_p_ft)`
pub const BUFFER_FILETYPE: usize = 10416;
/// `offsetof(buf_T,b_p_flp)`
pub const BUFFER_FORMATLIST: usize = 10432;
/// `offsetof(buf_T,b_flags)`
pub const BUFFER_FLAGS: usize = 140;
/// `offsetof(win_T,w_p_script_ctx)`
pub const WINDOW_SCRIPT_CONTEXTS: usize = 1224;
/// `offsetof(win_T,w_allbuf_opt.wo_script_ctx)`
pub const WINDOW_ALL_SCRIPT_CONTEXTS: usize = 2864;
/// `offsetof(win_T,w_p_wbr)`
pub const WINDOW_WINBAR: usize = 1088;
/// `BF_SYN_SET`
pub const SYN_SET_FLAG: i32 = 512;
/// `MAXCOL`
pub const MAX_COLUMN: i32 = 2147483647;
/// `EVENT_SYNTAX`
pub const SYNTAX_EVENT: i32 = 110;
/// `EVENT_OPTIONSET`
pub const OPTIONSET_EVENT: i32 = 85;
/// `VV_OPTION_TYPE`
pub const OPTION_TYPE_VAR: i32 = 67;
/// `VV_OPTION_OLD`
pub const OPTION_OLD_VAR: i32 = 63;
/// `VV_OPTION_NEW`
pub const OPTION_NEW_VAR: i32 = 62;
/// `VV_OPTION_COMMAND`
pub const OPTION_COMMAND_VAR: i32 = 66;
/// `VV_OPTION_OLDLOCAL`
pub const OPTION_OLD_LOCAL_VAR: i32 = 64;
/// `VV_OPTION_OLDGLOBAL`
pub const OPTION_OLD_GLOBAL_VAR: i32 = 65;
/// `ARRAY_SIZE(reovim_window_option_copy_fields)`
pub const WINDOW_COPY_COUNT: usize = 61;
/// `ARRAY_SIZE(reovim_window_option_string_fields)`
pub const WINDOW_STRING_COUNT: usize = 23;
/// `offsetof(winopt_T,wo_diff_saved)`
pub const WINDOW_OPTION_DIFF_SAVED: usize = 292;
/// `offsetof(buf_T,b_p_udf)`
pub const BUFFER_UNDO_FILE: usize = 10936;
/// `kOptWindow`
pub const WINDOW_INDEX: i32 = 358;
/// `STATUS_HEIGHT`
pub const STATUS_HEIGHT: i32 = 1;
/// `offsetof(expand_T,xp_line)`
pub const EXPAND_LINE: usize = 112;
/// `offsetof(expand_T,xp_shell)`
pub const EXPAND_SHELL: usize = 76;
/// `kOptWopFlagFuzzy`
pub const WILDOPTION_FUZZY: u32 = 1;
/// `sizeof(reovim_fuzzy_blocked_contexts)/sizeof(int)`
pub const FUZZY_BLOCKED_COUNT: usize = 25;
/// `offsetof(expand_T,xp_backslash)`
pub const EXPAND_BACKSLASH: usize = 72;
/// `offsetof(expand_T,xp_files)`
pub const EXPAND_FILES: usize = 104;
/// `offsetof(expand_T,xp_numfiles)`
pub const EXPAND_FILE_COUNT: usize = 80;
/// `offsetof(expand_T,xp_orig)`
pub const EXPAND_ORIGINAL: usize = 96;
/// `offsetof(win_T,w_p_arab)`
pub const ARABIC_WINDOW: usize = 808;
/// `kOptKeymap`
pub const KEYMAP_INDEX: i32 = 158;
/// `offsetof(buf_T,b_p_vsts_nopaste)`
pub const BUFFER_SOFT_TABSTOP_SAVED: usize = 10768;
/// `MODE_CMDLINE`
pub const COMMAND_MODE: i32 = 8;
/// `offsetof(expand_T,xp_arg)`
pub const EXPAND_ARGUMENT: usize = 32;
/// `EXPAND_UNSUCCESSFUL`
pub const EXPAND_UNSUCCESSFUL: i32 = -2;
/// `offsetof(expand_T,xp_prefix)`
pub const EXPAND_PREFIX: usize = 24;
/// `offsetof(exarg_T,cmdidx)`
pub const EX_COMMAND_INDEX: usize = 64;
/// `CMD_setlocal`
pub const SETLOCAL_COMMAND: i32 = 402;
/// `CMD_setglobal`
pub const SETGLOBAL_COMMAND: i32 = 401;
/// `offsetof(expand_T,xp_selected)`
pub const EXPAND_SELECTED: usize = 88;
/// `offsetof(expand_T,xp_pattern_len)`
pub const EXPAND_PATTERN_LENGTH: usize = 16;
/// `offsetof(expand_T,xp_search_dir)`
pub const EXPAND_SEARCH_DIRECTION: usize = 376;
/// `offsetof(expand_T,xp_col)`
pub const EXPAND_COLUMN: usize = 84;
/// `K_KENTER`
pub const MENU_KEY_ENTER: i32 = -16715;
/// `CMD_bang`
pub const BANG_COMMAND: i32 = 548;
/// `CMD_terminal`
pub const TERMINAL_COMMAND: i32 = 471;
/// `sizeof(reovim_star_literal_contexts)/sizeof(int)`
pub const STAR_LITERAL_COUNT: usize = 12;
/// `offsetof(expand_T,xp_script_ctx)`
pub const EXPAND_SCRIPT_CONTEXT: usize = 48;
/// `EXPAND_FINDFUNC`
pub const COMPLETION_FIND_CONTEXT: i32 = 58;
/// `kOptWopFlagExacttext`
pub const COMPLETION_EXACT_TEXT: u32 = 8;
/// `offsetof(buf_T,b_ml.ml_line_count)`
pub const COMPLETION_LINE_COUNT: usize = 8;
/// `HLF_D`
pub const COMPLETION_DIRECTORY_HIGHLIGHT: i32 = 5;
/// `HLF_T`
pub const COMPLETION_TITLE_HIGHLIGHT: i32 = 23;
/// `offsetof(win_T,w_valid_cursor)`
pub const SEARCH_VALID_CURSOR: usize = 544;
/// `EXPAND_SIGN`
pub const COMPLETION_SIGN_TYPE: i32 = 34;
/// `offsetof(exarg_T,ea_getline)`
pub const SCRIPT_GETLINE: usize = 168;
/// `offsetof(exarg_T,skip)`
pub const SCRIPT_SKIP: usize = 72;
/// `REMAP_NONE`
pub const CMDLINE_REMAP_NONE: i32 = -1;
/// `offsetof(buf_T,b_p_ep)`
pub const BUFFER_EQUAL_PROGRAM: usize = 10832;
/// `offsetof(buf_T,b_p_ffu)`
pub const BUFFER_FIND_FUNCTION: usize = 10352;
/// `sizeof(((buf_T *)0)->b_p_script_ctx)`
pub const BUFFER_CONTEXT_BYTES: usize = 2208;
/// `offsetof(buf_T,b_p_bh)`
pub const BUFFER_HIDDEN: usize = 10144;
/// `offsetof(buf_T,b_p_script_ctx[kBufOptSwapfile])`
pub const BUFFER_SWAP_CONTEXT: usize = 9744;
/// `CMOD_NOSWAPFILE`
pub const BUFFER_NO_SWAP: i32 = 8192;
/// `offsetof(buf_T,b_p_ts)`
pub const BUFFER_TABSTOP_VALUE: usize = 10696;
/// `offsetof(buf_T,b_p_isk)`
pub const BUFFER_ISKEYWORD: usize = 10448;
/// `offsetof(buf_T,b_p_kp)`
pub const BUFFER_KEYWORD_PROGRAM: usize = 10536;
/// `K_WILD`
pub const COMMAND_WILD_KEY: i32 = -27901;
/// `EVENT_CURSORMOVEDC`
pub const COMMAND_CURSOR_EVENT: i32 = 40;
/// `EVENT_CMDLINECHANGED`
pub const COMMAND_CHANGED_EVENT: i32 = 25;
/// `HLF_E`
pub const COMMAND_ERROR_HIGHLIGHT: i32 = 6;
/// `EXPAND_COMMANDS`
pub const COMPLETION_COMMAND_CONTEXT: i32 = 1;
/// `offsetof(expand_T,xp_pre_incsearch_pos)`
pub const COMPLETION_PRESEARCH_OFFSET: usize = 380;
/// `offsetof(buf_T,handle)`
pub const CMDPREVIEW_BUFFER_HANDLE: usize = 0;
/// `offsetof(buf_T,b_p_tw)`
pub const CMDPREVIEW_TEXTWIDTH: usize = 10704;
/// `offsetof(win_T,w_p_fen)`
pub const CMDPREVIEW_FOLD_ENABLED: usize = 856;
/// `0x18`
pub const CMDPREVIEW_ENTER_FLAGS: i32 = 24;
/// `DOBUF_GOTO`
pub const CMDPREVIEW_GOTO_BUFFER: i32 = 0;
/// `DOBUF_FIRST`
pub const CMDPREVIEW_FIRST_BUFFER: i32 = 1;
/// `CMOD_NOSWAPFILE`
pub const CMDPREVIEW_NO_SWAP: i32 = 8192;
/// `offsetof(u_header_T,uh_next.ptr)`
pub const CMDPREVIEW_UNDO_NEXT: usize = 0;
/// `kOptInccommand`
pub const CMDPREVIEW_OPTION_INDEX: i32 = 144;
/// `EX_PREVIEW`
pub const CMDPREVIEW_PREVIEW_FLAG: u32 = 134217728;
/// `EX_RANGE`
pub const CMDPREVIEW_RANGE_FLAG: u32 = 1;
/// `kExprFlagsDisallowEOC`
pub const CMDLINE_EXPRESSION_FLAGS: i32 = 2;
/// `offsetof(exarg_T,argt)`
pub const COMPLETION_EX_ARGUMENT_FLAGS: usize = 68;
/// `MB_MAXBYTES`
pub const COMPLETION_MAX_CHARACTER_BYTES: usize = 21;
/// `HLF_WM`
pub const COMPLETION_SELECTED_HIGHLIGHT: i32 = 27;
/// `offsetof(scriptitem_T,sn_name)`
pub const COMPLETION_SCRIPT_NAME_OFFSET: usize = 8;
/// `kOptWopFlagTagfile`
pub const COMPLETION_TAGFILE_FLAG: u32 = 2;
/// `ABBR_OFF`
pub const CMDLINE_ABBREVIATION_OFFSET: i32 = 256;
/// `ARRAY_SIZE(reovim_cmdline_key_rules)`
pub const CMDLINE_KEY_RULE_COUNT: usize = 70;
/// `EVENT_CMDLINEENTER`
pub const CMDLINE_ENTER_EVENT: i32 = 26;
/// `EVENT_CMDLINELEAVE`
pub const CMDLINE_LEAVE_EVENT: i32 = 27;
/// `SID_NONE`
pub const CMDLINE_NO_SCRIPT_ID: i32 = -6;
/// `offsetof(win_T,w_p_culopt_flags)`
pub const WINDOW_CURSORLINE_FLAGS: usize = 4096;
/// `offsetof(buf_T,b_p_ff)`
pub const BUFFER_FORMAT: usize = 10408;
/// `offsetof(buf_T,b_p_bin)`
pub const BUFFER_BINARY: usize = 10136;
/// `offsetof(win_T,w_scbind_pos)`
pub const WINDOW_SCROLLBIND_POS: usize = 4120;
/// `SID_NONE`
pub const NO_SCRIPT_ID: i32 = -6;
/// `offsetof(expand_T,xp_pattern)`
pub const EXPAND_PATTERN: usize = 0;
/// `kOptFoldmethod`
pub const FOLDMETHOD_INDEX: i32 = 109;
/// `offsetof(expand_T,xp_context)`
pub const EXPAND_CONTEXT: usize = 8;
/// `offsetof(win_T,w_p_rl)`
pub const RIGHTLEFT_WINDOW: usize = 1008;
/// `offsetof(buf_T,b_ro_locked)`
pub const BUFFER_READ_LOCK: usize = 152;
/// `offsetof(exarg_T,forceit)`
pub const EX_FORCE: usize = 76;
/// `offsetof(exarg_T,cmd)`
pub const COMPLETION_EX_COMMAND: usize = 40;

#[cfg(test)]
mod tests {
    use super::*;

    fn message(size: usize, format: &CStr, argument: &[u8]) -> Vec<u8> {
        let error = vec![Cell::new(b'#'); size];
        ErrorRoom::new(&error).write(format, argument);
        error.iter().map(Cell::get).collect()
    }

    #[test]
    fn an_option_error_is_cut_to_its_buffer() {
        assert_eq!(message(8, c"a<%s>", b"xy"), b"a<xy>\0##");
        assert_eq!(message(6, c"a<%s>", b"xy"), b"a<xy>\0");
        assert_eq!(message(4, c"a<%s>", b"xy"), b"a<x\0");
        assert_eq!(message(1, c"a<%c>", b"x"), b"\0");
        assert_eq!(message(0, c"a<%c>", b"x"), b"");
        assert_eq!(message(4, c"ab", b"x"), b"ab\0#");
    }
}
