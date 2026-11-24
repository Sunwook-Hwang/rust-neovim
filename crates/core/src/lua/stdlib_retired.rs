//! Retired `lua/stdlib.c` (REOVIM_RUST_CORE): its C entry points (`nlua_str_utfindex`,
//! `nlua_str_byteindex`, `nlua_regex`, `nlua_getvar`, `nlua_setvar`,
//! `nlua_state_add_stdlib`, the variadic `nlua_push_errstr`), the `static` Lua C functions
//! the stdlib registers (and the `regex_meta` table naming four of them), the
//! `reovim_lua_stdlib_host` table and the `static` callbacks it named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/render_retired_lua_profile_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;
use crate::api::incoming::{
    reovim_api_direct_api_clear_error, reovim_api_direct_dict_check_writable,
    reovim_api_indirect_reovim_lua_find_scope, reovim_api_indirect_reovim_std_try_enter,
    reovim_api_indirect_reovim_std_try_leave,
};
use crate::maps::{Map, pmap_get_int};
use core::ffi::VaList;

// C functions and globals the table and the callbacks name.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn get_globvar_dict() -> *mut Dict;
    fn get_vimvar_dict() -> *mut Dict;
    fn before_set_vvar(
        name: *const u8,
        item: *mut DictItem,
        value: *mut Value,
        copy: bool,
        watched: bool,
        type_error: *mut bool,
    ) -> bool;
    fn script_autoload(name: *const u8, length: usize, reload: bool) -> bool;
    fn aborting() -> bool;
    fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    fn vim_regexec(regmatch: *mut Match, line: *mut u8, column: i32) -> bool;
    fn vim_regfree(program: *mut c_void);
    fn vim_regcomp(pattern: *const u8, flags: i32) -> *mut c_void;
    fn ml_get_buf(buffer: *mut c_void, line: i32) -> *mut u8;
    fn ml_get_buf_len(buffer: *mut c_void, line: i32) -> i32;
    fn foldUpdate(window: *mut c_void, top: i32, bottom: i32);
    fn apply_cmdmod(modifiers: *mut c_void);
    fn undo_cmdmod(modifiers: *mut c_void);
    fn win_execute_before(saved: *mut c_void, window: *mut c_void, tab: *mut c_void) -> bool;
    fn win_execute_after(saved: *mut c_void);
    fn aucmd_prepbuf(saved: *mut c_void, buffer: *mut c_void);
    fn aucmd_restbuf(saved: *mut c_void);
    fn luaopen_spell(state: *mut State) -> i32;
    fn luaopen_base64(state: *mut State) -> i32;
    fn luaopen_mpack(state: *mut State) -> i32;
    fn luaopen_lpeg(state: *mut State) -> i32;
    fn nlua_xdl_diff(state: *mut State) -> i32;
    fn lua_cjson_new(state: *mut State) -> i32;
    fn lua_pushvfstring(state: *mut State, format: *const u8, args: VaList<'_>) -> *const u8;
    fn nlua_push_errstr(state: *mut State, format: *const u8, ...);
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_expression_host: crate::value::expression::ExpressionHost;
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
    static mut curbuf: *mut c_void;
    /// `cmdmod_T cmdmod` (globals.h).
    static mut cmdmod: u8;
    static mut g_min_log_level: i32;
    static mut buffer_handles: Map;
    static mut window_handles: Map;
}

/// `offsetof(buf_T, b_vars)`, `offsetof(win_T, w_vars)`, `offsetof(tabpage_T, tp_vars)`.
const BUFFER_VARS: usize = 11160;
const WINDOW_VARS: usize = 4152;
const TAB_VARS: usize = 216;
/// `offsetof(buf_T, b_ml.ml_mfp)`, `offsetof(buf_T, b_ml.ml_line_count)`.
const BUFFER_FILE: usize = 16;
const BUFFER_LINES: usize = 8;
/// `sizeof(cmdmod)`, `offsetof(cmdmod_T, cmod_flags)`.
const COMMAND_SIZE: usize = 248;
const FLAGS_OFFSET: usize = 0;
/// `CMOD_SANDBOX`, `CMOD_SILENT`, `CMOD_ERRSILENT`, `CMOD_UNSILENT`, `CMOD_NOAUTOCMD`,
/// `CMOD_HIDE`, `CMOD_KEEPALT`, `CMOD_KEEPMARKS`, `CMOD_KEEPJUMPS`, `CMOD_LOCKMARKS`,
/// `CMOD_KEEPPATTERNS` (ex_cmds_defs.h).
const MODIFIER_FLAGS: [i32; 11] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000,
];
/// `RE_AUTO | RE_MAGIC | RE_STRICT | RE_NOBREAK` (regexp.h).
const REGCOMP_FLAGS: i32 = 8 | 1 | 4 | 16;
/// `TryState` storage for `TRY_WRAP` (`sizeof(TryState)` is 40, alignment 8).
#[repr(C, align(16))]
struct TryStorage([u8; 512]);

const HOST: *const StdlibHost = &raw const reovim_lua_stdlib_host;

// `static` C callbacks of the retired file, ported one to one. The callbacks that only
// forwarded to one function of the same signature (`STRICMP`, which is `strcasecmp` here,
// `apply_cmdmod`, `undo_cmdmod`, `win_execute_before`/`after`, `aucmd_prepbuf`/`restbuf`)
// are replaced by that function in the table.
unsafe extern "C-unwind" fn reovim_lua_std_buffer(handle: i32) -> *mut c_void {
    unsafe { pmap_get_int(&raw mut buffer_handles, handle) }
}
unsafe extern "C-unwind" fn reovim_lua_std_window(handle: i32) -> *mut c_void {
    unsafe { pmap_get_int(&raw mut window_handles, handle) }
}
unsafe extern "C-unwind" fn reovim_lua_std_push_error(
    state: *mut State,
    format: *const u8,
    text: *const u8,
) {
    unsafe { nlua_push_errstr(state, format, text) }
}
unsafe extern "C-unwind" fn reovim_lua_std_regcomp(
    text: *const u8,
    error: *mut ApiError,
) -> *mut c_void {
    unsafe {
        let mut state = core::mem::MaybeUninit::<TryStorage>::uninit();
        reovim_api_indirect_reovim_std_try_enter(state.as_mut_ptr().cast());
        let result = vim_regcomp(text, REGCOMP_FLAGS);
        reovim_api_indirect_reovim_std_try_leave(state.as_mut_ptr().cast(), error);
        result
    }
}
unsafe extern "C-unwind" fn reovim_lua_std_push_vformat(
    state: *mut State,
    format: *const u8,
    args: *mut c_void,
) {
    unsafe {
        lua_pushvfstring(state, format, args.cast::<VaList<'_>>().read());
    }
}

// `static` Lua C functions of the retired file; each forwards to its Rust owner.
macro_rules! lua_function {
    ($port:ident, $target:ident) => {
        unsafe extern "C-unwind" fn $port(state: *mut State) -> i32 {
            unsafe { $target(state, HOST) }
        }
    };
}
lua_function!(regex_gc, reovim_lua_std_regex_gc);
lua_function!(regex_tostring, reovim_lua_std_regex_tostring);
lua_function!(regex_match_str, reovim_lua_std_regex_str);
lua_function!(regex_match_line, reovim_lua_std_regex_line);
lua_function!(nlua_str_utf_pos, reovim_lua_std_utfpos);
lua_function!(nlua_str_utf_start, reovim_lua_std_utfstart);
lua_function!(nlua_str_utf_end, reovim_lua_std_utfend);
lua_function!(nlua_stricmp, reovim_lua_std_stricmp);
lua_function!(nlua_iconv, reovim_lua_std_iconv);
lua_function!(nlua_foldupdate, reovim_lua_std_fold);
lua_function!(nlua_with, reovim_lua_std_with);

// Exported C entry points of the retired file.
macro_rules! entry {
    ($name:literal, $port:ident, $target:ident) => {
        /// # Safety
        /// Retains the original `lua/stdlib.c` entry point contract.
        #[unsafe(export_name = $name)]
        pub unsafe extern "C-unwind" fn $port(state: *mut State) -> i32 {
            unsafe { $target(state, HOST) }
        }
    };
}
entry!(
    "nlua_str_utfindex",
    entry_nlua_str_utfindex,
    reovim_lua_std_utfindex
);
entry!(
    "nlua_str_byteindex",
    entry_nlua_str_byteindex,
    reovim_lua_std_byteindex
);
entry!("nlua_regex", entry_nlua_regex, reovim_lua_std_regex);
entry!("nlua_setvar", entry_nlua_setvar, reovim_lua_std_setvar);
entry!("nlua_getvar", entry_nlua_getvar, reovim_lua_std_getvar);

/// # Safety
/// Retains the original `lua/stdlib.c` entry point contract.
#[unsafe(export_name = "nlua_state_add_stdlib")]
pub unsafe extern "C-unwind" fn entry_nlua_state_add_stdlib(state: *mut State, is_thread: bool) {
    unsafe { reovim_lua_std_add_stdlib(state, is_thread, HOST) }
}

/// `void nlua_push_errstr(lua_State *L, const char *fmt, ...)`: like `luaL_error`, but
/// allows cleanup.
///
/// # Safety
/// Retains the original `lua/stdlib.c` entry point contract.
#[unsafe(export_name = "nlua_push_errstr")]
pub unsafe extern "C" fn entry_nlua_push_errstr(
    state: *mut State,
    format: *const u8,
    mut args: ...
) {
    unsafe { reovim_lua_std_push_error_va(state, format, (&raw mut args).cast(), HOST) }
}

/// `static struct luaL_Reg regex_meta[]`.
#[repr(C)]
pub struct Reg {
    name: *const u8,
    function: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}
unsafe impl Sync for Reg {}
#[unsafe(no_mangle)]
pub static reovim_lua_stdlib_regex_meta: [Reg; 5] = [
    Reg {
        name: c"__gc".as_ptr().cast(),
        function: Some(regex_gc),
    },
    Reg {
        name: c"__tostring".as_ptr().cast(),
        function: Some(regex_tostring),
    },
    Reg {
        name: c"match_str".as_ptr().cast(),
        function: Some(regex_match_str),
    },
    Reg {
        name: c"match_line".as_ptr().cast(),
        function: Some(regex_match_line),
    },
    Reg {
        name: core::ptr::null(),
        function: None,
    },
];

unsafe impl Sync for StdlibHost {}

#[unsafe(no_mangle)]
pub static reovim_lua_stdlib_host: StdlibHost = StdlibHost {
    window_owner: &raw const reovim_window_host,
    converter: &raw const super::super::converter_retired::reovim_lua_converter_host,
    expression: &raw const reovim_expression_host,
    global_dict: get_globvar_dict,
    vim_dict: get_vimvar_dict,
    find_scope: reovim_api_indirect_reovim_lua_find_scope,
    buffer_vars: BUFFER_VARS,
    window_vars: WINDOW_VARS,
    tab_vars: TAB_VARS,
    push_error: reovim_lua_std_push_error,
    clear_error: reovim_api_direct_api_clear_error,
    writable: reovim_api_direct_dict_check_writable,
    before_vvar: before_set_vvar,
    autoload: script_autoload,
    aborting,
    string_compare: strcasecmp,
    regexec: vim_regexec,
    regfree: vim_regfree,
    regcomp: reovim_lua_std_regcomp,
    buffer: reovim_lua_std_buffer,
    current_buffer: &raw mut curbuf,
    buffer_file: BUFFER_FILE,
    buffer_lines: BUFFER_LINES,
    line: ml_get_buf,
    line_length: ml_get_buf_len,
    window: reovim_lua_std_window,
    fold: foldUpdate,
    mbyte: &raw const reovim_mbyte_host,
    command_modifiers: (&raw mut cmdmod).cast(),
    command_size: COMMAND_SIZE,
    flags_offset: FLAGS_OFFSET,
    minimum_log_level: &raw mut g_min_log_level,
    modifier_flags: MODIFIER_FLAGS,
    apply_modifiers: apply_cmdmod,
    undo_modifiers: undo_cmdmod,
    try_enter: reovim_api_indirect_reovim_std_try_enter,
    try_leave: reovim_api_indirect_reovim_std_try_leave,
    window_before: win_execute_before,
    window_after: win_execute_after,
    buffer_before: aucmd_prepbuf,
    buffer_after: aucmd_restbuf,
    internal_functions: [
        entry_nlua_getvar,
        entry_nlua_setvar,
        nlua_foldupdate,
        nlua_with,
    ],
    public_functions: [
        nlua_stricmp,
        entry_nlua_str_utfindex,
        entry_nlua_str_byteindex,
        nlua_str_utf_pos,
        nlua_str_utf_start,
        nlua_str_utf_end,
        entry_nlua_regex,
        nlua_iconv,
    ],
    regex_meta: (&raw const reovim_lua_stdlib_regex_meta).cast(),
    open_spell: luaopen_spell,
    open_base64: luaopen_base64,
    open_mpack: luaopen_mpack,
    open_lpeg: luaopen_lpeg,
    diff: nlua_xdl_diff,
    new_json: lua_cjson_new,
    // NVIM_VENDOR_BIT is not defined (LuaJIT ships `bit`).
    open_bit: None,
    vendor_bit: false,
    push_vformat: reovim_lua_std_push_vformat,
};

#[repr(transparent)]
pub struct Address(*const ());
unsafe impl Sync for Address {}
/// The ported `static` callbacks and Lua C functions, in the order the verify test expects.
#[unsafe(no_mangle)]
pub static reovim_lua_stdlib_native_callbacks: [Address; 16] = [
    Address(reovim_lua_std_buffer as *const ()),
    Address(reovim_lua_std_window as *const ()),
    Address(reovim_lua_std_push_error as *const ()),
    Address(reovim_lua_std_regcomp as *const ()),
    Address(reovim_lua_std_push_vformat as *const ()),
    Address(regex_gc as *const ()),
    Address(regex_tostring as *const ()),
    Address(regex_match_str as *const ()),
    Address(regex_match_line as *const ()),
    Address(nlua_str_utf_pos as *const ()),
    Address(nlua_str_utf_start as *const ()),
    Address(nlua_str_utf_end as *const ()),
    Address(nlua_stricmp as *const ()),
    Address(nlua_iconv as *const ()),
    Address(nlua_foldupdate as *const ()),
    Address(nlua_with as *const ()),
];
/// The constants the ported callbacks use: `RE_AUTO|RE_MAGIC|RE_STRICT|RE_NOBREAK`, the
/// `TryState` storage size and alignment.
#[unsafe(no_mangle)]
pub static reovim_lua_stdlib_native_constants: [usize; 3] = [
    REGCOMP_FLAGS as usize,
    size_of::<TryStorage>(),
    align_of::<TryStorage>(),
];
