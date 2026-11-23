//! Retired `mapping.c` (REOVIM_RUST_CORE): its C entry points, the file-scope mapping
//! tables and expansion state, the `E224`..`E227`/`E460`/`E1276` texts and the
//! `reovim_mapping_host`/`reovim_mapping_entry_host` tables now live here. Every scalar
//! host field is the value of the original C initializer and every pointer names the same
//! object or function (checked by `tests/input_retired_mapping_verify.py`).
#![allow(non_upper_case_globals)]
use super::entry::EntryHost;
use super::{MapBlock, MappingHost, MappingScriptContext};
use crate::{
    decoration::{ApiArray, ApiError, ApiString},
    garray::{ArrayHost, GArray},
    input::{HistoryFunctionData, InputHost, buffer::BufferHost},
    options::OptionSet,
    regex::Match,
    ui::Arena,
    value::Value,
};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_input_host: InputHost;
    static reovim_array_host: ArrayHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_key_host: crate::keycodes::KeyHost;
    static reovim_expression_host: crate::value::expression::ExpressionHost;
    static reovim_input_buffer_host: BufferHost;
    static reovim_message_host: crate::value::expression::evaluator::message::MessageHost;
    static mut reovim_dictionary_number_buffer: u8;
    static mut p_cpo: *mut u8;
    static current_sctx: MappingScriptContext;
    static mut mapped_ctrl_c: i32;
    static mut no_abbr: bool;
    static msg_col: i32;
    static msg_silent: i32;
    static p_verbose: i64;
    static mut curbuf: *mut c_void;
    static mut langmap_mapchar: [u8; 256];
    static mut p_langmap: *mut u8;
    static p_arshape: i32;
    static p_tbidi: i32;
    static e_invarg: u8;
    static mut expr_map_lock: i32;
    static mut msg_row: i32;
    static mut secure: i32;
    fn utf8proc_grapheme_break_stateful(first: i32, second: i32, state: *mut i32) -> bool;
    static exestack: GArray;
}

/// `offsetof(buf_T, …)`, `offsetof(expand_T, …)` and `offsetof(ufunc_T, …)` of the
/// original initializer.
const B_MAPPED_CTRL_C: usize = 12496;
const B_MAPHASH: usize = 5624;
const B_FIRST_ABBR: usize = 7672;
const B_HANDLE: usize = 0;
const XP_CONTEXT: usize = 8;
const XP_PATTERN: usize = 0;
const UF_FLAGS: usize = 4;
const UF_LUAREF: usize = 96;
/// `CMD_map`, `CMD_unmap` (`cmdidx_T`), `EXPAND_NOTHING`, `EXPAND_MAPPINGS`, `HLF_8`.
const CMD_MAP: i32 = 275;
const CMD_UNMAP: i32 = 500;
const EXPAND_NOTHING: i32 = 0;
const EXPAND_MAPPINGS: i32 = 16;
const HLF_8: i32 = 1;
/// `KEYSET_OPTIDX_keymap__callback` and `KEYSET_OPTIDX_keymap__desc`.
const KEYMAP_CALLBACK: u32 = 8;
const KEYMAP_DESC: u32 = 1;
/// `MAX_MAPHASH`.
const MAX_MAPHASH: usize = 256;

// File-scope state of the retired file.
/// `static mapblock_T *first_abbr = NULL;`
static mut first_abbr: *mut MapBlock = ptr::null_mut();
/// `static mapblock_T *(maphash[MAX_MAPHASH]) = { 0 };`
static mut maphash: [*mut MapBlock; MAX_MAPHASH] = [ptr::null_mut(); MAX_MAPHASH];
/// `static int expand_mapmodes = 0;` and the two expansion flags.
static mut expand_mapmodes: i32 = 0;
static mut expand_isabbrev: bool = false;
static mut expand_buffer: bool = false;
/// `static garray_T langmap_mapga = GA_EMPTY_INIT_VALUE;`
static mut langmap_mapga: GArray = GArray {
    len: 0,
    maxlen: 0,
    itemsize: 0,
    growsize: 1,
    data: ptr::null_mut(),
};

// Error texts of the retired file (`N_()` is the identity).
const fn s(text: &core::ffi::CStr) -> *const u8 {
    text.as_ptr().cast()
}
const E_GLOBAL_ABBREVIATION_EXISTS: *const u8 =
    s(c"E224: Global abbreviation already exists for %s");
const E_GLOBAL_MAPPING_EXISTS: *const u8 = s(c"E225: Global mapping already exists for %s");
const E_ABBREVIATION_EXISTS: *const u8 = s(c"E226: Abbreviation already exists for %s");
const E_MAPPING_EXISTS: *const u8 = s(c"E227: Mapping already exists for %s");
const E_MAPSET_ENTRIES_MISSING: *const u8 = s(c"E460: Entries missing in mapset() dict argument");
const E_ILLEGAL_MAP_MODE: *const u8 = s(c"E1276: Illegal map mode string: '%s'");
// `e_nomap` and `e_noabbr` of errors.h, by text: the table only hands them to `emsg`, so
// Rust copies replace two extern C statics.
const E_NOMAP: *const u8 = s(c"E31: No such mapping");
const E_NOABBR: *const u8 = s(c"E24: No such abbreviation");

/// `sizeof(estack_T)` and `offsetof(estack_T, es_lnum)` for `SOURCING_LNUM`.
const ESTACK_SIZE: usize = 32;
const ESTACK_LNUM: usize = 0;

/// `static linenr_T reovim_mapping_source_line(void) { return SOURCING_LNUM; }`
unsafe extern "C" fn reovim_mapping_source_line() -> i32 {
    unsafe {
        let stack = &raw const exestack;
        let entry = (*stack).data.add(((*stack).len - 1) as usize * ESTACK_SIZE);
        entry.add(ESTACK_LNUM).cast::<i32>().read()
    }
}

// SAFETY: the tables are immutable; their pointers name process-lifetime objects.
unsafe impl Sync for MappingHost {}
unsafe impl Sync for EntryHost {}

#[unsafe(no_mangle)]
pub static reovim_mapping_host: MappingHost = MappingHost {
    input: &raw const reovim_input_host,
    arrays: &raw const reovim_array_host,
    options: &raw const reovim_option_host,
    keys: &raw const reovim_key_host,
    compatibility: (&raw mut p_cpo).cast_const(),
    current_script: &raw const current_sctx,
    source_line: reovim_mapping_source_line,
    mapped_control_c: &raw mut mapped_ctrl_c,
    buffer_control_c: B_MAPPED_CTRL_C,
    expansion_modes: &raw mut expand_mapmodes,
    expansion_abbreviation: &raw mut expand_isabbrev,
    expansion_local: &raw mut expand_buffer,
    expansion_context_offset: XP_CONTEXT,
    expansion_pattern_offset: XP_PATTERN,
    command_map: CMD_MAP,
    command_unmap: CMD_UNMAP,
    expansion_nothing: EXPAND_NOTHING,
    expansion_mappings: EXPAND_MAPPINGS,
    no_abbreviation: &raw mut no_abbr,
    message_column: &raw const msg_col,
    message_silent: &raw const msg_silent,
    verbose: &raw const p_verbose,
    special_highlight: HLF_8,
    global_maps: (&raw mut maphash).cast(),
    global_abbreviation: &raw mut first_abbr,
    current_buffer: (&raw mut curbuf).cast_const(),
    buffer_maps: B_MAPHASH,
    buffer_abbreviation: B_FIRST_ABBR,
    language_array: &raw mut langmap_mapga,
    language_characters: (&raw mut langmap_mapchar).cast(),
    language_option: (&raw mut p_langmap).cast_const(),
    arabic_shape: &raw const p_arshape,
    terminal_bidi: &raw const p_tbidi,
    grapheme_break: utf8proc_grapheme_break_stateful,
    buffer_handle: B_HANDLE,
    invalid_argument: &raw const e_invarg,
    no_mapping: [E_NOMAP, E_NOABBR],
    expression_host: &raw const reovim_expression_host,
    function_flags: UF_FLAGS,
    function_lua: UF_LUAREF,
    missing_entries: E_MAPSET_ENTRIES_MISSING,
    buffers: &raw const reovim_input_buffer_host,
    expression_lock: &raw mut expr_map_lock,
    message_row: &raw mut msg_row,
    api_exists_errors: [
        E_MAPPING_EXISTS,
        E_ABBREVIATION_EXISTS,
        E_GLOBAL_MAPPING_EXISTS,
        E_GLOBAL_ABBREVIATION_EXISTS,
    ],
    callback_present: 1 << KEYMAP_CALLBACK,
    description_present: 1 << KEYMAP_DESC,
    evaluation_messages: &raw const reovim_message_host,
    dictionary_number_buffer: &raw mut reovim_dictionary_number_buffer,
    illegal_mode_format: E_ILLEGAL_MAP_MODE,
};

/// `const ReovimMappingEntryHost reovim_mapping_entry_host={&reovim_mapping_host,&secure};`
#[unsafe(no_mangle)]
pub static reovim_mapping_entry_host: EntryHost = EntryHost {
    mapping: &raw const reovim_mapping_host,
    secure: &raw mut secure,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg,)* &raw const reovim_mapping_host) }
        }
    )*};
}
entry! {
    get_maphash_list => reovim_get_maphash_list(state: i32, c: i32) -> *mut MapBlock;
    get_buf_maphash_list => reovim_get_buf_maphash_list(state: i32, c: i32) -> *mut MapBlock;
    map_mode_to_chars => reovim_map_mode_to_chars(mode: i32, buf: *mut u8) -> ();
    do_map => reovim_do_map(maptype: i32, arg: *mut u8, mode: i32, is_abbrev: bool) -> i32;
    map_clear_mode => reovim_map_clear_mode(buf: *mut c_void, mode: i32, local: bool,
        abbr: bool) -> ();
    map_to_exists => reovim_map_to_exists(str: *const u8, modechars: *const u8, abbr: bool)
        -> bool;
    map_to_exists_mode => reovim_map_to_exists_mode(rhs: *const u8, mode: i32, abbr: bool)
        -> bool;
    set_context_in_map_cmd => reovim_set_context_in_map_cmd(xp: *mut c_void, cmd: *mut u8,
        arg: *mut u8, forceit: bool, isabbrev: bool, isunmap: bool, cmdidx: i32) -> *mut u8;
    ExpandMappings => reovim_ExpandMappings(pat: *mut u8, regmatch: *mut Match,
        num_matches: *mut i32, matches: *mut *mut *mut u8) -> i32;
    check_abbr => reovim_check_abbr(c: i32, ptr: *mut u8, col: i32, mincol: i32) -> bool;
    eval_map_expr => reovim_eval_map_expr(mp: *mut MapBlock, c: i32) -> *mut u8;
    makemap => reovim_makemap(fd: *mut c_void, buf: *mut c_void) -> i32;
    put_escstr => reovim_put_escstr(fd: *mut c_void, strstart: *const u8, what: i32) -> i32;
    f_hasmapto => reovim_f_hasmapto(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_mapset => reovim_f_mapset(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_maplist => reovim_f_maplist(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_maparg => reovim_f_maparg(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    f_mapcheck => reovim_f_mapcheck(argvars: *mut Value, rettv: *mut Value,
        fptr: HistoryFunctionData) -> ();
    langmap_adjust_mb => reovim_langmap_adjust_mb(c: i32) -> i32;
    langmap_init => reovim_langmap_init() -> ();
    did_set_langmap => reovim_did_set_langmap(args: *mut OptionSet) -> *const u8;
    modify_keymap => reovim_modify_keymap(channel_id: u64, buffer: i32, is_unmap: bool,
        mode: ApiString, lhs: ApiString, rhs: ApiString, opts: *mut super::KeymapOptions,
        err: *mut ApiError) -> ();
    keymap_array => reovim_keymap_array(mode: ApiString, buf: *mut c_void, arena: *mut Arena)
        -> ApiArray;
}

/// `char *check_map(char *keys, int mode, int exact, int ign_mod, int abbr, …)`: the
/// kernel takes the three `int` flags as `bool`.
///
/// # Safety
/// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn check_map(
    keys: *mut u8,
    mode: i32,
    exact: i32,
    ign_mod: i32,
    abbr: i32,
    mp_ptr: *mut *mut MapBlock,
    local_ptr: *mut i32,
    rhs_lua: *mut i32,
) -> *mut u8 {
    unsafe {
        super::reovim_check_map(
            keys,
            mode,
            exact != 0,
            ign_mod != 0,
            abbr != 0,
            mp_ptr,
            local_ptr,
            rhs_lua,
            &raw const reovim_mapping_host,
        )
    }
}

/// `void add_map(char *lhs, char *rhs, int mode, bool buffer)`.
///
/// # Safety
/// `lhs` and `rhs` are NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_map(lhs: *mut u8, rhs: *mut u8, mode: i32, buffer: bool) {
    unsafe {
        super::entry::reovim_mapping_add(lhs, rhs, mode, buffer, &raw const reovim_mapping_host)
    }
}

// `:abbreviate`, `:map`, `:unmap`, `:mapclear` and `:abclear` and friends.
macro_rules! ex_entry {
    ($($name:ident => $kind:literal;)*) => {$(
        /// # Safety
        /// `eap` is the live command of the Ex dispatcher.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(eap: *mut c_void) {
            unsafe {
                super::entry::reovim_mapping_ex(eap.cast(), $kind, &raw const reovim_mapping_entry_host)
            }
        }
    )*};
}
ex_entry! {
    ex_abbreviate => 0;
    ex_map => 2;
    ex_unmap => 4;
    ex_mapclear => 3;
    ex_abclear => 1;
}

const _: () = assert!(size_of::<MappingHost>() == 416);
