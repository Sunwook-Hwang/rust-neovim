//! Retired `mapping.c` (REOVIM_RUST_CORE): its C entry points, the file-scope mapping
//! tables and expansion state, the `E224`..`E227`/`E460`/`E1276` texts and the
//! `reovim_mapping_host` table now lives here. Every scalar
//! host field is the value of the original C initializer and every pointer names the same
//! object or function (checked by `tests/input_retired_mapping_verify.py`).
#![allow(non_upper_case_globals)]
use super::{MapBlock, MappingHost};
use crate::ffi::utf8proc::utf8proc_grapheme_break_stateful;
use crate::startup::globals_retired as globals;
use crate::{
    decoration::{ApiArray, ApiError, ApiString},
    garray::GArray,
    input::HistoryFunctionData,
    options::OptionSet,
    regex::Match,
    ui::Arena,
    value::Value,
};
use core::{ffi::c_void, ptr};

use crate::value::expression::evaluator::retired::hosts::{
    reovim_expression_host, reovim_message_host,
};

/// `offsetof(buf_T, …)`, `offsetof(expand_T, …)` and `offsetof(ufunc_T, …)` of the
/// original initializer.
/// `CMD_map`, `CMD_unmap` (`cmdidx_T`), `EXPAND_NOTHING`, `EXPAND_MAPPINGS`, `HLF_8`.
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
pub(super) unsafe extern "C" fn reovim_mapping_source_line() -> i32 {
    unsafe {
        let stack = &raw const crate::runtime::retired::exestack;
        let entry = (*stack).data.add(((*stack).len - 1) as usize * ESTACK_SIZE);
        entry.add(ESTACK_LNUM).cast::<i32>().read()
    }
}

#[unsafe(no_mangle)]
pub static reovim_mapping_host: MappingHost = MappingHost(0);

impl MappingHost {
    #[inline(always)]
    pub(crate) fn input(&self) -> *const crate::input::InputHost {
        &raw const crate::foundations::cmdhist_retired::reovim_input_host
    }
    #[inline(always)]
    pub(crate) fn arrays(&self) -> *const crate::garray::ArrayHost {
        &raw const crate::foundations::garray_retired::reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn options(&self) -> *const crate::options::OptionHost {
        (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn keys(&self) -> *const crate::keycodes::KeyHost {
        &raw const crate::keycodes::retired::reovim_key_host
    }
    #[inline(always)]
    pub(crate) fn compatibility(&self) -> *const *mut u8 {
        (&raw const globals::p_cpo).cast()
    }
    #[inline(always)]
    pub(crate) fn current_script(&self) -> *const super::MappingScriptContext {
        (&raw const globals::current_sctx).cast()
    }
    #[inline(always)]
    pub(crate) fn mapped_control_c(&self) -> *mut i32 {
        (&raw mut globals::mapped_ctrl_c).cast()
    }
    #[inline(always)]
    pub(crate) fn expansion_modes(&self) -> *mut i32 {
        &raw mut expand_mapmodes
    }
    #[inline(always)]
    pub(crate) fn expansion_abbreviation(&self) -> *mut bool {
        &raw mut expand_isabbrev
    }
    #[inline(always)]
    pub(crate) fn expansion_local(&self) -> *mut bool {
        &raw mut expand_buffer
    }
    #[inline(always)]
    pub(crate) fn no_abbreviation(&self) -> *mut bool {
        (&raw mut globals::no_abbr).cast()
    }
    #[inline(always)]
    pub(crate) fn message_column(&self) -> *const i32 {
        (&raw const globals::msg_col).cast()
    }
    #[inline(always)]
    pub(crate) fn message_silent(&self) -> *const i32 {
        (&raw const globals::msg_silent).cast()
    }
    #[inline(always)]
    pub(crate) fn verbose(&self) -> *const i64 {
        (&raw const globals::p_verbose).cast()
    }
    #[inline(always)]
    pub(crate) fn global_maps(&self) -> *mut *mut MapBlock {
        (&raw mut maphash).cast()
    }
    #[inline(always)]
    pub(crate) fn global_abbreviation(&self) -> *mut *mut MapBlock {
        &raw mut first_abbr
    }
    #[inline(always)]
    pub(crate) fn current_buffer(&self) -> *const *mut c_void {
        (&raw const globals::curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn language_array(&self) -> *mut GArray {
        &raw mut langmap_mapga
    }
    #[inline(always)]
    pub(crate) fn language_characters(&self) -> *mut u8 {
        (&raw mut globals::langmap_mapchar).cast()
    }
    #[inline(always)]
    pub(crate) fn language_option(&self) -> *const *mut u8 {
        (&raw const globals::p_langmap).cast()
    }
    #[inline(always)]
    pub(crate) fn arabic_shape(&self) -> *const i32 {
        (&raw const globals::p_arshape).cast()
    }
    #[inline(always)]
    pub(crate) fn terminal_bidi(&self) -> *const i32 {
        (&raw const globals::p_tbidi).cast()
    }
    #[inline(always)]
    pub(crate) fn grapheme_break(&self) -> crate::grapheme::Break {
        utf8proc_grapheme_break_stateful
    }
    #[inline(always)]
    pub(crate) fn invalid_argument(&self) -> *const u8 {
        (&raw const globals::e_invarg).cast()
    }
    #[inline(always)]
    pub(crate) fn no_mapping(&self) -> [*const u8; 2] {
        [E_NOMAP, E_NOABBR]
    }
    #[inline(always)]
    pub(crate) fn expression_host(&self) -> *const crate::value::expression::ExpressionHost {
        (&raw const reovim_expression_host).cast()
    }
    #[inline(always)]
    pub(crate) fn missing_entries(&self) -> *const u8 {
        E_MAPSET_ENTRIES_MISSING
    }
    #[inline(always)]
    pub(crate) fn buffers(&self) -> *const crate::input::buffer::BufferHost {
        &raw const crate::input::buffer::retired::reovim_input_buffer_host
    }
    #[inline(always)]
    pub(crate) fn expression_lock(&self) -> *mut i32 {
        (&raw mut globals::expr_map_lock).cast()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        (&raw mut globals::msg_row).cast()
    }
    #[inline(always)]
    pub(crate) fn api_exists_errors(&self) -> [*const u8; 4] {
        [
            E_MAPPING_EXISTS,
            E_ABBREVIATION_EXISTS,
            E_GLOBAL_MAPPING_EXISTS,
            E_GLOBAL_ABBREVIATION_EXISTS,
        ]
    }
    #[inline(always)]
    pub(crate) fn callback_present(&self) -> u64 {
        1 << KEYMAP_CALLBACK
    }
    #[inline(always)]
    pub(crate) fn description_present(&self) -> u64 {
        1 << KEYMAP_DESC
    }
    #[inline(always)]
    pub(crate) fn evaluation_messages(
        &self,
    ) -> *const crate::value::expression::evaluator::message::MessageHost {
        (&raw const reovim_message_host).cast()
    }
    #[inline(always)]
    pub(crate) fn dictionary_number_buffer(&self) -> *mut u8 {
        (&raw mut crate::value::typval_retired::reovim_dictionary_number_buffer).cast()
    }
    #[inline(always)]
    pub(crate) fn illegal_mode_format(&self) -> *const u8 {
        E_ILLEGAL_MAP_MODE
    }
}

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
                super::entry::reovim_mapping_ex(eap.cast(), $kind, core::ptr::null())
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
