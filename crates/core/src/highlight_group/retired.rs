//! Retired `highlight_group.c` (`REOVIM_RUST_CORE`): all 31 non-static C entry points,
//! `color_name_table`, `highlight_arena`, `highlight_unames`, `highlight_init_cmdline`,
//! `reovim_highlight_group_host`, `reovim_highlight_group_boundary_host`, and the file-scope
//! statics and static callbacks previously owned by `highlight_group.c`.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    ColorName, GroupHost,
    boundary::{
        BoundaryHost, reovim_group_get_highlight_name, reovim_group_highlight_exists,
        reovim_group_highlight_group_name, reovim_group_highlight_link_id,
        reovim_group_highlight_num_groups, reovim_group_syn_get_final_id, reovim_group_syn_id2attr,
        reovim_group_syn_id2name, reovim_group_syn_init_cmdline_highlight,
        reovim_group_syn_name2attr, reovim_group_syn_name2id,
    },
    reovim_coloridx_to_name, reovim_do_highlight, reovim_get_highlight_name_ext,
    reovim_highlight_attr_set_all, reovim_highlight_changed, reovim_highlight_color,
    reovim_highlight_has_attr, reovim_init_highlight, reovim_load_colors, reovim_name_to_color,
    reovim_name_to_ctermcolor, reovim_ns_get_hl_defs, reovim_restore_cterm_colors,
    reovim_set_context_in_highlight_cmd, reovim_set_hl_group, reovim_syn_check_group,
    reovim_syn_list_header, reovim_syn_name2id_len, reovim_syn_ns_get_final_id,
    reovim_syn_ns_id2attr,
};
use crate::{
    allocation::{AllocationHost, Arena},
    decoration::{ApiDict, ApiError, ApiString, ProviderHost},
    garray::{ArrayHost, GArray},
    highlight::{HlAttrs, core::Host as HighlightCoreHost},
    maps::{Map, MapHash, Set},
    message::Host as MessageCoreHost,
    ui::Arena as UiArena,
    value::{
        expression::evaluator::{message::MessageHost, parser::ScriptContext},
        window::WindowHost,
    },
};
use core::{
    ffi::{CStr, c_long, c_void},
    mem::size_of,
    ptr,
};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_message_host: MessageHost;
    static reovim_array_host: ArrayHost;
    static reovim_highlight_core_host: HighlightCoreHost;
    static reovim_window_host: WindowHost;
    static reovim_decor_provider_host: ProviderHost;
    static reovim_message_core_host: MessageCoreHost;
    static reovim_allocation_host: AllocationHost;

    static mut normal_fg: i32;
    static mut normal_bg: i32;
    static mut normal_sp: i32;
    static mut cterm_normal_fg_color: i32;
    static mut cterm_normal_bg_color: i32;
    static include_none: i32;
    static include_default: i32;
    static include_link: i32;
    static t_colors: i32;
    static highlight_attr: i32;
    static current_sctx: ScriptContext;
    static updating_screen: bool;
    static mut need_highlight_changed: bool;
    static p_bg: *mut u8;
    static hlf_names: *const u8;
    static mut highlight_attr_last: i32;
    static mut highlight_user: i32;
    static mut highlight_stlnc: i32;
    static mut clear_cmdline: bool;
    static mut msg_grid: u8;
    static got_int: bool;
    static p_verbose: i64;
    static mut msg_col: i32;
    static msg_silent: i32;
    static Columns: i32;
    static starting: i32;
    static exestack: GArray;

    static e_highlight_group_name_invalid_char: u8;
    static e_highlight_group_name_too_long: u8;
    static e_invarg2: u8;

    fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    fn strncasecmp(left: *const u8, right: *const u8, count: usize) -> i32;
    fn atoi(arg: *const u8) -> i32;
    fn strtol(arg: *const u8, endptr: *mut *mut u8, base: i32) -> c_long;
    fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn source_runtime_vim_lua(pat: *mut u8, flags: i32) -> i32;
    fn ui_call_hl_group_set(name: ApiString, hl_id: i32);
    fn reovim_api_direct_arena_dict(arena: *mut UiArena, size: usize) -> ApiDict;
    fn reovim_api_indirect_reovim_highlight_id_error(err: *mut ApiError);
    fn os_delay(ms: u64, ignoreinput: bool);
}

// Verified offsets and constants (from C build headers).
const K_OPT_BACKGROUND: i32 = 13;
const EVENT_COLORSCHEME: i32 = 32;
const EVENT_COLORSCHEMEPRE: i32 = 33;
const DIP_START: i32 = 8;
const DIP_OPT: i32 = 16;

const HL_INVERSE: i32 = 1;
const HL_BOLD: i32 = 2;
const HL_ITALIC: i32 = 4;
const HL_UNDERLINE: i32 = 8;
const HL_UNDERCURL: i32 = 16;
const HL_UNDERDOUBLE: i32 = 24;
const HL_UNDERDOTTED: i32 = 32;
const HL_UNDERDASHED: i32 = 40;
const HL_STANDOUT: i32 = 64;
const HL_STRIKETHROUGH: i32 = 128;
const HL_ALTFONT: i32 = 256;
const HL_DIM: i32 = 512;
const HL_NOCOMBINE: i32 = 1024;
const HL_BLINK: i32 = 32768;
const HL_CONCEALED: i32 = 65536;
const HL_OVERLINE: i32 = 131072;

const HLF_D: i32 = 5;
const HLF_S: i32 = 19;
const HLF_SNC: i32 = 20;
const HLF_INACTIVE: i32 = 60;
const HLF_MSG: i32 = 63;
const HLF_COUNT: i32 = 76;

const EXPAND_NOTHING: i32 = 0;
const EXPAND_HIGHLIGHT: i32 = 13;
const HLATTRS_DICT_SIZE: usize = 24;

const BUF_FNAME: usize = 176;
const SCTX_SID: usize = 0;
const SCTX_LNUM: usize = 8;
const XP_PATTERN: usize = 0;
const XP_CONTEXT: usize = 8;
const WIN_NS_HL_ACTIVE: usize = 32;
const MSG_GRID_BLENDING: usize = 58;
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;
const ESTACK_NAME: usize = 8;

const REOVIM_KIND_CSTR: u32 = 2;

#[repr(transparent)]
pub struct SyncConstPtr(*const u8);
// SAFETY: points to immutable static C string literals.
unsafe impl Sync for SyncConstPtr {}

// SAFETY: `ColorName` only holds immutable static C string pointers and RGB integers.
unsafe impl Sync for ColorName {}

const fn s(text: &CStr) -> *const u8 {
    text.as_ptr().cast()
}

// Exported global data previously owned by `highlight_group.c`.

#[unsafe(no_mangle)]
pub static mut highlight_arena: Arena = Arena {
    block: ptr::null_mut(),
    position: 0,
    size: 0,
};

#[unsafe(no_mangle)]
pub static mut highlight_unames: Map = Map {
    set: Set {
        hash: MapHash {
            buckets: 0,
            size: 0,
            occupied: 0,
            upper: 0,
            keys: 0,
            capacity: 0,
            hash: ptr::null_mut(),
        },
        keys: ptr::null_mut(),
    },
    values: ptr::null_mut(),
};

#[unsafe(no_mangle)]
pub static highlight_init_cmdline: [SyncConstPtr; 141] = [
    SyncConstPtr(s(
        c"NvimInternalError ctermfg=Red ctermbg=Red guifg=Red guibg=Red",
    )),
    SyncConstPtr(s(c"default link NvimAssignment Operator")),
    SyncConstPtr(s(c"default link NvimPlainAssignment NvimAssignment")),
    SyncConstPtr(s(c"default link NvimAugmentedAssignment NvimAssignment")),
    SyncConstPtr(s(
        c"default link NvimAssignmentWithAddition NvimAugmentedAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimAssignmentWithSubtraction NvimAugmentedAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimAssignmentWithConcatenation NvimAugmentedAssignment",
    )),
    SyncConstPtr(s(c"default link NvimOperator Operator")),
    SyncConstPtr(s(c"default link NvimUnaryOperator NvimOperator")),
    SyncConstPtr(s(c"default link NvimUnaryPlus NvimUnaryOperator")),
    SyncConstPtr(s(c"default link NvimUnaryMinus NvimUnaryOperator")),
    SyncConstPtr(s(c"default link NvimNot NvimUnaryOperator")),
    SyncConstPtr(s(c"default link NvimBinaryOperator NvimOperator")),
    SyncConstPtr(s(c"default link NvimComparison NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimComparisonModifier NvimComparison")),
    SyncConstPtr(s(c"default link NvimBinaryPlus NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimBinaryMinus NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimConcat NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimConcatOrSubscript NvimConcat")),
    SyncConstPtr(s(c"default link NvimOr NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimAnd NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimMultiplication NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimDivision NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimMod NvimBinaryOperator")),
    SyncConstPtr(s(c"default link NvimTernary NvimOperator")),
    SyncConstPtr(s(c"default link NvimTernaryColon NvimTernary")),
    SyncConstPtr(s(c"default link NvimParenthesis Delimiter")),
    SyncConstPtr(s(c"default link NvimLambda NvimParenthesis")),
    SyncConstPtr(s(c"default link NvimNestingParenthesis NvimParenthesis")),
    SyncConstPtr(s(c"default link NvimCallingParenthesis NvimParenthesis")),
    SyncConstPtr(s(c"default link NvimSubscript NvimParenthesis")),
    SyncConstPtr(s(c"default link NvimSubscriptBracket NvimSubscript")),
    SyncConstPtr(s(c"default link NvimSubscriptColon NvimSubscript")),
    SyncConstPtr(s(c"default link NvimCurly NvimSubscript")),
    SyncConstPtr(s(c"default link NvimContainer NvimParenthesis")),
    SyncConstPtr(s(c"default link NvimDict NvimContainer")),
    SyncConstPtr(s(c"default link NvimList NvimContainer")),
    SyncConstPtr(s(c"default link NvimIdentifier Identifier")),
    SyncConstPtr(s(c"default link NvimIdentifierScope NvimIdentifier")),
    SyncConstPtr(s(
        c"default link NvimIdentifierScopeDelimiter NvimIdentifier",
    )),
    SyncConstPtr(s(c"default link NvimIdentifierName NvimIdentifier")),
    SyncConstPtr(s(c"default link NvimIdentifierKey NvimIdentifier")),
    SyncConstPtr(s(c"default link NvimColon Delimiter")),
    SyncConstPtr(s(c"default link NvimComma Delimiter")),
    SyncConstPtr(s(c"default link NvimArrow Delimiter")),
    SyncConstPtr(s(c"default link NvimRegister SpecialChar")),
    SyncConstPtr(s(c"default link NvimNumber Number")),
    SyncConstPtr(s(c"default link NvimFloat NvimNumber")),
    SyncConstPtr(s(c"default link NvimNumberPrefix Type")),
    SyncConstPtr(s(c"default link NvimOptionSigil Type")),
    SyncConstPtr(s(c"default link NvimOptionName NvimIdentifier")),
    SyncConstPtr(s(c"default link NvimOptionScope NvimIdentifierScope")),
    SyncConstPtr(s(
        c"default link NvimOptionScopeDelimiter NvimIdentifierScopeDelimiter",
    )),
    SyncConstPtr(s(c"default link NvimEnvironmentSigil NvimOptionSigil")),
    SyncConstPtr(s(c"default link NvimEnvironmentName NvimIdentifier")),
    SyncConstPtr(s(c"default link NvimString String")),
    SyncConstPtr(s(c"default link NvimStringBody NvimString")),
    SyncConstPtr(s(c"default link NvimStringQuote NvimString")),
    SyncConstPtr(s(c"default link NvimStringSpecial SpecialChar")),
    SyncConstPtr(s(c"default link NvimSingleQuote NvimStringQuote")),
    SyncConstPtr(s(c"default link NvimSingleQuotedBody NvimStringBody")),
    SyncConstPtr(s(c"default link NvimSingleQuotedQuote NvimStringSpecial")),
    SyncConstPtr(s(c"default link NvimDoubleQuote NvimStringQuote")),
    SyncConstPtr(s(c"default link NvimDoubleQuotedBody NvimStringBody")),
    SyncConstPtr(s(c"default link NvimDoubleQuotedEscape NvimStringSpecial")),
    SyncConstPtr(s(c"default link NvimFigureBrace NvimInternalError")),
    SyncConstPtr(s(
        c"default link NvimSingleQuotedUnknownEscape NvimInternalError",
    )),
    SyncConstPtr(s(c"default link NvimSpacing Normal")),
    SyncConstPtr(s(
        c"default link NvimInvalidSingleQuotedUnknownEscape NvimInternalError",
    )),
    SyncConstPtr(s(c"default link NvimInvalid Error")),
    SyncConstPtr(s(c"default link NvimInvalidAssignment NvimInvalid")),
    SyncConstPtr(s(
        c"default link NvimInvalidPlainAssignment NvimInvalidAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidAugmentedAssignment NvimInvalidAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidAssignmentWithAddition NvimInvalidAugmentedAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidAssignmentWithSubtraction NvimInvalidAugmentedAssignment",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidAssignmentWithConcatenation NvimInvalidAugmentedAssignment",
    )),
    SyncConstPtr(s(c"default link NvimInvalidOperator NvimInvalid")),
    SyncConstPtr(s(
        c"default link NvimInvalidUnaryOperator NvimInvalidOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidUnaryPlus NvimInvalidUnaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidUnaryMinus NvimInvalidUnaryOperator",
    )),
    SyncConstPtr(s(c"default link NvimInvalidNot NvimInvalidUnaryOperator")),
    SyncConstPtr(s(
        c"default link NvimInvalidBinaryOperator NvimInvalidOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidComparison NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidComparisonModifier NvimInvalidComparison",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidBinaryPlus NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidBinaryMinus NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidConcat NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidConcatOrSubscript NvimInvalidConcat",
    )),
    SyncConstPtr(s(c"default link NvimInvalidOr NvimInvalidBinaryOperator")),
    SyncConstPtr(s(c"default link NvimInvalidAnd NvimInvalidBinaryOperator")),
    SyncConstPtr(s(
        c"default link NvimInvalidMultiplication NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidDivision NvimInvalidBinaryOperator",
    )),
    SyncConstPtr(s(c"default link NvimInvalidMod NvimInvalidBinaryOperator")),
    SyncConstPtr(s(c"default link NvimInvalidTernary NvimInvalidOperator")),
    SyncConstPtr(s(
        c"default link NvimInvalidTernaryColon NvimInvalidTernary",
    )),
    SyncConstPtr(s(c"default link NvimInvalidDelimiter NvimInvalid")),
    SyncConstPtr(s(
        c"default link NvimInvalidParenthesis NvimInvalidDelimiter",
    )),
    SyncConstPtr(s(c"default link NvimInvalidLambda NvimInvalidParenthesis")),
    SyncConstPtr(s(
        c"default link NvimInvalidNestingParenthesis NvimInvalidParenthesis",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidCallingParenthesis NvimInvalidParenthesis",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSubscript NvimInvalidParenthesis",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSubscriptBracket NvimInvalidSubscript",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSubscriptColon NvimInvalidSubscript",
    )),
    SyncConstPtr(s(c"default link NvimInvalidCurly NvimInvalidSubscript")),
    SyncConstPtr(s(
        c"default link NvimInvalidContainer NvimInvalidParenthesis",
    )),
    SyncConstPtr(s(c"default link NvimInvalidDict NvimInvalidContainer")),
    SyncConstPtr(s(c"default link NvimInvalidList NvimInvalidContainer")),
    SyncConstPtr(s(c"default link NvimInvalidValue NvimInvalid")),
    SyncConstPtr(s(c"default link NvimInvalidIdentifier NvimInvalidValue")),
    SyncConstPtr(s(
        c"default link NvimInvalidIdentifierScope NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidIdentifierScopeDelimiter NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidIdentifierName NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidIdentifierKey NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(c"default link NvimInvalidColon NvimInvalidDelimiter")),
    SyncConstPtr(s(c"default link NvimInvalidComma NvimInvalidDelimiter")),
    SyncConstPtr(s(c"default link NvimInvalidArrow NvimInvalidDelimiter")),
    SyncConstPtr(s(c"default link NvimInvalidRegister NvimInvalidValue")),
    SyncConstPtr(s(c"default link NvimInvalidNumber NvimInvalidValue")),
    SyncConstPtr(s(c"default link NvimInvalidFloat NvimInvalidNumber")),
    SyncConstPtr(s(c"default link NvimInvalidNumberPrefix NvimInvalidNumber")),
    SyncConstPtr(s(
        c"default link NvimInvalidOptionSigil NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidOptionName NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidOptionScope NvimInvalidIdentifierScope",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidOptionScopeDelimiter NvimInvalidIdentifierScopeDelimiter",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidEnvironmentSigil NvimInvalidOptionSigil",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidEnvironmentName NvimInvalidIdentifier",
    )),
    SyncConstPtr(s(c"default link NvimInvalidString NvimInvalidValue")),
    SyncConstPtr(s(c"default link NvimInvalidStringBody NvimStringBody")),
    SyncConstPtr(s(c"default link NvimInvalidStringQuote NvimInvalidString")),
    SyncConstPtr(s(
        c"default link NvimInvalidStringSpecial NvimStringSpecial",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSingleQuote NvimInvalidStringQuote",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSingleQuotedBody NvimInvalidStringBody",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidSingleQuotedQuote NvimInvalidStringSpecial",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidDoubleQuote NvimInvalidStringQuote",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidDoubleQuotedBody NvimInvalidStringBody",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidDoubleQuotedEscape NvimInvalidStringSpecial",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidDoubleQuotedUnknownEscape NvimInvalidValue",
    )),
    SyncConstPtr(s(
        c"default link NvimInvalidFigureBrace NvimInvalidDelimiter",
    )),
    SyncConstPtr(s(c"default link NvimInvalidSpacing ErrorMsg")),
    SyncConstPtr(s(
        c"default link NvimDoubleQuotedUnknownEscape NvimInvalidValue",
    )),
    SyncConstPtr(ptr::null()),
];

#[unsafe(no_mangle)]
pub static mut color_name_table: [ColorName; 708] = [
    ColorName {
        name: s(c"AliceBlue"),
        color: 0xf0f8ff,
    },
    ColorName {
        name: s(c"AntiqueWhite"),
        color: 0xfaebd7,
    },
    ColorName {
        name: s(c"AntiqueWhite1"),
        color: 0xffefdb,
    },
    ColorName {
        name: s(c"AntiqueWhite2"),
        color: 0xeedfcc,
    },
    ColorName {
        name: s(c"AntiqueWhite3"),
        color: 0xcdc0b0,
    },
    ColorName {
        name: s(c"AntiqueWhite4"),
        color: 0x8b8378,
    },
    ColorName {
        name: s(c"Aqua"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Aquamarine"),
        color: 0x7fffd4,
    },
    ColorName {
        name: s(c"Aquamarine1"),
        color: 0x7fffd4,
    },
    ColorName {
        name: s(c"Aquamarine2"),
        color: 0x76eec6,
    },
    ColorName {
        name: s(c"Aquamarine3"),
        color: 0x66cdaa,
    },
    ColorName {
        name: s(c"Aquamarine4"),
        color: 0x458b74,
    },
    ColorName {
        name: s(c"Azure"),
        color: 0xf0ffff,
    },
    ColorName {
        name: s(c"Azure1"),
        color: 0xf0ffff,
    },
    ColorName {
        name: s(c"Azure2"),
        color: 0xe0eeee,
    },
    ColorName {
        name: s(c"Azure3"),
        color: 0xc1cdcd,
    },
    ColorName {
        name: s(c"Azure4"),
        color: 0x838b8b,
    },
    ColorName {
        name: s(c"Beige"),
        color: 0xf5f5dc,
    },
    ColorName {
        name: s(c"Bisque"),
        color: 0xffe4c4,
    },
    ColorName {
        name: s(c"Bisque1"),
        color: 0xffe4c4,
    },
    ColorName {
        name: s(c"Bisque2"),
        color: 0xeed5b7,
    },
    ColorName {
        name: s(c"Bisque3"),
        color: 0xcdb79e,
    },
    ColorName {
        name: s(c"Bisque4"),
        color: 0x8b7d6b,
    },
    ColorName {
        name: s(c"Black"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"BlanchedAlmond"),
        color: 0xffebcd,
    },
    ColorName {
        name: s(c"Blue"),
        color: 0x0000ff,
    },
    ColorName {
        name: s(c"Blue1"),
        color: 0x0000ff,
    },
    ColorName {
        name: s(c"Blue2"),
        color: 0x0000ee,
    },
    ColorName {
        name: s(c"Blue3"),
        color: 0x0000cd,
    },
    ColorName {
        name: s(c"Blue4"),
        color: 0x00008b,
    },
    ColorName {
        name: s(c"BlueViolet"),
        color: 0x8a2be2,
    },
    ColorName {
        name: s(c"Brown"),
        color: 0xa52a2a,
    },
    ColorName {
        name: s(c"Brown1"),
        color: 0xff4040,
    },
    ColorName {
        name: s(c"Brown2"),
        color: 0xee3b3b,
    },
    ColorName {
        name: s(c"Brown3"),
        color: 0xcd3333,
    },
    ColorName {
        name: s(c"Brown4"),
        color: 0x8b2323,
    },
    ColorName {
        name: s(c"BurlyWood"),
        color: 0xdeb887,
    },
    ColorName {
        name: s(c"Burlywood1"),
        color: 0xffd39b,
    },
    ColorName {
        name: s(c"Burlywood2"),
        color: 0xeec591,
    },
    ColorName {
        name: s(c"Burlywood3"),
        color: 0xcdaa7d,
    },
    ColorName {
        name: s(c"Burlywood4"),
        color: 0x8b7355,
    },
    ColorName {
        name: s(c"CadetBlue"),
        color: 0x5f9ea0,
    },
    ColorName {
        name: s(c"CadetBlue1"),
        color: 0x98f5ff,
    },
    ColorName {
        name: s(c"CadetBlue2"),
        color: 0x8ee5ee,
    },
    ColorName {
        name: s(c"CadetBlue3"),
        color: 0x7ac5cd,
    },
    ColorName {
        name: s(c"CadetBlue4"),
        color: 0x53868b,
    },
    ColorName {
        name: s(c"ChartReuse"),
        color: 0x7fff00,
    },
    ColorName {
        name: s(c"Chartreuse1"),
        color: 0x7fff00,
    },
    ColorName {
        name: s(c"Chartreuse2"),
        color: 0x76ee00,
    },
    ColorName {
        name: s(c"Chartreuse3"),
        color: 0x66cd00,
    },
    ColorName {
        name: s(c"Chartreuse4"),
        color: 0x458b00,
    },
    ColorName {
        name: s(c"Chocolate"),
        color: 0xd2691e,
    },
    ColorName {
        name: s(c"Chocolate1"),
        color: 0xff7f24,
    },
    ColorName {
        name: s(c"Chocolate2"),
        color: 0xee7621,
    },
    ColorName {
        name: s(c"Chocolate3"),
        color: 0xcd661d,
    },
    ColorName {
        name: s(c"Chocolate4"),
        color: 0x8b4513,
    },
    ColorName {
        name: s(c"Coral"),
        color: 0xff7f50,
    },
    ColorName {
        name: s(c"Coral1"),
        color: 0xff7256,
    },
    ColorName {
        name: s(c"Coral2"),
        color: 0xee6a50,
    },
    ColorName {
        name: s(c"Coral3"),
        color: 0xcd5b45,
    },
    ColorName {
        name: s(c"Coral4"),
        color: 0x8b3e2f,
    },
    ColorName {
        name: s(c"CornFlowerBlue"),
        color: 0x6495ed,
    },
    ColorName {
        name: s(c"Cornsilk"),
        color: 0xfff8dc,
    },
    ColorName {
        name: s(c"Cornsilk1"),
        color: 0xfff8dc,
    },
    ColorName {
        name: s(c"Cornsilk2"),
        color: 0xeee8cd,
    },
    ColorName {
        name: s(c"Cornsilk3"),
        color: 0xcdc8b1,
    },
    ColorName {
        name: s(c"Cornsilk4"),
        color: 0x8b8878,
    },
    ColorName {
        name: s(c"Crimson"),
        color: 0xdc143c,
    },
    ColorName {
        name: s(c"Cyan"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Cyan1"),
        color: 0x00ffff,
    },
    ColorName {
        name: s(c"Cyan2"),
        color: 0x00eeee,
    },
    ColorName {
        name: s(c"Cyan3"),
        color: 0x00cdcd,
    },
    ColorName {
        name: s(c"Cyan4"),
        color: 0x008b8b,
    },
    ColorName {
        name: s(c"DarkBlue"),
        color: 0x00008b,
    },
    ColorName {
        name: s(c"DarkCyan"),
        color: 0x008b8b,
    },
    ColorName {
        name: s(c"DarkGoldenrod"),
        color: 0xb8860b,
    },
    ColorName {
        name: s(c"DarkGoldenrod1"),
        color: 0xffb90f,
    },
    ColorName {
        name: s(c"DarkGoldenrod2"),
        color: 0xeead0e,
    },
    ColorName {
        name: s(c"DarkGoldenrod3"),
        color: 0xcd950c,
    },
    ColorName {
        name: s(c"DarkGoldenrod4"),
        color: 0x8b6508,
    },
    ColorName {
        name: s(c"DarkGray"),
        color: 0xa9a9a9,
    },
    ColorName {
        name: s(c"DarkGreen"),
        color: 0x006400,
    },
    ColorName {
        name: s(c"DarkGrey"),
        color: 0xa9a9a9,
    },
    ColorName {
        name: s(c"DarkKhaki"),
        color: 0xbdb76b,
    },
    ColorName {
        name: s(c"DarkMagenta"),
        color: 0x8b008b,
    },
    ColorName {
        name: s(c"DarkOliveGreen"),
        color: 0x556b2f,
    },
    ColorName {
        name: s(c"DarkOliveGreen1"),
        color: 0xcaff70,
    },
    ColorName {
        name: s(c"DarkOliveGreen2"),
        color: 0xbcee68,
    },
    ColorName {
        name: s(c"DarkOliveGreen3"),
        color: 0xa2cd5a,
    },
    ColorName {
        name: s(c"DarkOliveGreen4"),
        color: 0x6e8b3d,
    },
    ColorName {
        name: s(c"DarkOrange"),
        color: 0xff8c00,
    },
    ColorName {
        name: s(c"DarkOrange1"),
        color: 0xff7f00,
    },
    ColorName {
        name: s(c"DarkOrange2"),
        color: 0xee7600,
    },
    ColorName {
        name: s(c"DarkOrange3"),
        color: 0xcd6600,
    },
    ColorName {
        name: s(c"DarkOrange4"),
        color: 0x8b4500,
    },
    ColorName {
        name: s(c"DarkOrchid"),
        color: 0x9932cc,
    },
    ColorName {
        name: s(c"DarkOrchid1"),
        color: 0xbf3eff,
    },
    ColorName {
        name: s(c"DarkOrchid2"),
        color: 0xb23aee,
    },
    ColorName {
        name: s(c"DarkOrchid3"),
        color: 0x9a32cd,
    },
    ColorName {
        name: s(c"DarkOrchid4"),
        color: 0x68228b,
    },
    ColorName {
        name: s(c"DarkRed"),
        color: 0x8b0000,
    },
    ColorName {
        name: s(c"DarkSalmon"),
        color: 0xe9967a,
    },
    ColorName {
        name: s(c"DarkSeaGreen"),
        color: 0x8fbc8f,
    },
    ColorName {
        name: s(c"DarkSeaGreen1"),
        color: 0xc1ffc1,
    },
    ColorName {
        name: s(c"DarkSeaGreen2"),
        color: 0xb4eeb4,
    },
    ColorName {
        name: s(c"DarkSeaGreen3"),
        color: 0x9bcd9b,
    },
    ColorName {
        name: s(c"DarkSeaGreen4"),
        color: 0x698b69,
    },
    ColorName {
        name: s(c"DarkSlateBlue"),
        color: 0x483d8b,
    },
    ColorName {
        name: s(c"DarkSlateGray"),
        color: 0x2f4f4f,
    },
    ColorName {
        name: s(c"DarkSlateGray1"),
        color: 0x97ffff,
    },
    ColorName {
        name: s(c"DarkSlateGray2"),
        color: 0x8deeee,
    },
    ColorName {
        name: s(c"DarkSlateGray3"),
        color: 0x79cdcd,
    },
    ColorName {
        name: s(c"DarkSlateGray4"),
        color: 0x528b8b,
    },
    ColorName {
        name: s(c"DarkSlateGrey"),
        color: 0x2f4f4f,
    },
    ColorName {
        name: s(c"DarkTurquoise"),
        color: 0x00ced1,
    },
    ColorName {
        name: s(c"DarkViolet"),
        color: 0x9400d3,
    },
    ColorName {
        name: s(c"DarkYellow"),
        color: 0xbbbb00,
    },
    ColorName {
        name: s(c"DeepPink"),
        color: 0xff1493,
    },
    ColorName {
        name: s(c"DeepPink1"),
        color: 0xff1493,
    },
    ColorName {
        name: s(c"DeepPink2"),
        color: 0xee1289,
    },
    ColorName {
        name: s(c"DeepPink3"),
        color: 0xcd1076,
    },
    ColorName {
        name: s(c"DeepPink4"),
        color: 0x8b0a50,
    },
    ColorName {
        name: s(c"DeepSkyBlue"),
        color: 0x00bfff,
    },
    ColorName {
        name: s(c"DeepSkyBlue1"),
        color: 0x00bfff,
    },
    ColorName {
        name: s(c"DeepSkyBlue2"),
        color: 0x00b2ee,
    },
    ColorName {
        name: s(c"DeepSkyBlue3"),
        color: 0x009acd,
    },
    ColorName {
        name: s(c"DeepSkyBlue4"),
        color: 0x00688b,
    },
    ColorName {
        name: s(c"DimGray"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"DimGrey"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"DodgerBlue"),
        color: 0x1e90ff,
    },
    ColorName {
        name: s(c"DodgerBlue1"),
        color: 0x1e90ff,
    },
    ColorName {
        name: s(c"DodgerBlue2"),
        color: 0x1c86ee,
    },
    ColorName {
        name: s(c"DodgerBlue3"),
        color: 0x1874cd,
    },
    ColorName {
        name: s(c"DodgerBlue4"),
        color: 0x104e8b,
    },
    ColorName {
        name: s(c"Firebrick"),
        color: 0xb22222,
    },
    ColorName {
        name: s(c"Firebrick1"),
        color: 0xff3030,
    },
    ColorName {
        name: s(c"Firebrick2"),
        color: 0xee2c2c,
    },
    ColorName {
        name: s(c"Firebrick3"),
        color: 0xcd2626,
    },
    ColorName {
        name: s(c"Firebrick4"),
        color: 0x8b1a1a,
    },
    ColorName {
        name: s(c"FloralWhite"),
        color: 0xfffaf0,
    },
    ColorName {
        name: s(c"ForestGreen"),
        color: 0x228b22,
    },
    ColorName {
        name: s(c"Fuchsia"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Gainsboro"),
        color: 0xdcdcdc,
    },
    ColorName {
        name: s(c"GhostWhite"),
        color: 0xf8f8ff,
    },
    ColorName {
        name: s(c"Gold"),
        color: 0xffd700,
    },
    ColorName {
        name: s(c"Gold1"),
        color: 0xffd700,
    },
    ColorName {
        name: s(c"Gold2"),
        color: 0xeec900,
    },
    ColorName {
        name: s(c"Gold3"),
        color: 0xcdad00,
    },
    ColorName {
        name: s(c"Gold4"),
        color: 0x8b7500,
    },
    ColorName {
        name: s(c"Goldenrod"),
        color: 0xdaa520,
    },
    ColorName {
        name: s(c"Goldenrod1"),
        color: 0xffc125,
    },
    ColorName {
        name: s(c"Goldenrod2"),
        color: 0xeeb422,
    },
    ColorName {
        name: s(c"Goldenrod3"),
        color: 0xcd9b1d,
    },
    ColorName {
        name: s(c"Goldenrod4"),
        color: 0x8b6914,
    },
    ColorName {
        name: s(c"Gray"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"Gray0"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"Gray1"),
        color: 0x030303,
    },
    ColorName {
        name: s(c"Gray10"),
        color: 0x1a1a1a,
    },
    ColorName {
        name: s(c"Gray100"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"Gray11"),
        color: 0x1c1c1c,
    },
    ColorName {
        name: s(c"Gray12"),
        color: 0x1f1f1f,
    },
    ColorName {
        name: s(c"Gray13"),
        color: 0x212121,
    },
    ColorName {
        name: s(c"Gray14"),
        color: 0x242424,
    },
    ColorName {
        name: s(c"Gray15"),
        color: 0x262626,
    },
    ColorName {
        name: s(c"Gray16"),
        color: 0x292929,
    },
    ColorName {
        name: s(c"Gray17"),
        color: 0x2b2b2b,
    },
    ColorName {
        name: s(c"Gray18"),
        color: 0x2e2e2e,
    },
    ColorName {
        name: s(c"Gray19"),
        color: 0x303030,
    },
    ColorName {
        name: s(c"Gray2"),
        color: 0x050505,
    },
    ColorName {
        name: s(c"Gray20"),
        color: 0x333333,
    },
    ColorName {
        name: s(c"Gray21"),
        color: 0x363636,
    },
    ColorName {
        name: s(c"Gray22"),
        color: 0x383838,
    },
    ColorName {
        name: s(c"Gray23"),
        color: 0x3b3b3b,
    },
    ColorName {
        name: s(c"Gray24"),
        color: 0x3d3d3d,
    },
    ColorName {
        name: s(c"Gray25"),
        color: 0x404040,
    },
    ColorName {
        name: s(c"Gray26"),
        color: 0x424242,
    },
    ColorName {
        name: s(c"Gray27"),
        color: 0x454545,
    },
    ColorName {
        name: s(c"Gray28"),
        color: 0x474747,
    },
    ColorName {
        name: s(c"Gray29"),
        color: 0x4a4a4a,
    },
    ColorName {
        name: s(c"Gray3"),
        color: 0x080808,
    },
    ColorName {
        name: s(c"Gray30"),
        color: 0x4d4d4d,
    },
    ColorName {
        name: s(c"Gray31"),
        color: 0x4f4f4f,
    },
    ColorName {
        name: s(c"Gray32"),
        color: 0x525252,
    },
    ColorName {
        name: s(c"Gray33"),
        color: 0x545454,
    },
    ColorName {
        name: s(c"Gray34"),
        color: 0x575757,
    },
    ColorName {
        name: s(c"Gray35"),
        color: 0x595959,
    },
    ColorName {
        name: s(c"Gray36"),
        color: 0x5c5c5c,
    },
    ColorName {
        name: s(c"Gray37"),
        color: 0x5e5e5e,
    },
    ColorName {
        name: s(c"Gray38"),
        color: 0x616161,
    },
    ColorName {
        name: s(c"Gray39"),
        color: 0x636363,
    },
    ColorName {
        name: s(c"Gray4"),
        color: 0x0a0a0a,
    },
    ColorName {
        name: s(c"Gray40"),
        color: 0x666666,
    },
    ColorName {
        name: s(c"Gray41"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"Gray42"),
        color: 0x6b6b6b,
    },
    ColorName {
        name: s(c"Gray43"),
        color: 0x6e6e6e,
    },
    ColorName {
        name: s(c"Gray44"),
        color: 0x707070,
    },
    ColorName {
        name: s(c"Gray45"),
        color: 0x737373,
    },
    ColorName {
        name: s(c"Gray46"),
        color: 0x757575,
    },
    ColorName {
        name: s(c"Gray47"),
        color: 0x787878,
    },
    ColorName {
        name: s(c"Gray48"),
        color: 0x7a7a7a,
    },
    ColorName {
        name: s(c"Gray49"),
        color: 0x7d7d7d,
    },
    ColorName {
        name: s(c"Gray5"),
        color: 0x0d0d0d,
    },
    ColorName {
        name: s(c"Gray50"),
        color: 0x7f7f7f,
    },
    ColorName {
        name: s(c"Gray51"),
        color: 0x828282,
    },
    ColorName {
        name: s(c"Gray52"),
        color: 0x858585,
    },
    ColorName {
        name: s(c"Gray53"),
        color: 0x878787,
    },
    ColorName {
        name: s(c"Gray54"),
        color: 0x8a8a8a,
    },
    ColorName {
        name: s(c"Gray55"),
        color: 0x8c8c8c,
    },
    ColorName {
        name: s(c"Gray56"),
        color: 0x8f8f8f,
    },
    ColorName {
        name: s(c"Gray57"),
        color: 0x919191,
    },
    ColorName {
        name: s(c"Gray58"),
        color: 0x949494,
    },
    ColorName {
        name: s(c"Gray59"),
        color: 0x969696,
    },
    ColorName {
        name: s(c"Gray6"),
        color: 0x0f0f0f,
    },
    ColorName {
        name: s(c"Gray60"),
        color: 0x999999,
    },
    ColorName {
        name: s(c"Gray61"),
        color: 0x9c9c9c,
    },
    ColorName {
        name: s(c"Gray62"),
        color: 0x9e9e9e,
    },
    ColorName {
        name: s(c"Gray63"),
        color: 0xa1a1a1,
    },
    ColorName {
        name: s(c"Gray64"),
        color: 0xa3a3a3,
    },
    ColorName {
        name: s(c"Gray65"),
        color: 0xa6a6a6,
    },
    ColorName {
        name: s(c"Gray66"),
        color: 0xa8a8a8,
    },
    ColorName {
        name: s(c"Gray67"),
        color: 0xababab,
    },
    ColorName {
        name: s(c"Gray68"),
        color: 0xadadad,
    },
    ColorName {
        name: s(c"Gray69"),
        color: 0xb0b0b0,
    },
    ColorName {
        name: s(c"Gray7"),
        color: 0x121212,
    },
    ColorName {
        name: s(c"Gray70"),
        color: 0xb3b3b3,
    },
    ColorName {
        name: s(c"Gray71"),
        color: 0xb5b5b5,
    },
    ColorName {
        name: s(c"Gray72"),
        color: 0xb8b8b8,
    },
    ColorName {
        name: s(c"Gray73"),
        color: 0xbababa,
    },
    ColorName {
        name: s(c"Gray74"),
        color: 0xbdbdbd,
    },
    ColorName {
        name: s(c"Gray75"),
        color: 0xbfbfbf,
    },
    ColorName {
        name: s(c"Gray76"),
        color: 0xc2c2c2,
    },
    ColorName {
        name: s(c"Gray77"),
        color: 0xc4c4c4,
    },
    ColorName {
        name: s(c"Gray78"),
        color: 0xc7c7c7,
    },
    ColorName {
        name: s(c"Gray79"),
        color: 0xc9c9c9,
    },
    ColorName {
        name: s(c"Gray8"),
        color: 0x141414,
    },
    ColorName {
        name: s(c"Gray80"),
        color: 0xcccccc,
    },
    ColorName {
        name: s(c"Gray81"),
        color: 0xcfcfcf,
    },
    ColorName {
        name: s(c"Gray82"),
        color: 0xd1d1d1,
    },
    ColorName {
        name: s(c"Gray83"),
        color: 0xd4d4d4,
    },
    ColorName {
        name: s(c"Gray84"),
        color: 0xd6d6d6,
    },
    ColorName {
        name: s(c"Gray85"),
        color: 0xd9d9d9,
    },
    ColorName {
        name: s(c"Gray86"),
        color: 0xdbdbdb,
    },
    ColorName {
        name: s(c"Gray87"),
        color: 0xdedede,
    },
    ColorName {
        name: s(c"Gray88"),
        color: 0xe0e0e0,
    },
    ColorName {
        name: s(c"Gray89"),
        color: 0xe3e3e3,
    },
    ColorName {
        name: s(c"Gray9"),
        color: 0x171717,
    },
    ColorName {
        name: s(c"Gray90"),
        color: 0xe5e5e5,
    },
    ColorName {
        name: s(c"Gray91"),
        color: 0xe8e8e8,
    },
    ColorName {
        name: s(c"Gray92"),
        color: 0xebebeb,
    },
    ColorName {
        name: s(c"Gray93"),
        color: 0xededed,
    },
    ColorName {
        name: s(c"Gray94"),
        color: 0xf0f0f0,
    },
    ColorName {
        name: s(c"Gray95"),
        color: 0xf2f2f2,
    },
    ColorName {
        name: s(c"Gray96"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"Gray97"),
        color: 0xf7f7f7,
    },
    ColorName {
        name: s(c"Gray98"),
        color: 0xfafafa,
    },
    ColorName {
        name: s(c"Gray99"),
        color: 0xfcfcfc,
    },
    ColorName {
        name: s(c"Green"),
        color: 0x008000,
    },
    ColorName {
        name: s(c"Green1"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"Green2"),
        color: 0x00ee00,
    },
    ColorName {
        name: s(c"Green3"),
        color: 0x00cd00,
    },
    ColorName {
        name: s(c"Green4"),
        color: 0x008b00,
    },
    ColorName {
        name: s(c"GreenYellow"),
        color: 0xadff2f,
    },
    ColorName {
        name: s(c"Grey"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"Grey0"),
        color: 0x000000,
    },
    ColorName {
        name: s(c"Grey1"),
        color: 0x030303,
    },
    ColorName {
        name: s(c"Grey10"),
        color: 0x1a1a1a,
    },
    ColorName {
        name: s(c"Grey100"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"Grey11"),
        color: 0x1c1c1c,
    },
    ColorName {
        name: s(c"Grey12"),
        color: 0x1f1f1f,
    },
    ColorName {
        name: s(c"Grey13"),
        color: 0x212121,
    },
    ColorName {
        name: s(c"Grey14"),
        color: 0x242424,
    },
    ColorName {
        name: s(c"Grey15"),
        color: 0x262626,
    },
    ColorName {
        name: s(c"Grey16"),
        color: 0x292929,
    },
    ColorName {
        name: s(c"Grey17"),
        color: 0x2b2b2b,
    },
    ColorName {
        name: s(c"Grey18"),
        color: 0x2e2e2e,
    },
    ColorName {
        name: s(c"Grey19"),
        color: 0x303030,
    },
    ColorName {
        name: s(c"Grey2"),
        color: 0x050505,
    },
    ColorName {
        name: s(c"Grey20"),
        color: 0x333333,
    },
    ColorName {
        name: s(c"Grey21"),
        color: 0x363636,
    },
    ColorName {
        name: s(c"Grey22"),
        color: 0x383838,
    },
    ColorName {
        name: s(c"Grey23"),
        color: 0x3b3b3b,
    },
    ColorName {
        name: s(c"Grey24"),
        color: 0x3d3d3d,
    },
    ColorName {
        name: s(c"Grey25"),
        color: 0x404040,
    },
    ColorName {
        name: s(c"Grey26"),
        color: 0x424242,
    },
    ColorName {
        name: s(c"Grey27"),
        color: 0x454545,
    },
    ColorName {
        name: s(c"Grey28"),
        color: 0x474747,
    },
    ColorName {
        name: s(c"Grey29"),
        color: 0x4a4a4a,
    },
    ColorName {
        name: s(c"Grey3"),
        color: 0x080808,
    },
    ColorName {
        name: s(c"Grey30"),
        color: 0x4d4d4d,
    },
    ColorName {
        name: s(c"Grey31"),
        color: 0x4f4f4f,
    },
    ColorName {
        name: s(c"Grey32"),
        color: 0x525252,
    },
    ColorName {
        name: s(c"Grey33"),
        color: 0x545454,
    },
    ColorName {
        name: s(c"Grey34"),
        color: 0x575757,
    },
    ColorName {
        name: s(c"Grey35"),
        color: 0x595959,
    },
    ColorName {
        name: s(c"Grey36"),
        color: 0x5c5c5c,
    },
    ColorName {
        name: s(c"Grey37"),
        color: 0x5e5e5e,
    },
    ColorName {
        name: s(c"Grey38"),
        color: 0x616161,
    },
    ColorName {
        name: s(c"Grey39"),
        color: 0x636363,
    },
    ColorName {
        name: s(c"Grey4"),
        color: 0x0a0a0a,
    },
    ColorName {
        name: s(c"Grey40"),
        color: 0x666666,
    },
    ColorName {
        name: s(c"Grey41"),
        color: 0x696969,
    },
    ColorName {
        name: s(c"Grey42"),
        color: 0x6b6b6b,
    },
    ColorName {
        name: s(c"Grey43"),
        color: 0x6e6e6e,
    },
    ColorName {
        name: s(c"Grey44"),
        color: 0x707070,
    },
    ColorName {
        name: s(c"Grey45"),
        color: 0x737373,
    },
    ColorName {
        name: s(c"Grey46"),
        color: 0x757575,
    },
    ColorName {
        name: s(c"Grey47"),
        color: 0x787878,
    },
    ColorName {
        name: s(c"Grey48"),
        color: 0x7a7a7a,
    },
    ColorName {
        name: s(c"Grey49"),
        color: 0x7d7d7d,
    },
    ColorName {
        name: s(c"Grey5"),
        color: 0x0d0d0d,
    },
    ColorName {
        name: s(c"Grey50"),
        color: 0x7f7f7f,
    },
    ColorName {
        name: s(c"Grey51"),
        color: 0x828282,
    },
    ColorName {
        name: s(c"Grey52"),
        color: 0x858585,
    },
    ColorName {
        name: s(c"Grey53"),
        color: 0x878787,
    },
    ColorName {
        name: s(c"Grey54"),
        color: 0x8a8a8a,
    },
    ColorName {
        name: s(c"Grey55"),
        color: 0x8c8c8c,
    },
    ColorName {
        name: s(c"Grey56"),
        color: 0x8f8f8f,
    },
    ColorName {
        name: s(c"Grey57"),
        color: 0x919191,
    },
    ColorName {
        name: s(c"Grey58"),
        color: 0x949494,
    },
    ColorName {
        name: s(c"Grey59"),
        color: 0x969696,
    },
    ColorName {
        name: s(c"Grey6"),
        color: 0x0f0f0f,
    },
    ColorName {
        name: s(c"Grey60"),
        color: 0x999999,
    },
    ColorName {
        name: s(c"Grey61"),
        color: 0x9c9c9c,
    },
    ColorName {
        name: s(c"Grey62"),
        color: 0x9e9e9e,
    },
    ColorName {
        name: s(c"Grey63"),
        color: 0xa1a1a1,
    },
    ColorName {
        name: s(c"Grey64"),
        color: 0xa3a3a3,
    },
    ColorName {
        name: s(c"Grey65"),
        color: 0xa6a6a6,
    },
    ColorName {
        name: s(c"Grey66"),
        color: 0xa8a8a8,
    },
    ColorName {
        name: s(c"Grey67"),
        color: 0xababab,
    },
    ColorName {
        name: s(c"Grey68"),
        color: 0xadadad,
    },
    ColorName {
        name: s(c"Grey69"),
        color: 0xb0b0b0,
    },
    ColorName {
        name: s(c"Grey7"),
        color: 0x121212,
    },
    ColorName {
        name: s(c"Grey70"),
        color: 0xb3b3b3,
    },
    ColorName {
        name: s(c"Grey71"),
        color: 0xb5b5b5,
    },
    ColorName {
        name: s(c"Grey72"),
        color: 0xb8b8b8,
    },
    ColorName {
        name: s(c"Grey73"),
        color: 0xbababa,
    },
    ColorName {
        name: s(c"Grey74"),
        color: 0xbdbdbd,
    },
    ColorName {
        name: s(c"Grey75"),
        color: 0xbfbfbf,
    },
    ColorName {
        name: s(c"Grey76"),
        color: 0xc2c2c2,
    },
    ColorName {
        name: s(c"Grey77"),
        color: 0xc4c4c4,
    },
    ColorName {
        name: s(c"Grey78"),
        color: 0xc7c7c7,
    },
    ColorName {
        name: s(c"Grey79"),
        color: 0xc9c9c9,
    },
    ColorName {
        name: s(c"Grey8"),
        color: 0x141414,
    },
    ColorName {
        name: s(c"Grey80"),
        color: 0xcccccc,
    },
    ColorName {
        name: s(c"Grey81"),
        color: 0xcfcfcf,
    },
    ColorName {
        name: s(c"Grey82"),
        color: 0xd1d1d1,
    },
    ColorName {
        name: s(c"Grey83"),
        color: 0xd4d4d4,
    },
    ColorName {
        name: s(c"Grey84"),
        color: 0xd6d6d6,
    },
    ColorName {
        name: s(c"Grey85"),
        color: 0xd9d9d9,
    },
    ColorName {
        name: s(c"Grey86"),
        color: 0xdbdbdb,
    },
    ColorName {
        name: s(c"Grey87"),
        color: 0xdedede,
    },
    ColorName {
        name: s(c"Grey88"),
        color: 0xe0e0e0,
    },
    ColorName {
        name: s(c"Grey89"),
        color: 0xe3e3e3,
    },
    ColorName {
        name: s(c"Grey9"),
        color: 0x171717,
    },
    ColorName {
        name: s(c"Grey90"),
        color: 0xe5e5e5,
    },
    ColorName {
        name: s(c"Grey91"),
        color: 0xe8e8e8,
    },
    ColorName {
        name: s(c"Grey92"),
        color: 0xebebeb,
    },
    ColorName {
        name: s(c"Grey93"),
        color: 0xededed,
    },
    ColorName {
        name: s(c"Grey94"),
        color: 0xf0f0f0,
    },
    ColorName {
        name: s(c"Grey95"),
        color: 0xf2f2f2,
    },
    ColorName {
        name: s(c"Grey96"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"Grey97"),
        color: 0xf7f7f7,
    },
    ColorName {
        name: s(c"Grey98"),
        color: 0xfafafa,
    },
    ColorName {
        name: s(c"Grey99"),
        color: 0xfcfcfc,
    },
    ColorName {
        name: s(c"Honeydew"),
        color: 0xf0fff0,
    },
    ColorName {
        name: s(c"Honeydew1"),
        color: 0xf0fff0,
    },
    ColorName {
        name: s(c"Honeydew2"),
        color: 0xe0eee0,
    },
    ColorName {
        name: s(c"Honeydew3"),
        color: 0xc1cdc1,
    },
    ColorName {
        name: s(c"Honeydew4"),
        color: 0x838b83,
    },
    ColorName {
        name: s(c"HotPink"),
        color: 0xff69b4,
    },
    ColorName {
        name: s(c"HotPink1"),
        color: 0xff6eb4,
    },
    ColorName {
        name: s(c"HotPink2"),
        color: 0xee6aa7,
    },
    ColorName {
        name: s(c"HotPink3"),
        color: 0xcd6090,
    },
    ColorName {
        name: s(c"HotPink4"),
        color: 0x8b3a62,
    },
    ColorName {
        name: s(c"IndianRed"),
        color: 0xcd5c5c,
    },
    ColorName {
        name: s(c"IndianRed1"),
        color: 0xff6a6a,
    },
    ColorName {
        name: s(c"IndianRed2"),
        color: 0xee6363,
    },
    ColorName {
        name: s(c"IndianRed3"),
        color: 0xcd5555,
    },
    ColorName {
        name: s(c"IndianRed4"),
        color: 0x8b3a3a,
    },
    ColorName {
        name: s(c"Indigo"),
        color: 0x4b0082,
    },
    ColorName {
        name: s(c"Ivory"),
        color: 0xfffff0,
    },
    ColorName {
        name: s(c"Ivory1"),
        color: 0xfffff0,
    },
    ColorName {
        name: s(c"Ivory2"),
        color: 0xeeeee0,
    },
    ColorName {
        name: s(c"Ivory3"),
        color: 0xcdcdc1,
    },
    ColorName {
        name: s(c"Ivory4"),
        color: 0x8b8b83,
    },
    ColorName {
        name: s(c"Khaki"),
        color: 0xf0e68c,
    },
    ColorName {
        name: s(c"Khaki1"),
        color: 0xfff68f,
    },
    ColorName {
        name: s(c"Khaki2"),
        color: 0xeee685,
    },
    ColorName {
        name: s(c"Khaki3"),
        color: 0xcdc673,
    },
    ColorName {
        name: s(c"Khaki4"),
        color: 0x8b864e,
    },
    ColorName {
        name: s(c"Lavender"),
        color: 0xe6e6fa,
    },
    ColorName {
        name: s(c"LavenderBlush"),
        color: 0xfff0f5,
    },
    ColorName {
        name: s(c"LavenderBlush1"),
        color: 0xfff0f5,
    },
    ColorName {
        name: s(c"LavenderBlush2"),
        color: 0xeee0e5,
    },
    ColorName {
        name: s(c"LavenderBlush3"),
        color: 0xcdc1c5,
    },
    ColorName {
        name: s(c"LavenderBlush4"),
        color: 0x8b8386,
    },
    ColorName {
        name: s(c"LawnGreen"),
        color: 0x7cfc00,
    },
    ColorName {
        name: s(c"LemonChiffon"),
        color: 0xfffacd,
    },
    ColorName {
        name: s(c"LemonChiffon1"),
        color: 0xfffacd,
    },
    ColorName {
        name: s(c"LemonChiffon2"),
        color: 0xeee9bf,
    },
    ColorName {
        name: s(c"LemonChiffon3"),
        color: 0xcdc9a5,
    },
    ColorName {
        name: s(c"LemonChiffon4"),
        color: 0x8b8970,
    },
    ColorName {
        name: s(c"LightBlue"),
        color: 0xadd8e6,
    },
    ColorName {
        name: s(c"LightBlue1"),
        color: 0xbfefff,
    },
    ColorName {
        name: s(c"LightBlue2"),
        color: 0xb2dfee,
    },
    ColorName {
        name: s(c"LightBlue3"),
        color: 0x9ac0cd,
    },
    ColorName {
        name: s(c"LightBlue4"),
        color: 0x68838b,
    },
    ColorName {
        name: s(c"LightCoral"),
        color: 0xf08080,
    },
    ColorName {
        name: s(c"LightCyan"),
        color: 0xe0ffff,
    },
    ColorName {
        name: s(c"LightCyan1"),
        color: 0xe0ffff,
    },
    ColorName {
        name: s(c"LightCyan2"),
        color: 0xd1eeee,
    },
    ColorName {
        name: s(c"LightCyan3"),
        color: 0xb4cdcd,
    },
    ColorName {
        name: s(c"LightCyan4"),
        color: 0x7a8b8b,
    },
    ColorName {
        name: s(c"LightGoldenrod"),
        color: 0xeedd82,
    },
    ColorName {
        name: s(c"LightGoldenrod1"),
        color: 0xffec8b,
    },
    ColorName {
        name: s(c"LightGoldenrod2"),
        color: 0xeedc82,
    },
    ColorName {
        name: s(c"LightGoldenrod3"),
        color: 0xcdbe70,
    },
    ColorName {
        name: s(c"LightGoldenrod4"),
        color: 0x8b814c,
    },
    ColorName {
        name: s(c"LightGoldenrodYellow"),
        color: 0xfafad2,
    },
    ColorName {
        name: s(c"LightGray"),
        color: 0xd3d3d3,
    },
    ColorName {
        name: s(c"LightGreen"),
        color: 0x90ee90,
    },
    ColorName {
        name: s(c"LightGrey"),
        color: 0xd3d3d3,
    },
    ColorName {
        name: s(c"LightMagenta"),
        color: 0xffbbff,
    },
    ColorName {
        name: s(c"LightPink"),
        color: 0xffb6c1,
    },
    ColorName {
        name: s(c"LightPink1"),
        color: 0xffaeb9,
    },
    ColorName {
        name: s(c"LightPink2"),
        color: 0xeea2ad,
    },
    ColorName {
        name: s(c"LightPink3"),
        color: 0xcd8c95,
    },
    ColorName {
        name: s(c"LightPink4"),
        color: 0x8b5f65,
    },
    ColorName {
        name: s(c"LightRed"),
        color: 0xffbbbb,
    },
    ColorName {
        name: s(c"LightSalmon"),
        color: 0xffa07a,
    },
    ColorName {
        name: s(c"LightSalmon1"),
        color: 0xffa07a,
    },
    ColorName {
        name: s(c"LightSalmon2"),
        color: 0xee9572,
    },
    ColorName {
        name: s(c"LightSalmon3"),
        color: 0xcd8162,
    },
    ColorName {
        name: s(c"LightSalmon4"),
        color: 0x8b5742,
    },
    ColorName {
        name: s(c"LightSeaGreen"),
        color: 0x20b2aa,
    },
    ColorName {
        name: s(c"LightSkyBlue"),
        color: 0x87cefa,
    },
    ColorName {
        name: s(c"LightSkyBlue1"),
        color: 0xb0e2ff,
    },
    ColorName {
        name: s(c"LightSkyBlue2"),
        color: 0xa4d3ee,
    },
    ColorName {
        name: s(c"LightSkyBlue3"),
        color: 0x8db6cd,
    },
    ColorName {
        name: s(c"LightSkyBlue4"),
        color: 0x607b8b,
    },
    ColorName {
        name: s(c"LightSlateBlue"),
        color: 0x8470ff,
    },
    ColorName {
        name: s(c"LightSlateGray"),
        color: 0x778899,
    },
    ColorName {
        name: s(c"LightSlateGrey"),
        color: 0x778899,
    },
    ColorName {
        name: s(c"LightSteelBlue"),
        color: 0xb0c4de,
    },
    ColorName {
        name: s(c"LightSteelBlue1"),
        color: 0xcae1ff,
    },
    ColorName {
        name: s(c"LightSteelBlue2"),
        color: 0xbcd2ee,
    },
    ColorName {
        name: s(c"LightSteelBlue3"),
        color: 0xa2b5cd,
    },
    ColorName {
        name: s(c"LightSteelBlue4"),
        color: 0x6e7b8b,
    },
    ColorName {
        name: s(c"LightYellow"),
        color: 0xffffe0,
    },
    ColorName {
        name: s(c"LightYellow1"),
        color: 0xffffe0,
    },
    ColorName {
        name: s(c"LightYellow2"),
        color: 0xeeeed1,
    },
    ColorName {
        name: s(c"LightYellow3"),
        color: 0xcdcdb4,
    },
    ColorName {
        name: s(c"LightYellow4"),
        color: 0x8b8b7a,
    },
    ColorName {
        name: s(c"Lime"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"LimeGreen"),
        color: 0x32cd32,
    },
    ColorName {
        name: s(c"Linen"),
        color: 0xfaf0e6,
    },
    ColorName {
        name: s(c"Magenta"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Magenta1"),
        color: 0xff00ff,
    },
    ColorName {
        name: s(c"Magenta2"),
        color: 0xee00ee,
    },
    ColorName {
        name: s(c"Magenta3"),
        color: 0xcd00cd,
    },
    ColorName {
        name: s(c"Magenta4"),
        color: 0x8b008b,
    },
    ColorName {
        name: s(c"Maroon"),
        color: 0x800000,
    },
    ColorName {
        name: s(c"Maroon1"),
        color: 0xff34b3,
    },
    ColorName {
        name: s(c"Maroon2"),
        color: 0xee30a7,
    },
    ColorName {
        name: s(c"Maroon3"),
        color: 0xcd2990,
    },
    ColorName {
        name: s(c"Maroon4"),
        color: 0x8b1c62,
    },
    ColorName {
        name: s(c"MediumAquamarine"),
        color: 0x66cdaa,
    },
    ColorName {
        name: s(c"MediumBlue"),
        color: 0x0000cd,
    },
    ColorName {
        name: s(c"MediumOrchid"),
        color: 0xba55d3,
    },
    ColorName {
        name: s(c"MediumOrchid1"),
        color: 0xe066ff,
    },
    ColorName {
        name: s(c"MediumOrchid2"),
        color: 0xd15fee,
    },
    ColorName {
        name: s(c"MediumOrchid3"),
        color: 0xb452cd,
    },
    ColorName {
        name: s(c"MediumOrchid4"),
        color: 0x7a378b,
    },
    ColorName {
        name: s(c"MediumPurple"),
        color: 0x9370db,
    },
    ColorName {
        name: s(c"MediumPurple1"),
        color: 0xab82ff,
    },
    ColorName {
        name: s(c"MediumPurple2"),
        color: 0x9f79ee,
    },
    ColorName {
        name: s(c"MediumPurple3"),
        color: 0x8968cd,
    },
    ColorName {
        name: s(c"MediumPurple4"),
        color: 0x5d478b,
    },
    ColorName {
        name: s(c"MediumSeaGreen"),
        color: 0x3cb371,
    },
    ColorName {
        name: s(c"MediumSlateBlue"),
        color: 0x7b68ee,
    },
    ColorName {
        name: s(c"MediumSpringGreen"),
        color: 0x00fa9a,
    },
    ColorName {
        name: s(c"MediumTurquoise"),
        color: 0x48d1cc,
    },
    ColorName {
        name: s(c"MediumVioletRed"),
        color: 0xc71585,
    },
    ColorName {
        name: s(c"MidnightBlue"),
        color: 0x191970,
    },
    ColorName {
        name: s(c"MintCream"),
        color: 0xf5fffa,
    },
    ColorName {
        name: s(c"MistyRose"),
        color: 0xffe4e1,
    },
    ColorName {
        name: s(c"MistyRose1"),
        color: 0xffe4e1,
    },
    ColorName {
        name: s(c"MistyRose2"),
        color: 0xeed5d2,
    },
    ColorName {
        name: s(c"MistyRose3"),
        color: 0xcdb7b5,
    },
    ColorName {
        name: s(c"MistyRose4"),
        color: 0x8b7d7b,
    },
    ColorName {
        name: s(c"Moccasin"),
        color: 0xffe4b5,
    },
    ColorName {
        name: s(c"NavajoWhite"),
        color: 0xffdead,
    },
    ColorName {
        name: s(c"NavajoWhite1"),
        color: 0xffdead,
    },
    ColorName {
        name: s(c"NavajoWhite2"),
        color: 0xeecfa1,
    },
    ColorName {
        name: s(c"NavajoWhite3"),
        color: 0xcdb38b,
    },
    ColorName {
        name: s(c"NavajoWhite4"),
        color: 0x8b795e,
    },
    ColorName {
        name: s(c"Navy"),
        color: 0x000080,
    },
    ColorName {
        name: s(c"NavyBlue"),
        color: 0x000080,
    },
    ColorName {
        name: s(c"NvimDarkBlue"),
        color: 0x004c73,
    },
    ColorName {
        name: s(c"NvimDarkCyan"),
        color: 0x007373,
    },
    ColorName {
        name: s(c"NvimDarkGray1"),
        color: 0x07080d,
    },
    ColorName {
        name: s(c"NvimDarkGray2"),
        color: 0x14161b,
    },
    ColorName {
        name: s(c"NvimDarkGray3"),
        color: 0x2c2e33,
    },
    ColorName {
        name: s(c"NvimDarkGray4"),
        color: 0x4f5258,
    },
    ColorName {
        name: s(c"NvimDarkGreen"),
        color: 0x005523,
    },
    ColorName {
        name: s(c"NvimDarkGrey1"),
        color: 0x07080d,
    },
    ColorName {
        name: s(c"NvimDarkGrey2"),
        color: 0x14161b,
    },
    ColorName {
        name: s(c"NvimDarkGrey3"),
        color: 0x2c2e33,
    },
    ColorName {
        name: s(c"NvimDarkGrey4"),
        color: 0x4f5258,
    },
    ColorName {
        name: s(c"NvimDarkMagenta"),
        color: 0x470045,
    },
    ColorName {
        name: s(c"NvimDarkRed"),
        color: 0x590008,
    },
    ColorName {
        name: s(c"NvimDarkYellow"),
        color: 0x6b5300,
    },
    ColorName {
        name: s(c"NvimLightBlue"),
        color: 0xa6dbff,
    },
    ColorName {
        name: s(c"NvimLightCyan"),
        color: 0x8cf8f7,
    },
    ColorName {
        name: s(c"NvimLightGray1"),
        color: 0xeef1f8,
    },
    ColorName {
        name: s(c"NvimLightGray2"),
        color: 0xe0e2ea,
    },
    ColorName {
        name: s(c"NvimLightGray3"),
        color: 0xc4c6cd,
    },
    ColorName {
        name: s(c"NvimLightGray4"),
        color: 0x9b9ea4,
    },
    ColorName {
        name: s(c"NvimLightGreen"),
        color: 0xb3f6c0,
    },
    ColorName {
        name: s(c"NvimLightGrey1"),
        color: 0xeef1f8,
    },
    ColorName {
        name: s(c"NvimLightGrey2"),
        color: 0xe0e2ea,
    },
    ColorName {
        name: s(c"NvimLightGrey3"),
        color: 0xc4c6cd,
    },
    ColorName {
        name: s(c"NvimLightGrey4"),
        color: 0x9b9ea4,
    },
    ColorName {
        name: s(c"NvimLightMagenta"),
        color: 0xffcaff,
    },
    ColorName {
        name: s(c"NvimLightRed"),
        color: 0xffc0b9,
    },
    ColorName {
        name: s(c"NvimLightYellow"),
        color: 0xfce094,
    },
    ColorName {
        name: s(c"OldLace"),
        color: 0xfdf5e6,
    },
    ColorName {
        name: s(c"Olive"),
        color: 0x808000,
    },
    ColorName {
        name: s(c"OliveDrab"),
        color: 0x6b8e23,
    },
    ColorName {
        name: s(c"OliveDrab1"),
        color: 0xc0ff3e,
    },
    ColorName {
        name: s(c"OliveDrab2"),
        color: 0xb3ee3a,
    },
    ColorName {
        name: s(c"OliveDrab3"),
        color: 0x9acd32,
    },
    ColorName {
        name: s(c"OliveDrab4"),
        color: 0x698b22,
    },
    ColorName {
        name: s(c"Orange"),
        color: 0xffa500,
    },
    ColorName {
        name: s(c"Orange1"),
        color: 0xffa500,
    },
    ColorName {
        name: s(c"Orange2"),
        color: 0xee9a00,
    },
    ColorName {
        name: s(c"Orange3"),
        color: 0xcd8500,
    },
    ColorName {
        name: s(c"Orange4"),
        color: 0x8b5a00,
    },
    ColorName {
        name: s(c"OrangeRed"),
        color: 0xff4500,
    },
    ColorName {
        name: s(c"OrangeRed1"),
        color: 0xff4500,
    },
    ColorName {
        name: s(c"OrangeRed2"),
        color: 0xee4000,
    },
    ColorName {
        name: s(c"OrangeRed3"),
        color: 0xcd3700,
    },
    ColorName {
        name: s(c"OrangeRed4"),
        color: 0x8b2500,
    },
    ColorName {
        name: s(c"Orchid"),
        color: 0xda70d6,
    },
    ColorName {
        name: s(c"Orchid1"),
        color: 0xff83fa,
    },
    ColorName {
        name: s(c"Orchid2"),
        color: 0xee7ae9,
    },
    ColorName {
        name: s(c"Orchid3"),
        color: 0xcd69c9,
    },
    ColorName {
        name: s(c"Orchid4"),
        color: 0x8b4789,
    },
    ColorName {
        name: s(c"PaleGoldenrod"),
        color: 0xeee8aa,
    },
    ColorName {
        name: s(c"PaleGreen"),
        color: 0x98fb98,
    },
    ColorName {
        name: s(c"PaleGreen1"),
        color: 0x9aff9a,
    },
    ColorName {
        name: s(c"PaleGreen2"),
        color: 0x90ee90,
    },
    ColorName {
        name: s(c"PaleGreen3"),
        color: 0x7ccd7c,
    },
    ColorName {
        name: s(c"PaleGreen4"),
        color: 0x548b54,
    },
    ColorName {
        name: s(c"PaleTurquoise"),
        color: 0xafeeee,
    },
    ColorName {
        name: s(c"PaleTurquoise1"),
        color: 0xbbffff,
    },
    ColorName {
        name: s(c"PaleTurquoise2"),
        color: 0xaeeeee,
    },
    ColorName {
        name: s(c"PaleTurquoise3"),
        color: 0x96cdcd,
    },
    ColorName {
        name: s(c"PaleTurquoise4"),
        color: 0x668b8b,
    },
    ColorName {
        name: s(c"PaleVioletRed"),
        color: 0xdb7093,
    },
    ColorName {
        name: s(c"PaleVioletRed1"),
        color: 0xff82ab,
    },
    ColorName {
        name: s(c"PaleVioletRed2"),
        color: 0xee799f,
    },
    ColorName {
        name: s(c"PaleVioletRed3"),
        color: 0xcd6889,
    },
    ColorName {
        name: s(c"PaleVioletRed4"),
        color: 0x8b475d,
    },
    ColorName {
        name: s(c"PapayaWhip"),
        color: 0xffefd5,
    },
    ColorName {
        name: s(c"PeachPuff"),
        color: 0xffdab9,
    },
    ColorName {
        name: s(c"PeachPuff1"),
        color: 0xffdab9,
    },
    ColorName {
        name: s(c"PeachPuff2"),
        color: 0xeecbad,
    },
    ColorName {
        name: s(c"PeachPuff3"),
        color: 0xcdaf95,
    },
    ColorName {
        name: s(c"PeachPuff4"),
        color: 0x8b7765,
    },
    ColorName {
        name: s(c"Peru"),
        color: 0xcd853f,
    },
    ColorName {
        name: s(c"Pink"),
        color: 0xffc0cb,
    },
    ColorName {
        name: s(c"Pink1"),
        color: 0xffb5c5,
    },
    ColorName {
        name: s(c"Pink2"),
        color: 0xeea9b8,
    },
    ColorName {
        name: s(c"Pink3"),
        color: 0xcd919e,
    },
    ColorName {
        name: s(c"Pink4"),
        color: 0x8b636c,
    },
    ColorName {
        name: s(c"Plum"),
        color: 0xdda0dd,
    },
    ColorName {
        name: s(c"Plum1"),
        color: 0xffbbff,
    },
    ColorName {
        name: s(c"Plum2"),
        color: 0xeeaeee,
    },
    ColorName {
        name: s(c"Plum3"),
        color: 0xcd96cd,
    },
    ColorName {
        name: s(c"Plum4"),
        color: 0x8b668b,
    },
    ColorName {
        name: s(c"PowderBlue"),
        color: 0xb0e0e6,
    },
    ColorName {
        name: s(c"Purple"),
        color: 0x800080,
    },
    ColorName {
        name: s(c"Purple1"),
        color: 0x9b30ff,
    },
    ColorName {
        name: s(c"Purple2"),
        color: 0x912cee,
    },
    ColorName {
        name: s(c"Purple3"),
        color: 0x7d26cd,
    },
    ColorName {
        name: s(c"Purple4"),
        color: 0x551a8b,
    },
    ColorName {
        name: s(c"RebeccaPurple"),
        color: 0x663399,
    },
    ColorName {
        name: s(c"Red"),
        color: 0xff0000,
    },
    ColorName {
        name: s(c"Red1"),
        color: 0xff0000,
    },
    ColorName {
        name: s(c"Red2"),
        color: 0xee0000,
    },
    ColorName {
        name: s(c"Red3"),
        color: 0xcd0000,
    },
    ColorName {
        name: s(c"Red4"),
        color: 0x8b0000,
    },
    ColorName {
        name: s(c"RosyBrown"),
        color: 0xbc8f8f,
    },
    ColorName {
        name: s(c"RosyBrown1"),
        color: 0xffc1c1,
    },
    ColorName {
        name: s(c"RosyBrown2"),
        color: 0xeeb4b4,
    },
    ColorName {
        name: s(c"RosyBrown3"),
        color: 0xcd9b9b,
    },
    ColorName {
        name: s(c"RosyBrown4"),
        color: 0x8b6969,
    },
    ColorName {
        name: s(c"RoyalBlue"),
        color: 0x4169e1,
    },
    ColorName {
        name: s(c"RoyalBlue1"),
        color: 0x4876ff,
    },
    ColorName {
        name: s(c"RoyalBlue2"),
        color: 0x436eee,
    },
    ColorName {
        name: s(c"RoyalBlue3"),
        color: 0x3a5fcd,
    },
    ColorName {
        name: s(c"RoyalBlue4"),
        color: 0x27408b,
    },
    ColorName {
        name: s(c"SaddleBrown"),
        color: 0x8b4513,
    },
    ColorName {
        name: s(c"Salmon"),
        color: 0xfa8072,
    },
    ColorName {
        name: s(c"Salmon1"),
        color: 0xff8c69,
    },
    ColorName {
        name: s(c"Salmon2"),
        color: 0xee8262,
    },
    ColorName {
        name: s(c"Salmon3"),
        color: 0xcd7054,
    },
    ColorName {
        name: s(c"Salmon4"),
        color: 0x8b4c39,
    },
    ColorName {
        name: s(c"SandyBrown"),
        color: 0xf4a460,
    },
    ColorName {
        name: s(c"SeaGreen"),
        color: 0x2e8b57,
    },
    ColorName {
        name: s(c"SeaGreen1"),
        color: 0x54ff9f,
    },
    ColorName {
        name: s(c"SeaGreen2"),
        color: 0x4eee94,
    },
    ColorName {
        name: s(c"SeaGreen3"),
        color: 0x43cd80,
    },
    ColorName {
        name: s(c"SeaGreen4"),
        color: 0x2e8b57,
    },
    ColorName {
        name: s(c"SeaShell"),
        color: 0xfff5ee,
    },
    ColorName {
        name: s(c"Seashell1"),
        color: 0xfff5ee,
    },
    ColorName {
        name: s(c"Seashell2"),
        color: 0xeee5de,
    },
    ColorName {
        name: s(c"Seashell3"),
        color: 0xcdc5bf,
    },
    ColorName {
        name: s(c"Seashell4"),
        color: 0x8b8682,
    },
    ColorName {
        name: s(c"Sienna"),
        color: 0xa0522d,
    },
    ColorName {
        name: s(c"Sienna1"),
        color: 0xff8247,
    },
    ColorName {
        name: s(c"Sienna2"),
        color: 0xee7942,
    },
    ColorName {
        name: s(c"Sienna3"),
        color: 0xcd6839,
    },
    ColorName {
        name: s(c"Sienna4"),
        color: 0x8b4726,
    },
    ColorName {
        name: s(c"Silver"),
        color: 0xc0c0c0,
    },
    ColorName {
        name: s(c"SkyBlue"),
        color: 0x87ceeb,
    },
    ColorName {
        name: s(c"SkyBlue1"),
        color: 0x87ceff,
    },
    ColorName {
        name: s(c"SkyBlue2"),
        color: 0x7ec0ee,
    },
    ColorName {
        name: s(c"SkyBlue3"),
        color: 0x6ca6cd,
    },
    ColorName {
        name: s(c"SkyBlue4"),
        color: 0x4a708b,
    },
    ColorName {
        name: s(c"SlateBlue"),
        color: 0x6a5acd,
    },
    ColorName {
        name: s(c"SlateBlue1"),
        color: 0x836fff,
    },
    ColorName {
        name: s(c"SlateBlue2"),
        color: 0x7a67ee,
    },
    ColorName {
        name: s(c"SlateBlue3"),
        color: 0x6959cd,
    },
    ColorName {
        name: s(c"SlateBlue4"),
        color: 0x473c8b,
    },
    ColorName {
        name: s(c"SlateGray"),
        color: 0x708090,
    },
    ColorName {
        name: s(c"SlateGray1"),
        color: 0xc6e2ff,
    },
    ColorName {
        name: s(c"SlateGray2"),
        color: 0xb9d3ee,
    },
    ColorName {
        name: s(c"SlateGray3"),
        color: 0x9fb6cd,
    },
    ColorName {
        name: s(c"SlateGray4"),
        color: 0x6c7b8b,
    },
    ColorName {
        name: s(c"SlateGrey"),
        color: 0x708090,
    },
    ColorName {
        name: s(c"Snow"),
        color: 0xfffafa,
    },
    ColorName {
        name: s(c"Snow1"),
        color: 0xfffafa,
    },
    ColorName {
        name: s(c"Snow2"),
        color: 0xeee9e9,
    },
    ColorName {
        name: s(c"Snow3"),
        color: 0xcdc9c9,
    },
    ColorName {
        name: s(c"Snow4"),
        color: 0x8b8989,
    },
    ColorName {
        name: s(c"SpringGreen"),
        color: 0x00ff7f,
    },
    ColorName {
        name: s(c"SpringGreen1"),
        color: 0x00ff7f,
    },
    ColorName {
        name: s(c"SpringGreen2"),
        color: 0x00ee76,
    },
    ColorName {
        name: s(c"SpringGreen3"),
        color: 0x00cd66,
    },
    ColorName {
        name: s(c"SpringGreen4"),
        color: 0x008b45,
    },
    ColorName {
        name: s(c"SteelBlue"),
        color: 0x4682b4,
    },
    ColorName {
        name: s(c"SteelBlue1"),
        color: 0x63b8ff,
    },
    ColorName {
        name: s(c"SteelBlue2"),
        color: 0x5cacee,
    },
    ColorName {
        name: s(c"SteelBlue3"),
        color: 0x4f94cd,
    },
    ColorName {
        name: s(c"SteelBlue4"),
        color: 0x36648b,
    },
    ColorName {
        name: s(c"Tan"),
        color: 0xd2b48c,
    },
    ColorName {
        name: s(c"Tan1"),
        color: 0xffa54f,
    },
    ColorName {
        name: s(c"Tan2"),
        color: 0xee9a49,
    },
    ColorName {
        name: s(c"Tan3"),
        color: 0xcd853f,
    },
    ColorName {
        name: s(c"Tan4"),
        color: 0x8b5a2b,
    },
    ColorName {
        name: s(c"Teal"),
        color: 0x008080,
    },
    ColorName {
        name: s(c"Thistle"),
        color: 0xd8bfd8,
    },
    ColorName {
        name: s(c"Thistle1"),
        color: 0xffe1ff,
    },
    ColorName {
        name: s(c"Thistle2"),
        color: 0xeed2ee,
    },
    ColorName {
        name: s(c"Thistle3"),
        color: 0xcdb5cd,
    },
    ColorName {
        name: s(c"Thistle4"),
        color: 0x8b7b8b,
    },
    ColorName {
        name: s(c"Tomato"),
        color: 0xff6347,
    },
    ColorName {
        name: s(c"Tomato1"),
        color: 0xff6347,
    },
    ColorName {
        name: s(c"Tomato2"),
        color: 0xee5c42,
    },
    ColorName {
        name: s(c"Tomato3"),
        color: 0xcd4f39,
    },
    ColorName {
        name: s(c"Tomato4"),
        color: 0x8b3626,
    },
    ColorName {
        name: s(c"Turquoise"),
        color: 0x40e0d0,
    },
    ColorName {
        name: s(c"Turquoise1"),
        color: 0x00f5ff,
    },
    ColorName {
        name: s(c"Turquoise2"),
        color: 0x00e5ee,
    },
    ColorName {
        name: s(c"Turquoise3"),
        color: 0x00c5cd,
    },
    ColorName {
        name: s(c"Turquoise4"),
        color: 0x00868b,
    },
    ColorName {
        name: s(c"Violet"),
        color: 0xee82ee,
    },
    ColorName {
        name: s(c"VioletRed"),
        color: 0xd02090,
    },
    ColorName {
        name: s(c"VioletRed1"),
        color: 0xff3e96,
    },
    ColorName {
        name: s(c"VioletRed2"),
        color: 0xee3a8c,
    },
    ColorName {
        name: s(c"VioletRed3"),
        color: 0xcd3278,
    },
    ColorName {
        name: s(c"VioletRed4"),
        color: 0x8b2252,
    },
    ColorName {
        name: s(c"WebGray"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"WebGreen"),
        color: 0x008000,
    },
    ColorName {
        name: s(c"WebGrey"),
        color: 0x808080,
    },
    ColorName {
        name: s(c"WebMaroon"),
        color: 0x800000,
    },
    ColorName {
        name: s(c"WebPurple"),
        color: 0x800080,
    },
    ColorName {
        name: s(c"Wheat"),
        color: 0xf5deb3,
    },
    ColorName {
        name: s(c"Wheat1"),
        color: 0xffe7ba,
    },
    ColorName {
        name: s(c"Wheat2"),
        color: 0xeed8ae,
    },
    ColorName {
        name: s(c"Wheat3"),
        color: 0xcdba96,
    },
    ColorName {
        name: s(c"Wheat4"),
        color: 0x8b7e66,
    },
    ColorName {
        name: s(c"White"),
        color: 0xffffff,
    },
    ColorName {
        name: s(c"WhiteSmoke"),
        color: 0xf5f5f5,
    },
    ColorName {
        name: s(c"X11Gray"),
        color: 0xbebebe,
    },
    ColorName {
        name: s(c"X11Green"),
        color: 0x00ff00,
    },
    ColorName {
        name: s(c"X11Grey"),
        color: 0xbebebe,
    },
    ColorName {
        name: s(c"X11Maroon"),
        color: 0xb03060,
    },
    ColorName {
        name: s(c"X11Purple"),
        color: 0xa020f0,
    },
    ColorName {
        name: s(c"Yellow"),
        color: 0xffff00,
    },
    ColorName {
        name: s(c"Yellow1"),
        color: 0xffff00,
    },
    ColorName {
        name: s(c"Yellow2"),
        color: 0xeeee00,
    },
    ColorName {
        name: s(c"Yellow3"),
        color: 0xcdcd00,
    },
    ColorName {
        name: s(c"Yellow4"),
        color: 0x8b8b00,
    },
    ColorName {
        name: s(c"YellowGreen"),
        color: 0x9acd32,
    },
    ColorName {
        name: ptr::null(),
        color: 0,
    },
];

// File-scope statics previously owned by `highlight_group.c`.

static mut highlight_ga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 0,
    data: ptr::null_mut(),
};

static mut reovim_highlight_color_scratch: [u8; 20] = [0; 20];
static mut reovim_highlight_had_both: bool = false;
static mut reovim_highlight_loading_colors: bool = false;

static hl_name_table: [SyncConstPtr; 18] = [
    SyncConstPtr(s(c"bold")),
    SyncConstPtr(s(c"standout")),
    SyncConstPtr(s(c"underline")),
    SyncConstPtr(s(c"undercurl")),
    SyncConstPtr(s(c"underdouble")),
    SyncConstPtr(s(c"underdotted")),
    SyncConstPtr(s(c"underdashed")),
    SyncConstPtr(s(c"italic")),
    SyncConstPtr(s(c"reverse")),
    SyncConstPtr(s(c"inverse")),
    SyncConstPtr(s(c"strikethrough")),
    SyncConstPtr(s(c"altfont")),
    SyncConstPtr(s(c"dim")),
    SyncConstPtr(s(c"blink")),
    SyncConstPtr(s(c"conceal")),
    SyncConstPtr(s(c"overline")),
    SyncConstPtr(s(c"nocombine")),
    SyncConstPtr(s(c"NONE")),
];

static hl_attr_table: [i32; 18] = [
    HL_BOLD,
    HL_STANDOUT,
    HL_UNDERLINE,
    HL_UNDERCURL,
    HL_UNDERDOUBLE,
    HL_UNDERDOTTED,
    HL_UNDERDASHED,
    HL_ITALIC,
    HL_INVERSE,
    HL_INVERSE,
    HL_STRIKETHROUGH,
    HL_ALTFONT,
    HL_DIM,
    HL_BLINK,
    HL_CONCEALED,
    HL_OVERLINE,
    HL_NOCOMBINE,
    0,
];

static color_names: [SyncConstPtr; 28] = [
    SyncConstPtr(s(c"Black")),
    SyncConstPtr(s(c"DarkBlue")),
    SyncConstPtr(s(c"DarkGreen")),
    SyncConstPtr(s(c"DarkCyan")),
    SyncConstPtr(s(c"DarkRed")),
    SyncConstPtr(s(c"DarkMagenta")),
    SyncConstPtr(s(c"Brown")),
    SyncConstPtr(s(c"DarkYellow")),
    SyncConstPtr(s(c"Gray")),
    SyncConstPtr(s(c"Grey")),
    SyncConstPtr(s(c"LightGray")),
    SyncConstPtr(s(c"LightGrey")),
    SyncConstPtr(s(c"DarkGray")),
    SyncConstPtr(s(c"DarkGrey")),
    SyncConstPtr(s(c"Blue")),
    SyncConstPtr(s(c"LightBlue")),
    SyncConstPtr(s(c"Green")),
    SyncConstPtr(s(c"LightGreen")),
    SyncConstPtr(s(c"Cyan")),
    SyncConstPtr(s(c"LightCyan")),
    SyncConstPtr(s(c"Red")),
    SyncConstPtr(s(c"LightRed")),
    SyncConstPtr(s(c"Magenta")),
    SyncConstPtr(s(c"LightMagenta")),
    SyncConstPtr(s(c"Yellow")),
    SyncConstPtr(s(c"LightYellow")),
    SyncConstPtr(s(c"White")),
    SyncConstPtr(s(c"NONE")),
];

static color_numbers_16: [i32; 28] = [
    0, 1, 2, 3, 4, 5, 6, 6, 7, 7, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, -1,
];

static color_numbers_88: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 32, 72, 84, 84, 7, 7, 82, 82, 12, 43, 10, 61, 14, 63, 9, 74, 13, 75, 11, 78,
    15, -1,
];

static color_numbers_256: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 130, 3, 248, 248, 7, 7, 242, 242, 12, 81, 10, 121, 14, 159, 9, 224, 13, 225,
    11, 229, 15, -1,
];

static color_numbers_8: [i32; 28] = [
    0, 4, 2, 6, 1, 5, 3, 3, 7, 7, 7, 7, 8, 8, 12, 12, 10, 10, 14, 14, 9, 9, 13, 13, 11, 11, 15, -1,
];

static highlight_init_both: [SyncConstPtr; 175] = [
    SyncConstPtr(s(c"Cursor            guifg=bg      guibg=fg")),
    SyncConstPtr(s(c"CursorLineNr      gui=bold      cterm=bold")),
    SyncConstPtr(s(c"PmenuMatch        gui=bold      cterm=bold")),
    SyncConstPtr(s(c"PmenuMatchSel     gui=bold      cterm=bold")),
    SyncConstPtr(s(c"PmenuSel          gui=reverse   cterm=reverse,underline blend=0")),
    SyncConstPtr(s(c"RedrawDebugNormal gui=reverse   cterm=reverse")),
    SyncConstPtr(s(c"TabLineSel        gui=bold      cterm=NONE")),
    SyncConstPtr(s(c"TermCursor        gui=reverse   cterm=reverse")),
    SyncConstPtr(s(c"Underlined        gui=underline cterm=underline")),
    SyncConstPtr(s(c"lCursor           guifg=bg      guibg=fg")),
    SyncConstPtr(s(c"default link CursorIM         Cursor")),
    SyncConstPtr(s(c"default link CursorLineFold   FoldColumn")),
    SyncConstPtr(s(c"default link CursorLineSign   SignColumn")),
    SyncConstPtr(s(c"default link DiffTextAdd      DiffText")),
    SyncConstPtr(s(c"default link EndOfBuffer      NonText")),
    SyncConstPtr(s(c"default link FloatBorder      NormalFloat")),
    SyncConstPtr(s(c"default link FloatFooter      FloatTitle")),
    SyncConstPtr(s(c"default link FloatTitle       Title")),
    SyncConstPtr(s(c"default link FoldColumn       SignColumn")),
    SyncConstPtr(s(c"default link IncSearch        CurSearch")),
    SyncConstPtr(s(c"default link LineNrAbove      LineNr")),
    SyncConstPtr(s(c"default link LineNrBelow      LineNr")),
    SyncConstPtr(s(c"default link MsgSeparator     StatusLine")),
    SyncConstPtr(s(c"default link MsgArea          NONE")),
    SyncConstPtr(s(c"default link NormalNC         NONE")),
    SyncConstPtr(s(c"default link PmenuExtra       Pmenu")),
    SyncConstPtr(s(c"default link PmenuExtraSel    PmenuSel")),
    SyncConstPtr(s(c"default link PmenuKind        Pmenu")),
    SyncConstPtr(s(c"default link PmenuKindSel     PmenuSel")),
    SyncConstPtr(s(c"default link PmenuSbar        Pmenu")),
    SyncConstPtr(s(c"default link PmenuBorder        Pmenu")),
    SyncConstPtr(s(c"default link PmenuShadow        FloatShadow")),
    SyncConstPtr(s(c"default link PmenuShadowThrough FloatShadowThrough")),
    SyncConstPtr(s(c"default link PreInsert        Added")),
    SyncConstPtr(s(c"default link ComplMatchIns    NONE")),
    SyncConstPtr(s(c"default link ComplHint        NonText")),
    SyncConstPtr(s(c"default link ComplHintMore    MoreMsg")),
    SyncConstPtr(s(c"default link Substitute       Search")),
    SyncConstPtr(s(c"default link StatusLineTerm   StatusLine")),
    SyncConstPtr(s(c"default link StatusLineTermNC StatusLineNC")),
    SyncConstPtr(s(c"default link StderrMsg        ErrorMsg")),
    SyncConstPtr(s(c"default link StdoutMsg        NONE")),
    SyncConstPtr(s(c"default link TabLine          StatusLineNC")),
    SyncConstPtr(s(c"default link TabLineFill      TabLine")),
    SyncConstPtr(s(c"default link VertSplit        WinSeparator")),
    SyncConstPtr(s(c"default link VisualNOS        Visual")),
    SyncConstPtr(s(c"default link Whitespace       NonText")),
    SyncConstPtr(s(c"default link WildMenu         PmenuSel")),
    SyncConstPtr(s(c"default link WinSeparator     Normal")),
    SyncConstPtr(s(c"default link Character      Constant")),
    SyncConstPtr(s(c"default link Number         Constant")),
    SyncConstPtr(s(c"default link Boolean        Constant")),
    SyncConstPtr(s(c"default link Float          Number")),
    SyncConstPtr(s(c"default link Conditional    Statement")),
    SyncConstPtr(s(c"default link Repeat         Statement")),
    SyncConstPtr(s(c"default link Label          Statement")),
    SyncConstPtr(s(c"default link Keyword        Statement")),
    SyncConstPtr(s(c"default link Exception      Statement")),
    SyncConstPtr(s(c"default link Include        PreProc")),
    SyncConstPtr(s(c"default link Define         PreProc")),
    SyncConstPtr(s(c"default link Macro          PreProc")),
    SyncConstPtr(s(c"default link PreCondit      PreProc")),
    SyncConstPtr(s(c"default link StorageClass   Type")),
    SyncConstPtr(s(c"default link Structure      Type")),
    SyncConstPtr(s(c"default link Typedef        Type")),
    SyncConstPtr(s(c"default link Tag            Special")),
    SyncConstPtr(s(c"default link SpecialChar    Special")),
    SyncConstPtr(s(c"default link SpecialComment Special")),
    SyncConstPtr(s(c"default link Debug          Special")),
    SyncConstPtr(s(c"default link SpecialKey     Special")),
    SyncConstPtr(s(c"default link Ignore         Normal")),
    SyncConstPtr(s(c"default link LspCodeLens                 NonText")),
    SyncConstPtr(s(c"default link LspCodeLensSeparator        LspCodeLens")),
    SyncConstPtr(s(c"default link LspInlayHint                NonText")),
    SyncConstPtr(s(c"default link LspReferenceRead            LspReferenceText")),
    SyncConstPtr(s(c"default link LspReferenceText            Visual")),
    SyncConstPtr(s(c"default link LspReferenceWrite           LspReferenceText")),
    SyncConstPtr(s(c"default link LspReferenceTarget          LspReferenceText")),
    SyncConstPtr(s(c"default link LspSignatureActiveParameter Visual")),
    SyncConstPtr(s(c"default link SnippetTabstop              Visual")),
    SyncConstPtr(s(c"default link SnippetTabstopActive        SnippetTabstop")),
    SyncConstPtr(s(c"default link DiagnosticFloatingError    DiagnosticError")),
    SyncConstPtr(s(c"default link DiagnosticFloatingWarn     DiagnosticWarn")),
    SyncConstPtr(s(c"default link DiagnosticFloatingInfo     DiagnosticInfo")),
    SyncConstPtr(s(c"default link DiagnosticFloatingHint     DiagnosticHint")),
    SyncConstPtr(s(c"default link DiagnosticFloatingOk       DiagnosticOk")),
    SyncConstPtr(s(c"default link DiagnosticVirtualTextError DiagnosticError")),
    SyncConstPtr(s(c"default link DiagnosticVirtualTextWarn  DiagnosticWarn")),
    SyncConstPtr(s(c"default link DiagnosticVirtualTextInfo  DiagnosticInfo")),
    SyncConstPtr(s(c"default link DiagnosticVirtualTextHint  DiagnosticHint")),
    SyncConstPtr(s(c"default link DiagnosticVirtualTextOk    DiagnosticOk")),
    SyncConstPtr(s(c"default link DiagnosticVirtualLinesError DiagnosticError")),
    SyncConstPtr(s(c"default link DiagnosticVirtualLinesWarn  DiagnosticWarn")),
    SyncConstPtr(s(c"default link DiagnosticVirtualLinesInfo  DiagnosticInfo")),
    SyncConstPtr(s(c"default link DiagnosticVirtualLinesHint  DiagnosticHint")),
    SyncConstPtr(s(c"default link DiagnosticVirtualLinesOk    DiagnosticOk")),
    SyncConstPtr(s(c"default link DiagnosticSignError        DiagnosticError")),
    SyncConstPtr(s(c"default link DiagnosticSignWarn         DiagnosticWarn")),
    SyncConstPtr(s(c"default link DiagnosticSignInfo         DiagnosticInfo")),
    SyncConstPtr(s(c"default link DiagnosticSignHint         DiagnosticHint")),
    SyncConstPtr(s(c"default link DiagnosticSignOk           DiagnosticOk")),
    SyncConstPtr(s(c"default link DiagnosticUnnecessary      Comment")),
    SyncConstPtr(s(c"default link @variable.builtin           Special")),
    SyncConstPtr(s(c"default link @variable.parameter.builtin Special")),
    SyncConstPtr(s(c"default link @constant         Constant")),
    SyncConstPtr(s(c"default link @constant.builtin Special")),
    SyncConstPtr(s(c"default link @module         Structure")),
    SyncConstPtr(s(c"default link @module.builtin Special")),
    SyncConstPtr(s(c"default link @label          Label")),
    SyncConstPtr(s(c"default link @string             String")),
    SyncConstPtr(s(c"default link @string.regexp      @string.special")),
    SyncConstPtr(s(c"default link @string.escape      @string.special")),
    SyncConstPtr(s(c"default link @string.special     SpecialChar")),
    SyncConstPtr(s(c"default link @string.special.url Underlined")),
    SyncConstPtr(s(c"default link @character         Character")),
    SyncConstPtr(s(c"default link @character.special SpecialChar")),
    SyncConstPtr(s(c"default link @boolean      Boolean")),
    SyncConstPtr(s(c"default link @number       Number")),
    SyncConstPtr(s(c"default link @number.float Float")),
    SyncConstPtr(s(c"default link @type         Type")),
    SyncConstPtr(s(c"default link @type.builtin Special")),
    SyncConstPtr(s(c"default link @attribute         Macro")),
    SyncConstPtr(s(c"default link @attribute.builtin Special")),
    SyncConstPtr(s(c"default link @property          Identifier")),
    SyncConstPtr(s(c"default link @function         Function")),
    SyncConstPtr(s(c"default link @function.builtin Special")),
    SyncConstPtr(s(c"default link @constructor Special")),
    SyncConstPtr(s(c"default link @operator    Operator")),
    SyncConstPtr(s(c"default link @keyword Keyword")),
    SyncConstPtr(s(c"default link @punctuation         Delimiter")),
    SyncConstPtr(s(c"default link @punctuation.special Special")),
    SyncConstPtr(s(c"default link @comment Comment")),
    SyncConstPtr(s(c"default link @comment.error   DiagnosticError")),
    SyncConstPtr(s(c"default link @comment.warning DiagnosticWarn")),
    SyncConstPtr(s(c"default link @comment.note    DiagnosticInfo")),
    SyncConstPtr(s(c"default link @comment.todo    Todo")),
    SyncConstPtr(s(c"@markup.strong        gui=bold          cterm=bold")),
    SyncConstPtr(s(c"@markup.italic        gui=italic        cterm=italic")),
    SyncConstPtr(s(c"@markup.strikethrough gui=strikethrough cterm=strikethrough")),
    SyncConstPtr(s(c"@markup.underline     gui=underline     cterm=underline")),
    SyncConstPtr(s(c"default link @markup         Special")),
    SyncConstPtr(s(c"default link @markup.heading Title")),
    SyncConstPtr(s(c"default link @markup.link    Underlined")),
    SyncConstPtr(s(c"default link @diff.plus  Added")),
    SyncConstPtr(s(c"default link @diff.minus Removed")),
    SyncConstPtr(s(c"default link @diff.delta Changed")),
    SyncConstPtr(s(c"default link @tag         Tag")),
    SyncConstPtr(s(c"default link @tag.builtin Special")),
    SyncConstPtr(s(c"default @markup.heading.1.delimiter.vimdoc guibg=bg guifg=bg guisp=fg gui=underdouble,nocombine ctermbg=NONE ctermfg=NONE cterm=underdouble,nocombine")),
    SyncConstPtr(s(c"default @markup.heading.2.delimiter.vimdoc guibg=bg guifg=bg guisp=fg gui=underline,nocombine ctermbg=NONE ctermfg=NONE cterm=underline,nocombine")),
    SyncConstPtr(s(c"default link @lsp.type.class         @type")),
    SyncConstPtr(s(c"default link @lsp.type.comment       @comment")),
    SyncConstPtr(s(c"default link @lsp.type.decorator     @attribute")),
    SyncConstPtr(s(c"default link @lsp.type.enum          @type")),
    SyncConstPtr(s(c"default link @lsp.type.enumMember    @constant")),
    SyncConstPtr(s(c"default link @lsp.type.event         @type")),
    SyncConstPtr(s(c"default link @lsp.type.function      @function")),
    SyncConstPtr(s(c"default link @lsp.type.interface     @type")),
    SyncConstPtr(s(c"default link @lsp.type.keyword       @keyword")),
    SyncConstPtr(s(c"default link @lsp.type.macro         @constant.macro")),
    SyncConstPtr(s(c"default link @lsp.type.method        @function.method")),
    SyncConstPtr(s(c"default link @lsp.type.modifier      @type.qualifier")),
    SyncConstPtr(s(c"default link @lsp.type.namespace     @module")),
    SyncConstPtr(s(c"default link @lsp.type.number        @number")),
    SyncConstPtr(s(c"default link @lsp.type.operator      @operator")),
    SyncConstPtr(s(c"default link @lsp.type.parameter     @variable.parameter")),
    SyncConstPtr(s(c"default link @lsp.type.property      @property")),
    SyncConstPtr(s(c"default link @lsp.type.regexp        @string.regexp")),
    SyncConstPtr(s(c"default link @lsp.type.string        @string")),
    SyncConstPtr(s(c"default link @lsp.type.struct        @type")),
    SyncConstPtr(s(c"default link @lsp.type.type          @type")),
    SyncConstPtr(s(c"default link @lsp.type.typeParameter @type.definition")),
    SyncConstPtr(s(c"default link @lsp.type.variable      @variable")),
    SyncConstPtr(s(c"default link @lsp.mod.deprecated DiagnosticDeprecated")),
    SyncConstPtr(ptr::null()),
];

static highlight_init_light: [SyncConstPtr; 71] = [
    SyncConstPtr(s(c"Normal guifg=NvimDarkGrey2 guibg=NvimLightGrey2 ctermfg=NONE ctermbg=NONE")),
    SyncConstPtr(s(c"Added                guifg=NvimDarkGreen                                  ctermfg=2")),
    SyncConstPtr(s(c"Changed              guifg=NvimDarkCyan                                   ctermfg=6")),
    SyncConstPtr(s(c"ColorColumn                               guibg=NvimLightGrey4            cterm=reverse")),
    SyncConstPtr(s(c"Conceal              guifg=NvimLightGrey4")),
    SyncConstPtr(s(c"CurSearch            guifg=NvimLightGrey1 guibg=NvimDarkYellow            ctermfg=15 ctermbg=3")),
    SyncConstPtr(s(c"CursorColumn                              guibg=NvimLightGrey3")),
    SyncConstPtr(s(c"CursorLine                                guibg=NvimLightGrey3")),
    SyncConstPtr(s(c"DiffAdd              guifg=NvimDarkGrey1  guibg=NvimLightGreen            ctermfg=15 ctermbg=2")),
    SyncConstPtr(s(c"DiffChange           guifg=NvimDarkGrey1  guibg=NvimLightGrey4")),
    SyncConstPtr(s(c"DiffDelete           guifg=NvimDarkRed                          gui=bold  ctermfg=1 cterm=bold")),
    SyncConstPtr(s(c"DiffText             guifg=NvimDarkGrey1  guibg=NvimLightCyan             ctermfg=15 ctermbg=6")),
    SyncConstPtr(s(c"Directory            guifg=NvimDarkCyan                                   ctermfg=6")),
    SyncConstPtr(s(c"ErrorMsg             guifg=NvimDarkRed                                    ctermfg=1")),
    SyncConstPtr(s(c"FloatShadow                               guibg=NvimLightGrey4            ctermbg=0 blend=80")),
    SyncConstPtr(s(c"FloatShadowThrough                        guibg=NvimLightGrey4            ctermbg=0 blend=100")),
    SyncConstPtr(s(c"Folded               guifg=NvimDarkGrey4  guibg=NvimLightGrey1")),
    SyncConstPtr(s(c"LineNr               guifg=NvimLightGrey4")),
    SyncConstPtr(s(c"MatchParen                                guibg=NvimLightGrey4  gui=bold  cterm=bold,underline")),
    SyncConstPtr(s(c"ModeMsg              guifg=NvimDarkGreen                                  ctermfg=2")),
    SyncConstPtr(s(c"MoreMsg              guifg=NvimDarkCyan                                   ctermfg=6")),
    SyncConstPtr(s(c"NonText              guifg=NvimLightGrey4")),
    SyncConstPtr(s(c"NormalFloat                               guibg=NvimLightGrey1")),
    SyncConstPtr(s(c"OkMsg                guifg=NvimDarkGreen                                  ctermfg=2")),
    SyncConstPtr(s(c"Pmenu                                     guibg=NvimLightGrey3            cterm=reverse")),
    SyncConstPtr(s(c"PmenuThumb                                guibg=NvimLightGrey4")),
    SyncConstPtr(s(c"Question             guifg=NvimDarkCyan                                   ctermfg=6")),
    SyncConstPtr(s(c"QuickFixLine         guifg=NvimDarkCyan                                   ctermfg=6")),
    SyncConstPtr(s(c"RedrawDebugClear                          guibg=NvimLightYellow           ctermfg=15 ctermbg=3")),
    SyncConstPtr(s(c"RedrawDebugComposed                       guibg=NvimLightGreen            ctermfg=15 ctermbg=2")),
    SyncConstPtr(s(c"RedrawDebugRecompose                      guibg=NvimLightRed              ctermfg=15 ctermbg=1")),
    SyncConstPtr(s(c"Removed              guifg=NvimDarkRed                                    ctermfg=1")),
    SyncConstPtr(s(c"Search               guifg=NvimDarkGrey1  guibg=NvimLightYellow           ctermfg=15 ctermbg=3")),
    SyncConstPtr(s(c"SignColumn           guifg=NvimLightGrey4")),
    SyncConstPtr(s(c"SpellBad             guisp=NvimDarkRed    gui=undercurl                   cterm=undercurl")),
    SyncConstPtr(s(c"SpellCap             guisp=NvimDarkYellow gui=undercurl                   cterm=undercurl")),
    SyncConstPtr(s(c"SpellLocal           guisp=NvimDarkGreen  gui=undercurl                   cterm=undercurl")),
    SyncConstPtr(s(c"SpellRare            guisp=NvimDarkCyan   gui=undercurl                   cterm=undercurl")),
    SyncConstPtr(s(c"StatusLine           guifg=NvimDarkGrey2  guibg=NvimLightGrey4            cterm=reverse")),
    SyncConstPtr(s(c"StatusLineNC         guifg=NvimDarkGrey3  guibg=NvimLightGrey3            cterm=bold,underline")),
    SyncConstPtr(s(c"Title                guifg=NvimDarkGrey2                        gui=bold  cterm=bold")),
    SyncConstPtr(s(c"Visual                                    guibg=NvimLightGrey4            ctermfg=15 ctermbg=0")),
    SyncConstPtr(s(c"WarningMsg           guifg=NvimDarkYellow                                 ctermfg=3")),
    SyncConstPtr(s(c"WinBar               guifg=NvimDarkGrey4  guibg=NvimLightGrey1  gui=bold  cterm=bold")),
    SyncConstPtr(s(c"WinBarNC             guifg=NvimDarkGrey4  guibg=NvimLightGrey1            cterm=bold")),
    SyncConstPtr(s(c"Constant   guifg=NvimDarkGrey2")),
    SyncConstPtr(s(c"Operator   guifg=NvimDarkGrey2")),
    SyncConstPtr(s(c"PreProc    guifg=NvimDarkGrey2")),
    SyncConstPtr(s(c"Type       guifg=NvimDarkGrey2")),
    SyncConstPtr(s(c"Delimiter  guifg=NvimDarkGrey2")),
    SyncConstPtr(s(c"Comment    guifg=NvimDarkGrey4")),
    SyncConstPtr(s(c"String     guifg=NvimDarkGreen                    ctermfg=2")),
    SyncConstPtr(s(c"Identifier guifg=NvimDarkBlue                     ctermfg=4")),
    SyncConstPtr(s(c"Function   guifg=NvimDarkCyan                     ctermfg=6")),
    SyncConstPtr(s(c"Statement  guifg=NvimDarkGrey2 gui=bold           cterm=bold")),
    SyncConstPtr(s(c"Special    guifg=NvimDarkCyan                     ctermfg=6")),
    SyncConstPtr(s(c"Error      guifg=NvimDarkGrey1 guibg=NvimLightRed ctermfg=15 ctermbg=1")),
    SyncConstPtr(s(c"Todo       guifg=NvimDarkGrey2 gui=bold           cterm=bold")),
    SyncConstPtr(s(c"DiagnosticError          guifg=NvimDarkRed                      ctermfg=1")),
    SyncConstPtr(s(c"DiagnosticWarn           guifg=NvimDarkYellow                   ctermfg=3")),
    SyncConstPtr(s(c"DiagnosticInfo           guifg=NvimDarkCyan                     ctermfg=6")),
    SyncConstPtr(s(c"DiagnosticHint           guifg=NvimDarkBlue                     ctermfg=4")),
    SyncConstPtr(s(c"DiagnosticOk             guifg=NvimDarkGreen                    ctermfg=2")),
    SyncConstPtr(s(c"DiagnosticUnderlineError guisp=NvimDarkRed    gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineWarn  guisp=NvimDarkYellow gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineInfo  guisp=NvimDarkCyan   gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineHint  guisp=NvimDarkBlue   gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineOk    guisp=NvimDarkGreen  gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticDeprecated     guisp=NvimDarkRed    gui=strikethrough cterm=strikethrough")),
    SyncConstPtr(s(c"@variable guifg=NvimDarkGrey2")),
    SyncConstPtr(ptr::null()),
];

static highlight_init_dark: [SyncConstPtr; 71] = [
    SyncConstPtr(s(c"Normal guifg=NvimLightGrey2 guibg=NvimDarkGrey2 ctermfg=NONE ctermbg=NONE")),
    SyncConstPtr(s(c"Added                guifg=NvimLightGreen                                ctermfg=10")),
    SyncConstPtr(s(c"Changed              guifg=NvimLightCyan                                 ctermfg=14")),
    SyncConstPtr(s(c"ColorColumn                                guibg=NvimDarkGrey4           cterm=reverse")),
    SyncConstPtr(s(c"Conceal              guifg=NvimDarkGrey4")),
    SyncConstPtr(s(c"CurSearch            guifg=NvimDarkGrey1   guibg=NvimLightYellow         ctermfg=0 ctermbg=11")),
    SyncConstPtr(s(c"CursorColumn                               guibg=NvimDarkGrey3")),
    SyncConstPtr(s(c"CursorLine                                 guibg=NvimDarkGrey3")),
    SyncConstPtr(s(c"DiffAdd              guifg=NvimLightGrey1  guibg=NvimDarkGreen           ctermfg=0 ctermbg=10")),
    SyncConstPtr(s(c"DiffChange           guifg=NvimLightGrey1  guibg=NvimDarkGrey4")),
    SyncConstPtr(s(c"DiffDelete           guifg=NvimLightRed                         gui=bold ctermfg=9 cterm=bold")),
    SyncConstPtr(s(c"DiffText             guifg=NvimLightGrey1  guibg=NvimDarkCyan            ctermfg=0 ctermbg=14")),
    SyncConstPtr(s(c"Directory            guifg=NvimLightCyan                                 ctermfg=14")),
    SyncConstPtr(s(c"ErrorMsg             guifg=NvimLightRed                                  ctermfg=9")),
    SyncConstPtr(s(c"FloatShadow                                guibg=NvimDarkGrey4           ctermbg=0 blend=80")),
    SyncConstPtr(s(c"FloatShadowThrough                         guibg=NvimDarkGrey4           ctermbg=0 blend=100")),
    SyncConstPtr(s(c"Folded               guifg=NvimLightGrey4  guibg=NvimDarkGrey1")),
    SyncConstPtr(s(c"LineNr               guifg=NvimDarkGrey4")),
    SyncConstPtr(s(c"MatchParen                                 guibg=NvimDarkGrey4  gui=bold cterm=bold,underline")),
    SyncConstPtr(s(c"ModeMsg              guifg=NvimLightGreen                                ctermfg=10")),
    SyncConstPtr(s(c"MoreMsg              guifg=NvimLightCyan                                 ctermfg=14")),
    SyncConstPtr(s(c"NonText              guifg=NvimDarkGrey4")),
    SyncConstPtr(s(c"NormalFloat                                guibg=NvimDarkGrey1")),
    SyncConstPtr(s(c"OkMsg                guifg=NvimLightGreen                                ctermfg=10")),
    SyncConstPtr(s(c"Pmenu                                      guibg=NvimDarkGrey3           cterm=reverse")),
    SyncConstPtr(s(c"PmenuThumb                                 guibg=NvimDarkGrey4")),
    SyncConstPtr(s(c"Question             guifg=NvimLightCyan                                 ctermfg=14")),
    SyncConstPtr(s(c"QuickFixLine         guifg=NvimLightCyan                                 ctermfg=14")),
    SyncConstPtr(s(c"RedrawDebugClear                           guibg=NvimDarkYellow          ctermfg=0 ctermbg=11")),
    SyncConstPtr(s(c"RedrawDebugComposed                        guibg=NvimDarkGreen           ctermfg=0 ctermbg=10")),
    SyncConstPtr(s(c"RedrawDebugRecompose                       guibg=NvimDarkRed             ctermfg=0 ctermbg=9")),
    SyncConstPtr(s(c"Removed              guifg=NvimLightRed                                  ctermfg=9")),
    SyncConstPtr(s(c"Search               guifg=NvimLightGrey1  guibg=NvimDarkYellow          ctermfg=0 ctermbg=11")),
    SyncConstPtr(s(c"SignColumn           guifg=NvimDarkGrey4")),
    SyncConstPtr(s(c"SpellBad             guisp=NvimLightRed    gui=undercurl                 cterm=undercurl")),
    SyncConstPtr(s(c"SpellCap             guisp=NvimLightYellow gui=undercurl                 cterm=undercurl")),
    SyncConstPtr(s(c"SpellLocal           guisp=NvimLightGreen  gui=undercurl                 cterm=undercurl")),
    SyncConstPtr(s(c"SpellRare            guisp=NvimLightCyan   gui=undercurl                 cterm=undercurl")),
    SyncConstPtr(s(c"StatusLine           guifg=NvimLightGrey2  guibg=NvimDarkGrey4           cterm=reverse")),
    SyncConstPtr(s(c"StatusLineNC         guifg=NvimLightGrey3  guibg=NvimDarkGrey3           cterm=bold,underline")),
    SyncConstPtr(s(c"Title                guifg=NvimLightGrey2                       gui=bold cterm=bold")),
    SyncConstPtr(s(c"Visual                                     guibg=NvimDarkGrey4           ctermfg=0 ctermbg=15")),
    SyncConstPtr(s(c"WarningMsg           guifg=NvimLightYellow                               ctermfg=11")),
    SyncConstPtr(s(c"WinBar               guifg=NvimLightGrey4  guibg=NvimDarkGrey1  gui=bold cterm=bold")),
    SyncConstPtr(s(c"WinBarNC             guifg=NvimLightGrey4  guibg=NvimDarkGrey1           cterm=bold")),
    SyncConstPtr(s(c"Constant   guifg=NvimLightGrey2")),
    SyncConstPtr(s(c"Operator   guifg=NvimLightGrey2")),
    SyncConstPtr(s(c"PreProc    guifg=NvimLightGrey2")),
    SyncConstPtr(s(c"Type       guifg=NvimLightGrey2")),
    SyncConstPtr(s(c"Delimiter  guifg=NvimLightGrey2")),
    SyncConstPtr(s(c"Comment    guifg=NvimLightGrey4")),
    SyncConstPtr(s(c"String     guifg=NvimLightGreen                   ctermfg=10")),
    SyncConstPtr(s(c"Identifier guifg=NvimLightBlue                    ctermfg=12")),
    SyncConstPtr(s(c"Function   guifg=NvimLightCyan                    ctermfg=14")),
    SyncConstPtr(s(c"Statement  guifg=NvimLightGrey2 gui=bold          cterm=bold")),
    SyncConstPtr(s(c"Special    guifg=NvimLightCyan                    ctermfg=14")),
    SyncConstPtr(s(c"Error      guifg=NvimLightGrey1 guibg=NvimDarkRed ctermfg=0 ctermbg=9")),
    SyncConstPtr(s(c"Todo       guifg=NvimLightGrey2 gui=bold          cterm=bold")),
    SyncConstPtr(s(c"DiagnosticError          guifg=NvimLightRed                      ctermfg=9")),
    SyncConstPtr(s(c"DiagnosticWarn           guifg=NvimLightYellow                   ctermfg=11")),
    SyncConstPtr(s(c"DiagnosticInfo           guifg=NvimLightCyan                     ctermfg=14")),
    SyncConstPtr(s(c"DiagnosticHint           guifg=NvimLightBlue                     ctermfg=12")),
    SyncConstPtr(s(c"DiagnosticOk             guifg=NvimLightGreen                    ctermfg=10")),
    SyncConstPtr(s(c"DiagnosticUnderlineError guisp=NvimLightRed    gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineWarn  guisp=NvimLightYellow gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineInfo  guisp=NvimLightCyan   gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineHint  guisp=NvimLightBlue   gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticUnderlineOk    guisp=NvimLightGreen  gui=underline     cterm=underline")),
    SyncConstPtr(s(c"DiagnosticDeprecated     guisp=NvimLightRed    gui=strikethrough cterm=strikethrough")),
    SyncConstPtr(s(c"@variable guifg=NvimLightGrey2")),
    SyncConstPtr(ptr::null()),
];

static reovim_highlight_error_texts: [SyncConstPtr; 4] = [
    SyncConstPtr(s(c"E669: Unprintable character in group name")),
    SyncConstPtr(&raw const e_highlight_group_name_invalid_char),
    SyncConstPtr(s(c"E849: Too many highlight and syntax groups")),
    SyncConstPtr(&raw const e_highlight_group_name_too_long),
];

static reovim_highlight_command_error_texts: [SyncConstPtr; 14] = [
    SyncConstPtr(s(c"E411: Highlight group not found: %s")),
    SyncConstPtr(s(c"E412: Not enough arguments: \":highlight link %s\"")),
    SyncConstPtr(s(c"E413: Too many arguments: \":highlight link %s\"")),
    SyncConstPtr(s(c"E414: Group has settings, highlight link ignored")),
    SyncConstPtr(s(c"E415: Unexpected equal sign: %s")),
    SyncConstPtr(s(c"E423: Illegal argument")),
    SyncConstPtr(s(c"E416: Missing equal sign: %s")),
    SyncConstPtr(&raw const e_invarg2),
    SyncConstPtr(s(c"E417: Missing argument: %s")),
    SyncConstPtr(s(c"E418: Illegal value: %s")),
    SyncConstPtr(s(c"E419: FG color unknown")),
    SyncConstPtr(s(c"E420: BG color unknown")),
    SyncConstPtr(s(c"E421: Color name or number not recognized: %s")),
    SyncConstPtr(s(c"E423: Illegal argument: %s")),
];

// Static callbacks previously owned by `highlight_group.c`.

unsafe extern "C" fn reovim_highlight_lookup(name: *const u8) -> i32 {
    unsafe {
        let init = 0i32;
        *crate::maps::reovim_map_get(
            &raw mut highlight_unames,
            (&raw const name).cast(),
            size_of::<*const u8>(),
            REOVIM_KIND_CSTR,
            size_of::<i32>(),
            (&raw const init).cast(),
            &raw const reovim_array_host,
        )
        .cast::<i32>()
    }
}

unsafe extern "C" fn reovim_highlight_put(name: *const u8, id: i32) {
    unsafe {
        let init = 0i32;
        let slot = crate::maps::reovim_map_put_ref(
            &raw mut highlight_unames,
            (&raw const name).cast(),
            size_of::<*const u8>(),
            REOVIM_KIND_CSTR,
            size_of::<i32>(),
            (&raw const init).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw const reovim_array_host,
        )
        .cast::<i32>();
        *slot = id;
    }
}

unsafe extern "C" fn reovim_highlight_format_hex(buffer: *mut u8, color: i32) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let v = color as u32;
    unsafe {
        *buffer = b'#';
        *buffer.add(1) = HEX[((v >> 20) & 0xf) as usize];
        *buffer.add(2) = HEX[((v >> 16) & 0xf) as usize];
        *buffer.add(3) = HEX[((v >> 12) & 0xf) as usize];
        *buffer.add(4) = HEX[((v >> 8) & 0xf) as usize];
        *buffer.add(5) = HEX[((v >> 4) & 0xf) as usize];
        *buffer.add(6) = HEX[(v & 0xf) as usize];
        *buffer.add(7) = 0;
    }
}

unsafe extern "C" fn reovim_highlight_format_number(buffer: *mut u8, color: i32) {
    let mut digits = [0u8; 16];
    let mut len = 0usize;
    let negative = color < 0;
    let mut n = color.unsigned_abs();
    loop {
        digits[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    unsafe {
        let mut pos = 0usize;
        if negative {
            *buffer = b'-';
            pos = 1;
        }
        while len > 0 {
            len -= 1;
            *buffer.add(pos) = digits[len];
            pos += 1;
        }
        *buffer.add(pos) = 0;
    }
}

unsafe extern "C" fn reovim_highlight_source_line() -> i32 {
    unsafe {
        exestack
            .data
            .add((exestack.len as usize - 1) * ESTACK_SIZE + ESTACK_LNUM)
            .cast::<i32>()
            .read()
    }
}

unsafe extern "C" fn reovim_highlight_sourcing_named() -> bool {
    unsafe {
        !exestack
            .data
            .add((exestack.len as usize - 1) * ESTACK_SIZE + ESTACK_NAME)
            .cast::<*const u8>()
            .read()
            .is_null()
    }
}

unsafe extern "C" fn reovim_highlight_colors_autocmd(
    before: bool,
    name: *mut u8,
    file: *mut u8,
    buffer: *mut c_void,
) -> bool {
    unsafe {
        apply_autocmds(
            if before {
                EVENT_COLORSCHEMEPRE
            } else {
                EVENT_COLORSCHEME
            },
            name,
            file,
            false,
            buffer,
        )
    }
}

unsafe extern "C" fn reovim_highlight_source_colors(pattern: *mut u8) -> i32 {
    unsafe { source_runtime_vim_lua(pattern, DIP_START + DIP_OPT) }
}

unsafe extern "C" fn reovim_highlight_parse_long(arg: *const u8) -> c_long {
    unsafe { strtol(arg, ptr::null_mut(), 10) }
}

unsafe extern "C" fn reovim_highlight_group_event(name: ApiString, attribute: i32) {
    unsafe { ui_call_hl_group_set(name, attribute) };
}

// SAFETY: both host tables are immutable and their pointers name process-lifetime objects.
unsafe impl Sync for GroupHost {}
unsafe impl Sync for BoundaryHost {}

#[unsafe(no_mangle)]
pub static reovim_highlight_group_host: GroupHost = GroupHost {
    groups: &raw mut highlight_ga,
    normal_fg: (&raw mut normal_fg).cast_const(),
    normal_bg: (&raw mut normal_bg).cast_const(),
    colors: (&raw mut color_name_table).cast::<ColorName>().cast_const(),
    colors_count: 708,
    include_none: &raw const include_none,
    include_default: &raw const include_default,
    include_link: &raw const include_link,
    compare: strcasecmp,
    normal_sp: &raw mut normal_sp,
    normal_cterm_bg: &raw mut cterm_normal_bg_color,
    need_changed: &raw mut need_highlight_changed,
    background: &raw const p_bg,
    user_attributes: &raw mut highlight_user,
    inactive_attributes: &raw mut highlight_stlnc,
    core: &raw const reovim_highlight_core_host,
    messages: &raw const reovim_message_core_host,
};

impl GroupHost {
    #[inline(always)]
    pub(crate) fn array(&self) -> *const ArrayHost {
        &raw const reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn color_names(&self) -> *const *const u8 {
        color_names.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn color_names_count(&self) -> usize {
        color_names.len()
    }
    #[inline(always)]
    pub(crate) unsafe fn lookup_name(&self, a0: *const u8) -> i32 {
        unsafe { reovim_highlight_lookup(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn put_name(&self, a0: *const u8, a1: i32) {
        unsafe { reovim_highlight_put(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn format_hex(&self, a0: *mut u8, a1: i32) {
        unsafe { reovim_highlight_format_hex(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn terminal_colors(&self) -> *const i32 {
        &raw const t_colors
    }
    #[inline(always)]
    pub(crate) fn numbers_8(&self) -> *const i32 {
        color_numbers_8.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_16(&self) -> *const i32 {
        color_numbers_16.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_88(&self) -> *const i32 {
        color_numbers_88.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn numbers_256(&self) -> *const i32 {
        color_numbers_256.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn color_scratch(&self) -> *mut u8 {
        (&raw mut reovim_highlight_color_scratch).cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn format_number(&self, a0: *mut u8, a1: i32) {
        unsafe { reovim_highlight_format_number(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn highlight_attrs(&self) -> *const i32 {
        &raw const highlight_attr
    }
    #[inline(always)]
    pub(crate) fn dict_fields(&self) -> [usize; 8] {
        [346, 347, 88, 152, 280, 56, 120, 248]
    }
    #[inline(always)]
    pub(crate) fn dict_masks(&self) -> [u64; 4] {
        [1u64 << 13, 1u64 << 2, 1u64 << 1, 1u64 << 3]
    }
    #[inline(always)]
    pub(crate) fn dict_keys(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn script_context(&self) -> *const ScriptContext {
        &raw const current_sctx
    }
    #[inline(always)]
    pub(crate) fn script_line(&self) -> usize {
        SCTX_LNUM
    }
    #[inline(always)]
    pub(crate) unsafe fn source_line(&self) -> i32 {
        unsafe { reovim_highlight_source_line() }
    }
    #[inline(always)]
    pub(crate) fn normal_fg_mut(&self) -> *mut i32 {
        &raw mut normal_fg
    }
    #[inline(always)]
    pub(crate) fn normal_bg_mut(&self) -> *mut i32 {
        &raw mut normal_bg
    }
    #[inline(always)]
    pub(crate) fn normal_cterm_fg(&self) -> *mut i32 {
        &raw mut cterm_normal_fg_color
    }
    #[inline(always)]
    pub(crate) fn updating_screen(&self) -> *const bool {
        &raw const updating_screen
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        &raw const reovim_window_host
    }
    #[inline(always)]
    pub(crate) fn buffer_name(&self) -> usize {
        BUF_FNAME
    }
    #[inline(always)]
    pub(crate) fn had_both(&self) -> *mut bool {
        &raw mut reovim_highlight_had_both
    }
    #[inline(always)]
    pub(crate) fn loading_colors(&self) -> *mut bool {
        &raw mut reovim_highlight_loading_colors
    }
    #[inline(always)]
    pub(crate) fn initial_both(&self) -> *const *const u8 {
        highlight_init_both.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn initial_light(&self) -> *const *const u8 {
        highlight_init_light.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn initial_dark(&self) -> *const *const u8 {
        highlight_init_dark.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn colors_autocmd(
        &self,
        a0: bool,
        a1: *mut u8,
        a2: *mut u8,
        a3: *mut c_void,
    ) -> bool {
        unsafe { reovim_highlight_colors_autocmd(a0, a1, a2, a3) }
    }
    #[inline(always)]
    pub(crate) unsafe fn source_colors(&self, a0: *mut u8) -> i32 {
        unsafe { reovim_highlight_source_colors(a0) }
    }
    #[inline(always)]
    pub(crate) fn builtin_names(&self) -> *const *const u8 {
        &raw const hlf_names
    }
    #[inline(always)]
    pub(crate) fn previous_attributes(&self) -> *mut i32 {
        &raw mut highlight_attr_last
    }
    #[inline(always)]
    pub(crate) fn builtin_count(&self) -> i32 {
        HLF_COUNT
    }
    #[inline(always)]
    pub(crate) fn status_group(&self) -> i32 {
        HLF_S
    }
    #[inline(always)]
    pub(crate) fn inactive_status_group(&self) -> i32 {
        HLF_SNC
    }
    #[inline(always)]
    pub(crate) fn inactive_group(&self) -> i32 {
        HLF_INACTIVE
    }
    #[inline(always)]
    pub(crate) fn message_group(&self) -> i32 {
        HLF_MSG
    }
    #[inline(always)]
    pub(crate) fn clear_commandline(&self) -> *mut bool {
        &raw mut clear_cmdline
    }
    #[inline(always)]
    pub(crate) fn message_blending(&self) -> *mut bool {
        (&raw mut msg_grid).wrapping_add(MSG_GRID_BLENDING).cast()
    }
    #[inline(always)]
    pub(crate) unsafe fn group_event(&self, a0: crate::decoration::ApiString, a1: i32) {
        unsafe { reovim_highlight_group_event(a0, a1) }
    }
    #[inline(always)]
    pub(crate) fn providers(&self) -> *const crate::decoration::ProviderHost {
        &raw const reovim_decor_provider_host
    }
    #[inline(always)]
    pub(crate) fn completion_context(&self) -> usize {
        XP_CONTEXT
    }
    #[inline(always)]
    pub(crate) fn completion_pattern(&self) -> usize {
        XP_PATTERN
    }
    #[inline(always)]
    pub(crate) fn expand_highlight(&self) -> i32 {
        EXPAND_HIGHLIGHT
    }
    #[inline(always)]
    pub(crate) fn expand_nothing(&self) -> i32 {
        EXPAND_NOTHING
    }
    #[inline(always)]
    pub(crate) fn display_highlight(&self) -> i32 {
        HLF_D
    }
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *const bool {
        &raw const got_int
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        &raw const p_verbose
    }
    #[inline(always)]
    pub(crate) fn message_column(&self) -> *mut i32 {
        &raw mut msg_col
    }
    #[inline(always)]
    pub(crate) fn message_silent(&self) -> *const i32 {
        &raw const msg_silent
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        &raw const Columns
    }
    #[inline(always)]
    pub(crate) fn attribute_flags(&self) -> *const i32 {
        hl_attr_table.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn attribute_names(&self) -> *const *const u8 {
        hl_name_table.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn get_fields(&self) -> [usize; 4] {
        [32, 33, 16, 8]
    }
    #[inline(always)]
    pub(crate) fn get_keys(&self) -> usize {
        0
    }
    #[inline(always)]
    pub(crate) fn get_masks(&self) -> [u64; 4] {
        [1u64 << 2, 1u64 << 4, 1u64 << 3, 1u64 << 1]
    }
    #[inline(always)]
    pub(crate) fn active_namespace(&self) -> usize {
        WIN_NS_HL_ACTIVE
    }
    #[inline(always)]
    pub(crate) fn attribute_dict_size(&self) -> usize {
        HLATTRS_DICT_SIZE
    }
    #[inline(always)]
    pub(crate) unsafe fn make_dict(
        &self,
        a0: *mut crate::ui::Arena,
        a1: usize,
    ) -> crate::decoration::ApiDict {
        unsafe { reovim_api_direct_arena_dict(a0, a1) }
    }
    #[inline(always)]
    pub(crate) unsafe fn id_error(&self, a0: *mut crate::decoration::ApiError) {
        unsafe { reovim_api_indirect_reovim_highlight_id_error(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn sourcing_named(&self) -> bool {
        unsafe { reovim_highlight_sourcing_named() }
    }
    #[inline(always)]
    pub(crate) fn script_id(&self) -> usize {
        SCTX_SID
    }
    #[inline(always)]
    pub(crate) fn attribute_count(&self) -> usize {
        hl_attr_table.len()
    }
    #[inline(always)]
    pub(crate) unsafe fn compare_n(&self, a0: *const u8, a1: *const u8, a2: usize) -> i32 {
        unsafe { strncasecmp(a0, a1, a2) }
    }
    #[inline(always)]
    pub(crate) unsafe fn parse_integer(&self, a0: *const u8) -> i32 {
        unsafe { atoi(a0) }
    }
    #[inline(always)]
    pub(crate) unsafe fn parse_long(&self, a0: *const u8) -> core::ffi::c_long {
        unsafe { reovim_highlight_parse_long(a0) }
    }
    #[inline(always)]
    pub(crate) fn background_index(&self) -> i32 {
        K_OPT_BACKGROUND
    }
    #[inline(always)]
    pub(crate) fn starting(&self) -> *const i32 {
        &raw const starting
    }
    #[inline(always)]
    pub(crate) fn name_arena(&self) -> *mut crate::allocation::Arena {
        &raw mut highlight_arena
    }
    #[inline(always)]
    pub(crate) fn source_messages(
        &self,
    ) -> *const crate::value::expression::evaluator::message::MessageHost {
        &raw const reovim_message_host
    }
    #[inline(always)]
    pub(crate) fn error_texts(&self) -> *const *const u8 {
        reovim_highlight_error_texts.as_ptr().cast()
    }
    #[inline(always)]
    pub(crate) fn command_error_texts(&self) -> *const *const u8 {
        reovim_highlight_command_error_texts.as_ptr().cast()
    }
}

#[unsafe(no_mangle)]
pub static reovim_highlight_group_boundary_host: BoundaryHost = BoundaryHost {
    groups: &raw const reovim_highlight_group_host,
    allocation: &raw const reovim_allocation_host,
    names: &raw mut highlight_unames,
    arena: &raw mut highlight_arena,
    initial_commandline: highlight_init_cmdline.as_ptr().cast(),
    delay: os_delay,
};

// All 31 non-static C entry points of `highlight_group.c`.

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_num_groups() -> i32 {
    unsafe { reovim_group_highlight_num_groups(&raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_group_name(id: i32) -> *mut u8 {
    unsafe {
        reovim_group_highlight_group_name(id, &raw const reovim_highlight_group_boundary_host)
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_link_id(id: i32) -> i32 {
    unsafe { reovim_group_highlight_link_id(id, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_init_cmdline_highlight(reset: bool, init: bool) {
    unsafe {
        reovim_group_syn_init_cmdline_highlight(
            reset,
            init,
            &raw const reovim_highlight_group_boundary_host,
        );
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn init_highlight(both: bool, reset: bool) {
    unsafe { reovim_init_highlight(both, reset, &raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn load_colors(name: *mut u8) -> i32 {
    unsafe { reovim_load_colors(name, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_hl_group(id: i32, attrs: HlAttrs, dict: *const u8, link_id: i32) {
    unsafe {
        reovim_set_hl_group(
            id,
            attrs,
            dict,
            link_id,
            &raw const reovim_highlight_group_host,
        );
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn do_highlight(line: *const u8, forceit: bool, init: bool) {
    unsafe { reovim_do_highlight(line, forceit, init, &raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn restore_cterm_colors() {
    unsafe { reovim_restore_cterm_colors(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ns_get_hl_defs(
    ns_id: i32,
    opts: *const u8,
    arena: *mut UiArena,
    err: *mut ApiError,
) -> ApiDict {
    unsafe {
        reovim_ns_get_hl_defs(
            ns_id,
            opts,
            arena,
            err,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_has_attr(id: i32, flag: i32, modec: i32) -> *const u8 {
    unsafe { reovim_highlight_has_attr(id, flag, modec, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_color(id: i32, what: *const u8, modec: i32) -> *const u8 {
    unsafe { reovim_highlight_color(id, what, modec, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_list_header(
    did_header: bool,
    outlen: i32,
    id: i32,
    force_newline: bool,
) -> bool {
    unsafe {
        reovim_syn_list_header(
            did_header,
            outlen,
            id,
            force_newline,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_name2id(name: *const u8) -> i32 {
    unsafe { reovim_group_syn_name2id(name, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_name2id_len(name: *const u8, len: usize) -> i32 {
    unsafe { reovim_syn_name2id_len(name, len, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_name2attr(name: *const u8) -> i32 {
    unsafe { reovim_group_syn_name2attr(name, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_exists(name: *const u8) -> i32 {
    unsafe { reovim_group_highlight_exists(name, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_id2name(id: i32) -> *mut u8 {
    unsafe { reovim_group_syn_id2name(id, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_check_group(name: *const u8, len: usize) -> i32 {
    unsafe { reovim_syn_check_group(name, len, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_id2attr(hl_id: i32) -> i32 {
    unsafe { reovim_group_syn_id2attr(hl_id, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_ns_id2attr(ns_id: i32, hl_id: i32, optional: *mut bool) -> i32 {
    unsafe {
        reovim_syn_ns_id2attr(
            ns_id,
            hl_id,
            optional,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_get_final_id(hl_id: i32) -> i32 {
    unsafe { reovim_group_syn_get_final_id(hl_id, &raw const reovim_highlight_group_boundary_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syn_ns_get_final_id(ns_id: *mut i32, hl_idp: *mut i32) -> bool {
    unsafe { reovim_syn_ns_get_final_id(ns_id, hl_idp, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_attr_set_all() {
    unsafe { reovim_highlight_attr_set_all(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn highlight_changed() {
    unsafe { reovim_highlight_changed(&raw const reovim_highlight_group_host) };
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn set_context_in_highlight_cmd(xp: *mut u8, arg: *const u8) {
    unsafe {
        reovim_set_context_in_highlight_cmd(xp, arg, &raw const reovim_highlight_group_host);
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_highlight_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe {
        reovim_group_get_highlight_name(xp, idx, &raw const reovim_highlight_group_boundary_host)
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn get_highlight_name_ext(
    xp: *mut c_void,
    idx: i32,
    skip_cleared: bool,
) -> *const u8 {
    unsafe {
        reovim_get_highlight_name_ext(
            xp,
            idx,
            skip_cleared,
            &raw const reovim_highlight_group_host,
        )
    }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn name_to_color(name: *const u8, idx: *mut i32) -> i32 {
    unsafe { reovim_name_to_color(name, idx, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn coloridx_to_name(idx: i32, val: i32, hexbuf: *mut u8) -> *const u8 {
    unsafe { reovim_coloridx_to_name(idx, val, hexbuf, &raw const reovim_highlight_group_host) }
}

/// # Safety
/// Arguments satisfy the C `highlight_group.c` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn name_to_ctermcolor(name: *const u8) -> i32 {
    unsafe { reovim_name_to_ctermcolor(name, &raw const reovim_highlight_group_host) }
}
