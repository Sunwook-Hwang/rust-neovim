//! Retired `lua/api_wrappers.c` (REOVIM_RUST_CORE): all generated `nlua_api_*` Lua C API
//! wrappers and the `nlua_add_api_functions` registration entry point.
#![allow(
    non_upper_case_globals,
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    clippy::missing_safety_doc
)]

use super::{
    State,
    converter_retired::{
        entry_nlua_pop_array as nlua_pop_Array, entry_nlua_pop_boolean as nlua_pop_Boolean,
        entry_nlua_pop_dict as nlua_pop_Dict, entry_nlua_pop_float as nlua_pop_Float,
        entry_nlua_pop_handle as nlua_pop_handle, entry_nlua_pop_integer as nlua_pop_Integer,
        entry_nlua_pop_luaref as nlua_pop_LuaRef, entry_nlua_pop_object as nlua_pop_Object,
        entry_nlua_pop_string as nlua_pop_String, entry_nlua_push_array as nlua_push_Array,
        entry_nlua_push_dict as nlua_push_Dict, entry_nlua_push_float as nlua_push_Float,
        entry_nlua_push_object as nlua_push_Object,
    },
};
use crate::ffi::luajit::{
    lua_concat, lua_createtable, lua_error, lua_gettop, lua_pushboolean, lua_pushcclosure,
    lua_pushlstring, lua_pushnumber, lua_pushstring, lua_setfield, lua_settop, lua_toboolean,
    lua_tolstring, lua_tonumber, lua_type, luaL_error, luaL_where,
};
use crate::lua::converter::executor::retired::active_lstate;
use crate::{
    allocation::Arena,
    api::{
        dispatch_retired::*,
        helpers::{
            Hash, Key, api_clear_error, api_free_dict, api_free_object, api_free_string,
            entry_api_free_array as api_free_array,
            entry_api_luarefs_free_dict as api_luarefs_free_dict,
            entry_api_luarefs_free_object as api_luarefs_free_object,
            entry_api_set_error as api_set_error,
        },
    },
    command::ex_docmd_retired::expr_map_locked,
    completion::ex_getln_retired::{
        c_get_text_locked_msg as get_text_locked_msg, c_text_locked as text_locked,
    },
    decoration::{ApiArray, ApiDict, ApiError, ApiObject, ApiString},
    startup::globals_retired::{e_fast_api_disabled, e_textlock, textlock},
};
use core::ffi::c_void;

const LUA_INTERNAL_CALL: u64 = (1u64 << 63) + 1;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;

#[inline(always)]
unsafe fn nlua_is_deferred_safe() -> bool {
    // SAFETY: `in_fast_callback` is a main-thread static i32 initialized for the editor lifetime.
    unsafe {
        *(&raw const crate::lua::converter::executor::retired::in_fast_callback).cast::<i32>() == 0
    }
}

#[inline(always)]
unsafe fn api_free_luaref(reference: i32) {
    // SAFETY: Main-thread Lua runtime host is initialized for the lifetime of the editor.
    unsafe { super::executor::reovim_lua_free_ref(reference, crate::host_tables::lua_runtime()) }
}

#[inline(always)]
unsafe fn api_luarefs_free_keydict(value: *mut c_void, table: *mut Key) {
    // SAFETY: Caller passes a valid initialized KeyDict pointer and matching static Key table.
    unsafe { crate::api::helpers::entry_api_luarefs_free_keydict(value, table.cast_const()) }
}

#[inline(always)]
unsafe fn arena_finish(arena: *mut Arena) -> *mut c_void {
    // SAFETY: `arena` is a valid stack-owned `Arena` for this API call.
    unsafe {
        crate::allocation::reovim_arena_finish(arena, crate::api::helpers::helpers_hf::allocation())
            .cast()
    }
}

#[inline(always)]
unsafe fn arena_mem_free(mem: *mut c_void) {
    // SAFETY: `mem` is a block chain returned by `arena_finish`.
    unsafe {
        crate::allocation::reovim_arena_mem_free(
            mem.cast(),
            crate::api::helpers::helpers_hf::allocation(),
        )
    }
}

#[inline(always)]
unsafe fn nlua_pop_keydict(
    state: *mut State,
    output: *mut c_void,
    lookup: Hash,
    err_param: *mut *mut u8,
    arena: *mut Arena,
    err: *mut ApiError,
) {
    // SAFETY: Valid Lua state, zeroed KeyDict output buffer, static lookup fn, Arena, and ApiError.
    unsafe {
        super::converter_retired::entry_nlua_pop_keydict(
            state,
            output,
            core::mem::transmute::<Hash, super::FieldLookup>(lookup),
            err_param,
            arena,
            err,
        )
    }
}

#[inline(always)]
unsafe fn nlua_push_keydict(state: *mut State, value: *mut c_void, table: *mut Key) {
    // SAFETY: Valid Lua state, initialized KeyDict, and matching static Key table.
    unsafe { super::converter_retired::entry_nlua_push_keydict(state, value, table.cast()) }
}

// Direct inline scalar pushers (avoid 2 extra cross-module calls per return value).
#[inline(always)]
unsafe fn nlua_push_Integer(state: *mut State, number: i64, _flags: i32) {
    // SAFETY: `state` is a valid LuaJIT state.
    unsafe { lua_pushnumber(state, number as f64) };
}

#[inline(always)]
unsafe fn nlua_push_Boolean(state: *mut State, value: bool, _flags: i32) {
    // SAFETY: `state` is a valid LuaJIT state.
    unsafe { lua_pushboolean(state, i32::from(value)) };
}

#[inline(always)]
unsafe fn nlua_push_handle(state: *mut State, item: i32, _flags: i32) {
    // SAFETY: `state` is a valid LuaJIT state.
    unsafe { lua_pushnumber(state, f64::from(item)) };
}

#[inline(always)]
unsafe fn nlua_push_String(state: *mut State, text: ApiString, _flags: i32) {
    // SAFETY: `state` is a valid LuaJIT state and `text.data` is valid for `text.size` bytes when non-empty.
    unsafe {
        lua_pushlstring(
            state,
            if text.size == 0 {
                c"".as_ptr().cast()
            } else {
                text.data
            },
            text.size,
        );
    }
}

#[cold]
#[inline(never)]
unsafe fn nlua_conv_err_cold(err: *mut ApiError, kind: i32, msg: *const u8) {
    // SAFETY: `err` is a valid ApiError pointer and `msg` is a static NUL-terminated C string.
    unsafe {
        crate::api::incoming::reovim_api_indirect_reovim_lua_conversion_error(err, kind, msg);
    }
}

// Direct stack-index readers: zero `lua_pop` calls and zero `arena_memdupz` copies.
// Stack slots `1..=nargs` remain GC-rooted on the active C call frame until return.
#[inline(always)]
unsafe fn nlua_read_handle(state: *mut State, idx: i32, err: *mut ApiError) -> i32 {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    unsafe {
        if lua_type(state, idx) != LUA_TNUMBER {
            nlua_conv_err_cold(err, 1, c"Expected Lua number".as_ptr().cast());
            return -1;
        }
        lua_tonumber(state, idx) as i32
    }
}

#[inline(always)]
unsafe fn nlua_read_Integer(state: *mut State, idx: i32, err: *mut ApiError) -> i64 {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    unsafe {
        if lua_type(state, idx) != LUA_TNUMBER {
            nlua_conv_err_cold(err, 1, c"Expected Lua number".as_ptr().cast());
            return 0;
        }
        let number = lua_tonumber(state, idx);
        if number > i64::MAX as f64
            || number < (i64::MIN as f64)
            || (number as i64) as f64 != number
        {
            nlua_conv_err_cold(err, 0, c"Number is not integral".as_ptr().cast());
            0
        } else {
            number as i64
        }
    }
}

#[inline(always)]
unsafe fn nlua_read_Boolean(state: *mut State, idx: i32) -> bool {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    unsafe { lua_toboolean(state, idx) != 0 }
}

#[inline(always)]
unsafe fn nlua_read_Float(state: *mut State, idx: i32, err: *mut ApiError) -> f64 {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    unsafe {
        if lua_type(state, idx) != LUA_TNUMBER {
            nlua_conv_err_cold(err, 1, c"Expected Lua number".as_ptr().cast());
            return 0.0;
        }
        lua_tonumber(state, idx)
    }
}

#[inline(always)]
unsafe fn nlua_read_String(state: *mut State, idx: i32, err: *mut ApiError) -> ApiString {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    // Lua strings are NUL-terminated and GC-rooted in slot `idx` for the entire C call.
    unsafe {
        if lua_type(state, idx) != LUA_TSTRING {
            nlua_conv_err_cold(err, 1, c"Expected Lua string".as_ptr().cast());
            return ApiString {
                data: core::ptr::null_mut(),
                size: 0,
            };
        }
        let mut size = 0;
        let text = lua_tolstring(state, idx, &mut size);
        ApiString {
            data: text.cast_mut(),
            size,
        }
    }
}

#[cold]
#[inline(never)]
unsafe fn nlua_api_prologue_wrong_argc(nargs: i32, err: *mut ApiError) -> bool {
    // SAFETY: `err` is a valid ApiError pointer.
    unsafe {
        let fmt = if nargs == 1 {
            c"Expected %d argument"
        } else {
            c"Expected %d arguments"
        };
        api_set_error(err, 1, fmt.as_ptr().cast(), nargs);
    }
    false
}

#[cold]
#[inline(never)]
unsafe fn nlua_api_prologue_flags_slow(
    lstate: *mut State,
    api_name: *const u8,
    flags: u8,
    err: *mut ApiError,
) -> bool {
    // SAFETY: Valid Lua state, static NUL-terminated `api_name`, and valid `ApiError` pointer.
    unsafe {
        if (flags & 1) != 0 && !nlua_is_deferred_safe() {
            luaL_error(
                lstate,
                (&raw const e_fast_api_disabled).cast::<u8>(),
                api_name,
            );
        }
        if (flags & 2) != 0 && text_locked() {
            api_set_error(err, 0, c"%s".as_ptr().cast(), get_text_locked_msg());
            return false;
        } else if (flags & 4) != 0
            && (*(&raw const textlock).cast::<i32>() != 0 || expr_map_locked())
        {
            api_set_error(
                err,
                0,
                c"%s".as_ptr().cast(),
                (&raw const e_textlock).cast::<u8>(),
            );
            return false;
        }
    }
    true
}

#[inline(always)]
unsafe fn nlua_api_prologue(
    lstate: *mut State,
    nargs: i32,
    api_name: *const u8,
    flags: u8,
    err: *mut ApiError,
) -> bool {
    // SAFETY: Called from generated `nlua_api_*` wrappers on the main editor thread with valid
    // Lua state, `ApiError` pointer, and static NUL-terminated `api_name`.
    unsafe {
        if lua_gettop(lstate) != nargs {
            return nlua_api_prologue_wrong_argc(nargs, err);
        }
        if flags != 0 {
            if (flags & 1) != 0 && !nlua_is_deferred_safe() {
                return nlua_api_prologue_flags_slow(lstate, api_name, flags, err);
            }
            if (flags & 6) != 0 {
                return nlua_api_prologue_flags_slow(lstate, api_name, flags, err);
            }
        }
    }
    true
}

#[cold]
#[inline(never)]
unsafe fn nlua_api_error_cold(lstate: *mut State, err: *mut ApiError, err_param: *const u8) -> i32 {
    // SAFETY: Valid Lua state, `ApiError` with `kind != -1`, and optional static `err_param`.
    unsafe {
        luaL_where(lstate, 1);
        if !err_param.is_null() {
            lua_pushstring(lstate, c"Invalid '".as_ptr().cast());
            lua_pushstring(lstate, err_param);
            lua_pushstring(lstate, c"': ".as_ptr().cast());
        }
        lua_pushstring(lstate, (*err).message);
        api_clear_error(err);
        lua_concat(lstate, if !err_param.is_null() { 5 } else { 2 });
        lua_error(lstate)
    }
}

#[inline(always)]
unsafe fn nlua_api_finish(
    lstate: *mut State,
    arena: *mut Arena,
    err: *mut ApiError,
    err_param: *const u8,
    ret_count: i32,
) -> i32 {
    // SAFETY: Called at the end of generated `nlua_api_*` wrappers with valid Lua state,
    // per-call `Arena`, `ApiError`, and optional static NUL-terminated `err_param`.
    unsafe {
        if !(*arena).block.is_null() {
            arena_mem_free(arena_finish(arena));
        }
        if (*err).kind != -1 {
            return nlua_api_error_cold(lstate, err, err_param);
        }
        ret_count
    }
}

struct LuaRtpCtx {
    lstate: *mut State,
    idx: i32,
}

unsafe extern "C" fn push_rtp_lua_cb(
    n: i32,
    names: *mut *mut u8,
    _all: bool,
    data: *mut c_void,
) -> bool {
    // SAFETY: `data` points to stack-owned `LuaRtpCtx` with a Lua table on top of `lstate`,
    // and `names` points to `n` valid NUL-terminated C strings.
    unsafe {
        let ctx = &mut *data.cast::<LuaRtpCtx>();
        for i in 0..n {
            let s = *names.add(i as usize);
            let len = core::ffi::CStr::from_ptr(s.cast()).count_bytes();
            lua_pushlstring(ctx.lstate, s, len);
            crate::ffi::luajit::lua_rawseti(ctx.lstate, -2, ctx.idx);
            ctx.idx += 1;
        }
        false
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_list_runtime_paths(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_list_runtime_paths()` (zero Arena/ApiArray).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            0,
            c"nvim_list_runtime_paths".as_ptr().cast(),
            1,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        lua_createtable(lstate, 16, 0);
        let mut ctx = LuaRtpCtx { lstate, idx: 1 };
        let save_active_lstate = active_lstate;
        active_lstate = lstate;
        reovim_ui::api::vim::for_each_runtime_path(
            push_rtp_lua_cb,
            (&raw mut ctx).cast(),
            &mut err,
        );
        active_lstate = save_active_lstate;
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        1
    }
}

unsafe fn try_parse_augroup_opts(
    lstate: *mut State,
    opts_idx: i32,
    opts: &mut reovim_ui::api::autocmd::GroupOptions,
) -> bool {
    const LUA_TBOOLEAN: i32 = 1;
    const LUA_TTABLE: i32 = 5;
    // SAFETY: `lstate` is a valid LuaJIT state and `opts_idx` is a valid stack slot.
    unsafe {
        if lua_type(lstate, opts_idx) != LUA_TTABLE {
            return false;
        }
        *opts = reovim_ui::api::autocmd::GroupOptions {
            present: 0,
            clear: false,
        };
        crate::ffi::luajit::lua_pushnil(lstate);
        while crate::ffi::luajit::lua_next(lstate, opts_idx) != 0 {
            if lua_type(lstate, -2) == LUA_TSTRING && lua_type(lstate, -1) == LUA_TBOOLEAN {
                let mut klen = 0usize;
                let kptr = lua_tolstring(lstate, -2, &mut klen);
                if core::slice::from_raw_parts(kptr, klen) == b"clear" {
                    opts.present |= reovim_ui::api::keydict_masks::create_augroup::BIT_CLEAR;
                    opts.clear = lua_toboolean(lstate, -1) != 0;
                    lua_settop(lstate, -2);
                    continue;
                }
            }
            lua_settop(lstate, opts_idx);
            return false;
        }
        true
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_create_augroup(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_create_augroup(name, opts)` (zero Arena).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            2,
            c"nvim_create_augroup".as_ptr().cast(),
            1,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let mut opts = reovim_ui::api::autocmd::GroupOptions {
            present: 0,
            clear: false,
        };
        if lua_type(lstate, 1) == LUA_TSTRING && try_parse_augroup_opts(lstate, 2, &mut opts) {
            let mut len = 0usize;
            let ptr = lua_tolstring(lstate, 1, &mut len);
            let save_active_lstate = active_lstate;
            active_lstate = lstate;
            let ret = reovim_ui::api::autocmd::entry_nvim_create_augroup(
                LUA_INTERNAL_CALL,
                ApiString {
                    data: ptr.cast_mut(),
                    size: len,
                },
                &opts,
                &mut err,
            );
            active_lstate = save_active_lstate;
            if err.kind != -1 {
                return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
            }
            lua_pushnumber(lstate, ret as f64);
            return 1;
        }
        let mut arena = Arena {
            block: core::ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut err_param: *const u8 = core::ptr::null();
        let mut arg2: KeyDict_create_augroup = core::mem::zeroed();
        'call: {
            nlua_pop_keydict(
                lstate,
                (&raw mut arg2).cast(),
                KeyDict_create_augroup_get_field,
                (&raw mut err_param).cast(),
                &mut arena,
                &mut err,
            );
            if err.kind != -1 {
                break 'call;
            }
            let arg1 = nlua_pop_String(lstate, &mut arena, &mut err);
            if err.kind != -1 {
                err_param = c"name".as_ptr().cast();
                break 'call;
            }
            let save_active_lstate = active_lstate;
            active_lstate = lstate;
            let ret = reovim_ui::api::autocmd::entry_nvim_create_augroup(
                LUA_INTERNAL_CALL,
                arg1,
                (&raw const arg2).cast(),
                &mut err,
            );
            lua_pushnumber(lstate, ret as f64);
            active_lstate = save_active_lstate;
        }
        nlua_api_finish(lstate, &mut arena, &mut err, err_param, 1)
    }
}

const LUA_TBOOLEAN: i32 = 1;
const LUA_TTABLE: i32 = 5;

unsafe extern "C-unwind" fn nlua_api_nvim_get_mode(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_get_mode()` (zero Arena/ApiDict).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(lstate, 0, c"nvim_get_mode".as_ptr().cast(), 0, &mut err) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let mut text = [0u8; 8];
        reovim_edit::input::state::reovim_get_mode(
            text.as_mut_ptr(),
            reovim_edit::input::hosts::state(),
        );
        let blocking = reovim_edit::input::os::reovim_input_blocking(core::ptr::null());
        lua_createtable(lstate, 0, 2);
        lua_pushlstring(lstate, b"mode".as_ptr(), 4);
        lua_pushstring(lstate, text.as_ptr());
        crate::ffi::luajit::lua_rawset(lstate, -3);
        lua_pushlstring(lstate, b"blocking".as_ptr(), 8);
        lua_pushboolean(lstate, i32::from(blocking));
        crate::ffi::luajit::lua_rawset(lstate, -3);
        1
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_list_bufs(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_list_bufs()` (single-pass, zero Arena/ApiArray).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(lstate, 0, c"nvim_list_bufs".as_ptr().cast(), 1, &mut err) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let w = &*(&raw const reovim_state::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        lua_createtable(lstate, 8, 0);
        let mut idx: i32 = 1;
        let mut b = *w.first_buffer();
        while !b.is_null() {
            let handle = *b.cast::<i32>();
            lua_pushnumber(lstate, f64::from(handle));
            crate::ffi::luajit::lua_rawseti(lstate, -2, idx);
            idx += 1;
            b = *b
                .cast::<u8>()
                .add(crate::value::window::BUFFER_NEXT)
                .cast::<*mut c_void>();
        }
        1
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_buf_add_highlight(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_buf_add_highlight` (zero Arena).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            6,
            c"nvim_buf_add_highlight".as_ptr().cast(),
            1,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let col_end = nlua_read_Integer(lstate, 6, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"col_end".as_ptr().cast());
        }
        let col_start = nlua_read_Integer(lstate, 5, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"col_start".as_ptr().cast());
        }
        let line = nlua_read_Integer(lstate, 4, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"line".as_ptr().cast());
        }
        let hl_group = nlua_read_String(lstate, 3, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"hl_group".as_ptr().cast());
        }
        let ns = nlua_read_Integer(lstate, 2, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"ns_id".as_ptr().cast());
        }
        let buf = nlua_read_handle(lstate, 1, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"buffer".as_ptr().cast());
        }
        let ret = reovim_ui::api::deprecated::entry_nvim_buf_add_highlight(
            buf, ns, hl_group, line, col_start, col_end, &mut err,
        );
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        lua_pushnumber(lstate, ret as f64);
        1
    }
}

unsafe fn try_parse_echo_opts(
    lstate: *mut State,
    opts_idx: i32,
    opts: &mut reovim_ui::api::vim::EchoOptions,
) -> bool {
    // SAFETY: `lstate` is a valid LuaJIT state and `opts_idx` is a valid stack slot.
    unsafe {
        if lua_type(lstate, opts_idx) != LUA_TTABLE {
            return false;
        }
        *opts = core::mem::zeroed();
        crate::ffi::luajit::lua_pushnil(lstate);
        while crate::ffi::luajit::lua_next(lstate, opts_idx) != 0 {
            if lua_type(lstate, -2) == LUA_TSTRING && lua_type(lstate, -1) == LUA_TBOOLEAN {
                let mut klen = 0usize;
                let kptr = lua_tolstring(lstate, -2, &mut klen);
                let ok = match core::slice::from_raw_parts(kptr, klen) {
                    b"err" => {
                        opts.err = lua_toboolean(lstate, -1) != 0;
                        true
                    }
                    b"verbose" => {
                        opts.verbose = lua_toboolean(lstate, -1) != 0;
                        true
                    }
                    b"_truncate" => {
                        opts.truncate = lua_toboolean(lstate, -1) != 0;
                        true
                    }
                    _ => false,
                };
                if ok {
                    lua_settop(lstate, -2);
                    continue;
                }
            }
            lua_settop(lstate, opts_idx);
            return false;
        }
        true
    }
}

unsafe fn is_pure_lua_array(lstate: *mut State, idx: i32, expected_len: usize) -> bool {
    // SAFETY: `lstate` is a valid LuaJIT state and `idx` is a positive stack index holding a table.
    unsafe {
        if crate::ffi::luajit::lua_getmetatable(lstate, idx) != 0 {
            lua_settop(lstate, -2);
            return false;
        }
        let mut count = 0usize;
        crate::ffi::luajit::lua_pushnil(lstate);
        while crate::ffi::luajit::lua_next(lstate, idx) != 0 {
            lua_settop(lstate, -2);
            if lua_type(lstate, -1) != LUA_TNUMBER {
                lua_settop(lstate, -2);
                return false;
            }
            let k = lua_tonumber(lstate, -1);
            if k < 1.0 || k > expected_len as f64 || (k as usize) as f64 != k {
                lua_settop(lstate, -2);
                return false;
            }
            count += 1;
        }
        count == expected_len
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_echo(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_echo(chunks, history, opts)` with zero-Arena
    // stack-allocated fast path for 0..=8 `[text]` / `[text, hl]` chunks and simple opts.
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(lstate, 3, c"nvim_echo".as_ptr().cast(), 1, &mut err) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let mut opts: reovim_ui::api::vim::EchoOptions = core::mem::zeroed();
        if lua_type(lstate, 1) == LUA_TTABLE
            && lua_type(lstate, 2) == LUA_TBOOLEAN
            && try_parse_echo_opts(lstate, 3, &mut opts)
        {
            let nchunks = crate::ffi::luajit::lua_objlen(lstate, 1);
            if nchunks <= 8 && is_pure_lua_array(lstate, 1, nchunks) {
                let mut pairs: [[ApiObject; 2]; 8] = core::mem::zeroed();
                let mut outer: [ApiObject; 8] = core::mem::zeroed();
                let mut ok = true;
                for i in 0..nchunks {
                    crate::ffi::luajit::lua_rawgeti(lstate, 1, (i + 1) as i32);
                    if lua_type(lstate, -1) != LUA_TTABLE {
                        ok = false;
                        break;
                    }
                    let plen = crate::ffi::luajit::lua_objlen(lstate, -1);
                    if (plen != 1 && plen != 2) || !is_pure_lua_array(lstate, 4, plen) {
                        ok = false;
                        break;
                    }
                    crate::ffi::luajit::lua_rawgeti(lstate, -1, 1);
                    if lua_type(lstate, -1) != LUA_TSTRING {
                        ok = false;
                        break;
                    }
                    let mut l0 = 0usize;
                    let p0 = lua_tolstring(lstate, -1, &mut l0);
                    pairs[i][0] = ApiObject {
                        kind: 4,
                        data: crate::decoration::ApiData {
                            string: ApiString {
                                data: p0.cast_mut(),
                                size: l0,
                            },
                        },
                    };
                    if plen == 2 {
                        crate::ffi::luajit::lua_rawgeti(lstate, -2, 2);
                        let t1 = lua_type(lstate, -1);
                        if t1 == LUA_TSTRING {
                            let mut l1 = 0usize;
                            let p1 = lua_tolstring(lstate, -1, &mut l1);
                            pairs[i][1] = ApiObject {
                                kind: 4,
                                data: crate::decoration::ApiData {
                                    string: ApiString {
                                        data: p1.cast_mut(),
                                        size: l1,
                                    },
                                },
                            };
                        } else if t1 == LUA_TNUMBER {
                            let v = lua_tonumber(lstate, -1);
                            if (v as i64) as f64 == v {
                                pairs[i][1] = ApiObject {
                                    kind: 2,
                                    data: crate::decoration::ApiData { integer: v as i64 },
                                };
                            } else {
                                ok = false;
                                break;
                            }
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    outer[i] = ApiObject {
                        kind: 5,
                        data: crate::decoration::ApiData {
                            array: ApiArray {
                                size: plen,
                                capacity: 2,
                                items: pairs[i].as_mut_ptr(),
                            },
                        },
                    };
                    lua_settop(lstate, 3);
                }
                lua_settop(lstate, 3);
                if ok {
                    let history = lua_toboolean(lstate, 2) != 0;
                    let chunks_arr = ApiArray {
                        size: nchunks,
                        capacity: 8,
                        items: outer.as_mut_ptr(),
                    };
                    let save_active_lstate = active_lstate;
                    active_lstate = lstate;
                    let mut ret =
                        reovim_ui::api::vim::nvim_echo(chunks_arr, history, &opts, &mut err);
                    active_lstate = save_active_lstate;
                    if err.kind != -1 {
                        return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
                    }
                    match ret.kind {
                        0 => crate::ffi::luajit::lua_pushnil(lstate),
                        2 => lua_pushnumber(lstate, ret.data.integer as f64),
                        _ => nlua_push_Object(lstate, &mut ret, 3),
                    }
                    return 1;
                }
            }
        }
        let mut arena = Arena {
            block: core::ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut err_param: *const u8 = core::ptr::null();
        let mut arg3: KeyDict_echo_opts = core::mem::zeroed();
        'call: {
            nlua_pop_keydict(
                lstate,
                (&raw mut arg3).cast(),
                KeyDict_echo_opts_get_field,
                (&raw mut err_param).cast(),
                &mut arena,
                &mut err,
            );
            if err.kind != -1 {
                break 'call;
            }
            let arg2 = nlua_pop_Boolean(lstate, &mut arena, &mut err);
            if err.kind != -1 {
                err_param = c"history".as_ptr().cast();
                break 'call;
            }
            let arg1 = nlua_pop_Array(lstate, &mut arena, &mut err);
            if err.kind != -1 {
                err_param = c"chunks".as_ptr().cast();
                break 'call;
            }
            let save_active_lstate = active_lstate;
            active_lstate = lstate;
            let mut ret =
                reovim_ui::api::vim::nvim_echo(arg1, arg2, (&raw const arg3).cast(), &mut err);
            nlua_push_Object(lstate, &mut ret, 3);
            active_lstate = save_active_lstate;
        }
        nlua_api_finish(lstate, &mut arena, &mut err, err_param, 1)
    }
}

include!(concat!(env!("OUT_DIR"), "/lua_api_bindings.rs"));
