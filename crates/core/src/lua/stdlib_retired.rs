//! Retired `lua/stdlib.c` (REOVIM_RUST_CORE): its C entry points (`nlua_str_utfindex`,
//! `nlua_str_byteindex`, `nlua_regex`, `nlua_getvar`, `nlua_setvar`,
//! `nlua_state_add_stdlib`, the variadic `nlua_push_errstr`), the `static` Lua C functions
//! the stdlib registers (and the `regex_meta` table naming four of them), the
//! `reovim_lua_stdlib_host` table and the `static` callbacks it named now live here. Every
//! scalar host field is the value of the original C initializer and every pointer names
//! the same object or function (checked by `tests/render_retired_lua_profile_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;
pub(super) use crate::api::incoming::{
    reovim_api_direct_api_clear_error, reovim_api_direct_dict_check_writable,
    reovim_api_indirect_reovim_lua_find_scope, reovim_api_indirect_reovim_std_try_enter,
    reovim_api_indirect_reovim_std_try_leave,
};
use crate::maps::pmap_get_int;
pub(super) use core::ffi::VaList;

pub(super) use super::super::base64::entry_luaopen_base64 as luaopen_base64;
pub(super) use super::super::spell::entry_luaopen_spell as luaopen_spell;
pub(super) use super::super::xdiff::entry_nlua_xdl_diff as nlua_xdl_diff;
pub(super) use crate::ex_eval::retired::c_aborting as aborting;
pub(super) use crate::startup::globals_retired::{
    buffer_handles, cmdmod, curbuf, g_min_log_level, window_handles,
};
pub(super) use crate::value::expression::evaluator::retired::hosts::reovim_expression_host;
pub(super) use crate::value::mbyte::retired::reovim_mbyte_host;
pub(super) use crate::value::window::eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;

pub(super) unsafe extern "C-unwind" fn get_globvar_dict() -> *mut Dict {
    unsafe { crate::value::expression::evaluator::vars::get_globvar_dict() }
}
pub(super) unsafe extern "C-unwind" fn get_vimvar_dict() -> *mut Dict {
    unsafe { crate::value::expression::evaluator::vars::retired::entry_get_vimvar_dict() }
}
pub(super) unsafe extern "C-unwind" fn before_set_vvar(
    name: *const u8,
    item: *mut DictItem,
    value: *mut Value,
    copy: bool,
    watched: bool,
    type_error: *mut bool,
) -> bool {
    unsafe {
        crate::value::expression::evaluator::vars::retired::entry_before_set_vvar(
            name, item, value, copy, watched, type_error,
        )
    }
}
pub(super) unsafe extern "C-unwind" fn script_autoload(
    name: *const u8,
    length: usize,
    reload: bool,
) -> bool {
    unsafe { crate::runtime::retired::c_script_autoload(name, length, reload) }
}
pub(super) unsafe extern "C-unwind" fn vim_regexec(
    regmatch: *mut Match,
    line: *mut u8,
    column: i32,
) -> bool {
    unsafe { crate::regex::entry_vim_regexec(regmatch.cast(), line.cast_const(), column) }
}
pub(super) unsafe extern "C-unwind" fn vim_regfree(program: *mut c_void) {
    unsafe { crate::regex::entry_vim_regfree(program.cast()) }
}
pub(super) unsafe extern "C-unwind" fn vim_regcomp(pattern: *const u8, flags: i32) -> *mut c_void {
    unsafe { crate::regex::entry_vim_regcomp(pattern, flags).cast() }
}
pub(super) unsafe extern "C-unwind" fn ml_get_buf(buffer: *mut c_void, line: i32) -> *mut u8 {
    unsafe { crate::storage::memline::native::ml_get_buf(buffer, line) }
}
pub(super) unsafe extern "C-unwind" fn ml_get_buf_len(buffer: *mut c_void, line: i32) -> i32 {
    unsafe { crate::storage::memline::native::ml_get_buf_len(buffer, line) }
}
#[allow(non_snake_case)]
pub(super) unsafe extern "C-unwind" fn foldUpdate(window: *mut c_void, top: i32, bottom: i32) {
    unsafe { crate::fold::retired::entry_foldUpdate(window, top, bottom) }
}
pub(super) unsafe extern "C-unwind" fn apply_cmdmod(modifiers: *mut c_void) {
    unsafe { crate::command::ex_docmd_retired::apply_cmdmod(modifiers.cast()) }
}
pub(super) unsafe extern "C-unwind" fn undo_cmdmod(modifiers: *mut c_void) {
    unsafe { crate::command::ex_docmd_retired::undo_cmdmod(modifiers.cast()) }
}
pub(super) unsafe extern "C-unwind" fn win_execute_before(
    saved: *mut c_void,
    window: *mut c_void,
    tab: *mut c_void,
) -> bool {
    unsafe { crate::value::window::eval_retired::win_execute_before(saved, window, tab) }
}
pub(super) unsafe extern "C-unwind" fn win_execute_after(saved: *mut c_void) {
    unsafe { crate::value::window::eval_retired::win_execute_after(saved) }
}
pub(super) unsafe extern "C-unwind" fn aucmd_prepbuf(saved: *mut c_void, buffer: *mut c_void) {
    unsafe { crate::autocmd::context::aucmd_prepbuf(saved.cast(), buffer) }
}
pub(super) unsafe extern "C-unwind" fn aucmd_restbuf(saved: *mut c_void) {
    unsafe { crate::autocmd::context::aucmd_restbuf(saved.cast()) }
}

// External C / LuaJIT / vendored library functions.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(super) fn strcasecmp(left: *const u8, right: *const u8) -> i32;
    pub(super) fn luaopen_mpack(state: *mut State) -> i32;
    pub(super) fn luaopen_lpeg(state: *mut State) -> i32;
    pub(super) fn lua_cjson_new(state: *mut State) -> i32;
    pub(super) fn lua_pushvfstring(
        state: *mut State,
        format: *const u8,
        args: VaList<'_>,
    ) -> *const u8;
}

/// `CMOD_SANDBOX`, `CMOD_SILENT`, `CMOD_ERRSILENT`, `CMOD_UNSILENT`, `CMOD_NOAUTOCMD`,
/// `CMOD_HIDE`, `CMOD_KEEPALT`, `CMOD_KEEPMARKS`, `CMOD_KEEPJUMPS`, `CMOD_LOCKMARKS`,
/// `CMOD_KEEPPATTERNS` (ex_cmds_defs.h).
pub(super) const MODIFIER_FLAGS: [i32; 11] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0100, 0x0200, 0x0400, 0x0800, 0x1000,
];
/// `RE_AUTO | RE_MAGIC | RE_STRICT | RE_NOBREAK` (regexp.h).
pub(super) const REGCOMP_FLAGS: i32 = 8 | 1 | 4 | 16;
/// `TryState` storage for `TRY_WRAP` (`sizeof(TryState)` is 40, alignment 8).
#[repr(C, align(16))]
struct TryStorage([u8; 512]);

pub(super) const HOST: *const StdlibHost = &raw const reovim_lua_stdlib_host;

// `static` C callbacks of the retired file, ported one to one. The callbacks that only
// forwarded to one function of the same signature (`STRICMP`, which is `strcasecmp` here,
// `apply_cmdmod`, `undo_cmdmod`, `win_execute_before`/`after`, `aucmd_prepbuf`/`restbuf`)
// are replaced by that function in the table.
pub(super) unsafe extern "C-unwind" fn reovim_lua_std_buffer(handle: i32) -> *mut c_void {
    unsafe { pmap_get_int((&raw mut buffer_handles).cast(), handle) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_std_window(handle: i32) -> *mut c_void {
    unsafe { pmap_get_int((&raw mut window_handles).cast(), handle) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_std_push_error(
    state: *mut State,
    format: *const u8,
    text: *const u8,
) {
    unsafe { entry_nlua_push_errstr(state, format, text) }
}
pub(super) unsafe extern "C-unwind" fn reovim_lua_std_regcomp(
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
pub(super) unsafe extern "C-unwind" fn reovim_lua_std_push_vformat(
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
        pub(super) unsafe extern "C-unwind" fn $port(state: *mut State) -> i32 {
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
#[allow(dead_code)]
pub unsafe extern "C-unwind" fn entry_nlua_state_add_stdlib(state: *mut State, is_thread: bool) {
    unsafe { reovim_lua_std_add_stdlib(state, is_thread, HOST) }
}

/// `void nlua_push_errstr(lua_State *L, const char *fmt, ...)`: like `luaL_error`, but
/// allows cleanup.
///
/// # Safety
/// Retains the original `lua/stdlib.c` entry point contract.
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
pub static reovim_lua_stdlib_host: StdlibHost = StdlibHost(0);

#[allow(dead_code)]
#[repr(transparent)]
pub struct Address(*const ());
unsafe impl Sync for Address {}
/// The ported `static` callbacks and Lua C functions, in the order the verify test expects.
#[allow(dead_code)]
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
