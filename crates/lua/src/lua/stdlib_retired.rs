//! Retired `lua/stdlib.c` (REOVIM_RUST_CORE): its C entry points (`nlua_str_utfindex`,
//! `nlua_str_byteindex`, `nlua_regex`, `nlua_getvar`, `nlua_setvar`,
//! the variadic `nlua_push_errstr`), the `static` Lua C functions
//! the stdlib registers (and the `regex_meta` table naming four of them), and the
//! `static` callbacks live here.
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

// External C / LuaJIT / vendored library functions.
pub(super) use crate::ffi::luajit::lua_pushvfstring;
pub(super) use crate::mpack::lua::luaopen_mpack;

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
    // SAFETY: `TryStorage` satisfies `TryState` size/alignment and `text`/`error` are caller-validated.
    unsafe {
        let mut state = core::mem::MaybeUninit::<TryStorage>::uninit();
        reovim_api_indirect_reovim_std_try_enter(state.as_mut_ptr().cast());
        let result = crate::regex::entry_vim_regcomp(text, REGCOMP_FLAGS).cast();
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
            unsafe { $target(state) }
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
            unsafe { $target(state) }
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
    // SAFETY: `state` and `format` satisfy the Lua/printf contract for `reovim_lua_std_push_error_va`.
    unsafe { reovim_lua_std_push_error_va(state, format, (&raw mut args).cast()) }
}

/// `static struct luaL_Reg regex_meta[]`.
#[repr(C)]
pub struct Reg {
    name: *const u8,
    function: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}
unsafe impl Sync for Reg {}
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
