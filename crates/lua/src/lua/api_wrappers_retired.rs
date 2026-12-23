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
    super::stack::LuaStack,
    State,
    converter_retired::{
        entry_nlua_pop_array as nlua_pop_Array, entry_nlua_pop_boolean as nlua_pop_Boolean,
        entry_nlua_pop_dict as nlua_pop_Dict, entry_nlua_pop_float as nlua_pop_Float,
        entry_nlua_pop_handle as nlua_pop_handle, entry_nlua_pop_integer as nlua_pop_Integer,
        entry_nlua_pop_luaref as nlua_pop_LuaRef, entry_nlua_pop_object as nlua_pop_Object,
        entry_nlua_pop_string as nlua_pop_String, entry_nlua_push_array as nlua_push_Array,
        entry_nlua_push_boolean as nlua_push_Boolean, entry_nlua_push_dict as nlua_push_Dict,
        entry_nlua_push_float as nlua_push_Float, entry_nlua_push_handle as nlua_push_handle,
        entry_nlua_push_integer as nlua_push_Integer, entry_nlua_push_object as nlua_push_Object,
        entry_nlua_push_string as nlua_push_String,
    },
};
use crate::ffi::luajit::{lua_createtable, lua_gettop, lua_pushcclosure, lua_setfield, lua_settop};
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
    decoration::{ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiString},
    startup::globals_retired::textlock,
};
use core::ffi::c_void;

const LUA_INTERNAL_CALL: u64 = (1u64 << 63) + 1;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;

#[inline(always)]
fn nlua_is_deferred_safe() -> bool {
    crate::lua::converter::executor::retired::in_fast_callback
        .load(core::sync::atomic::Ordering::Relaxed)
        == 0
}

use super::executor::reovim_lua_free_ref as api_free_luaref;

#[inline(always)]
unsafe fn api_luarefs_free_keydict(value: *mut c_void, table: *mut Key) {
    // SAFETY: Caller passes a valid initialized KeyDict pointer and matching static Key table.
    unsafe { crate::api::helpers::entry_api_luarefs_free_keydict(value, table.cast_const()) }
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

// Direct stack-index readers: zero `lua_pop` calls and zero `arena_memdupz` copies.
// Stack slots `1..=nargs` remain GC-rooted on the active C call frame until return.
macro_rules! api_read_scalar {
    ($name:ident, $ret:ty, $fallback:expr, $reader:path) => {
        #[inline(always)]
        unsafe fn $name(state: *mut State, idx: i32, err: *mut ApiError) -> $ret {
            // SAFETY: `state` is a live `lua_State*`, `idx` is in `1..=nargs`, and `err` is valid.
            unsafe {
                super::run_conv(LuaStack::from_raw(state), err, $fallback, |lua| {
                    $reader(lua, idx)
                })
            }
        }
    };
}

api_read_scalar!(nlua_read_handle, i32, -1, super::read_handle_at);
api_read_scalar!(nlua_read_Integer, i64, 0, super::read_integer_at);
api_read_scalar!(nlua_read_Float, f64, 0.0, super::read_float_at);
api_read_scalar!(
    nlua_read_String,
    ApiString,
    ApiString {
        data: core::ptr::null_mut(),
        size: 0,
    },
    super::read_string_at
);

#[inline(always)]
unsafe fn nlua_read_Boolean(state: *mut State, idx: i32) -> bool {
    // SAFETY: `state` is a valid LuaJIT state and `idx` is a valid argument slot `1..=nargs`.
    unsafe { LuaStack::from_raw(state).to_bool(idx) }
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

const EMPTY_API_STRING: ApiString = ApiString {
    data: core::ptr::null_mut(),
    size: 0,
};

const EMPTY_API_OBJECT: ApiObject = ApiObject {
    kind: 0,
    data: ApiData { integer: 0 },
};

fn empty_create_augroup_dict() -> KeyDict_create_augroup {
    KeyDict_create_augroup {
        is_set__create_augroup_: 0,
        clear: false,
    }
}

fn empty_echo_opts_dict() -> KeyDict_echo_opts {
    KeyDict_echo_opts {
        is_set__echo_opts_: 0,
        err: false,
        verbose: false,
        _truncate: false,
        kind: EMPTY_API_STRING,
        id: EMPTY_API_OBJECT,
        title: EMPTY_API_STRING,
        status: EMPTY_API_STRING,
        percent: 0,
        source: EMPTY_API_STRING,
        data: ApiDict {
            size: 0,
            capacity: 0,
            items: core::ptr::null_mut(),
        },
    }
}

fn empty_echo_options() -> reovim_ui::api::vim::EchoOptions {
    reovim_ui::api::vim::EchoOptions {
        present: 0,
        err: false,
        verbose: false,
        truncate: false,
        kind: EMPTY_API_STRING,
        id: EMPTY_API_OBJECT,
        title: EMPTY_API_STRING,
        status: EMPTY_API_STRING,
        percent: 0,
        source: EMPTY_API_STRING,
        data: ApiDict {
            size: 0,
            capacity: 0,
            items: core::ptr::null_mut(),
        },
    }
}

/// RAII guard saving and restoring `active_lstate` across a Lua -> Neovim API call.
struct ActiveLstateGuard {
    prev: *mut State,
}

impl ActiveLstateGuard {
    #[inline(always)]
    fn enter(lstate: *mut State) -> Self {
        // SAFETY: Called on the main editor thread where `active_lstate` is thread-confined.
        let prev = unsafe {
            let slot = active_lstate.get();
            let prev = *slot;
            *slot = lstate;
            prev
        };
        Self { prev }
    }
}

impl Drop for ActiveLstateGuard {
    #[inline(always)]
    fn drop(&mut self) {
        // SAFETY: Restores the previous `active_lstate` on the main editor thread.
        unsafe {
            *active_lstate.get() = self.prev;
        }
    }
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
            let name = core::ffi::CStr::from_ptr(api_name.cast()).to_string_lossy();
            LuaStack::from_raw(lstate).raise_fast_api_disabled(&name);
        }
        if (flags & 2) != 0 && text_locked() {
            api_set_error(err, 0, c"%s".as_ptr().cast(), get_text_locked_msg());
            return false;
        } else if (flags & 4) != 0
            && (*textlock.get().cast_const().cast::<i32>() != 0 || expr_map_locked())
        {
            api_set_error(
                err,
                0,
                c"%s".as_ptr().cast(),
                reovim_base::errors::E_TEXTLOCK.as_ptr().cast::<u8>(),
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
        if LuaStack::from_raw(lstate).get_top() != nargs {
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
    let (lua, msg) = unsafe {
        let lua = LuaStack::from_raw(lstate);
        // The message may quote the caller's own bytes, which need not be UTF-8.
        let raw_msg = if (*err).message.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr((*err).message.cast()).to_bytes()
        };
        let formatted = if !err_param.is_null() {
            let param = core::ffi::CStr::from_ptr(err_param.cast()).to_bytes();
            [b"Invalid '", param, b"': ", raw_msg].concat()
        } else {
            raw_msg.to_vec()
        };
        api_clear_error(err);
        (lua, formatted)
    };
    lua.raise_error(&msg);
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
            crate::allocation::reovim_arena_mem_free(crate::allocation::reovim_arena_finish(arena));
        }
        if (*err).kind != -1 {
            return nlua_api_error_cold(lstate, err, err_param);
        }
        ret_count
    }
}

struct LuaRtpCtx {
    lua: LuaStack,
    idx: i32,
}

unsafe extern "C" fn push_rtp_lua_cb(
    n: i32,
    names: *mut *mut u8,
    _all: bool,
    data: *mut c_void,
) -> bool {
    // SAFETY: `data` points to stack-owned `LuaRtpCtx` with a Lua table on top of `lua`,
    // and `names` points to `n` valid NUL-terminated C strings.
    unsafe {
        let ctx = &mut *data.cast::<LuaRtpCtx>();
        for i in 0..n {
            let s = *names.add(i as usize);
            ctx.lua.push_cstr(core::ffi::CStr::from_ptr(s.cast()));
            ctx.lua.raw_seti(-2, ctx.idx);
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
        let lua = LuaStack::from_raw(lstate);
        lua.create_table(16, 0);
        let mut ctx = LuaRtpCtx { lua, idx: 1 };
        let _active = ActiveLstateGuard::enter(lstate);
        reovim_ui::api::vim::for_each_runtime_path(
            push_rtp_lua_cb,
            (&raw mut ctx).cast(),
            &mut err,
        );
        drop(_active);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        1
    }
}

fn try_parse_augroup_opts(
    lua: LuaStack,
    opts_idx: i32,
    opts: &mut reovim_ui::api::autocmd::GroupOptions,
) -> bool {
    if lua.type_at(opts_idx) != LUA_TTABLE {
        return false;
    }
    *opts = reovim_ui::api::autocmd::GroupOptions {
        present: 0,
        clear: false,
    };
    lua.push_nil();
    while lua.next(opts_idx) {
        if lua.type_at(-2) == LUA_TSTRING
            && lua.type_at(-1) == LUA_TBOOLEAN
            && lua.bytes_at(-2) == b"clear"
        {
            opts.present |= reovim_ui::api::keydict_masks::create_augroup::BIT_CLEAR;
            opts.clear = lua.to_bool(-1);
            lua.pop(1);
            continue;
        }
        lua.set_top(opts_idx);
        return false;
    }
    true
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
        let lua = LuaStack::from_raw(lstate);
        if lua.type_at(1) == LUA_TSTRING && try_parse_augroup_opts(lua, 2, &mut opts) {
            let name_bytes = lua.bytes_at(1);
            let _active = ActiveLstateGuard::enter(lstate);
            let ret = reovim_ui::api::autocmd::entry_nvim_create_augroup(
                LUA_INTERNAL_CALL,
                ApiString {
                    data: name_bytes.as_ptr().cast_mut(),
                    size: name_bytes.len(),
                },
                &opts,
                &mut err,
            );
            drop(_active);
            if err.kind != -1 {
                return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
            }
            lua.push_number(ret as f64);
            return 1;
        }
        let mut arena = Arena {
            block: core::ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut err_param: *const u8 = core::ptr::null();
        let mut arg2 = empty_create_augroup_dict();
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
            let _active = ActiveLstateGuard::enter(lstate);
            let ret = reovim_ui::api::autocmd::entry_nvim_create_augroup(
                LUA_INTERNAL_CALL,
                arg1,
                (&raw const arg2).cast(),
                &mut err,
            );
            lua.push_number(ret as f64);
            drop(_active);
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
        reovim_edit::input::state::reovim_get_mode(text.as_mut_ptr());
        let blocking = reovim_edit::input::os::reovim_input_blocking();
        let mode_len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let lua = LuaStack::from_raw(lstate);
        lua.create_table(0, 2);
        lua.push_bytes(b"mode");
        lua.push_bytes(&text[..mode_len]);
        lua.raw_set(-3);
        lua.push_bytes(b"blocking");
        lua.push_bool(blocking);
        lua.raw_set(-3);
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
        let lua = LuaStack::from_raw(lstate);
        lua.create_table(8, 0);
        let mut idx: i32 = 1;
        let mut b = *crate::value::window::host::first_buffer();
        while !b.is_null() {
            let handle = *b.cast::<i32>();
            lua.push_number(f64::from(handle));
            lua.raw_seti(-2, idx);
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
        LuaStack::from_raw(lstate).push_number(ret as f64);
        1
    }
}

fn try_parse_echo_opts(
    lua: LuaStack,
    opts_idx: i32,
    opts: &mut reovim_ui::api::vim::EchoOptions,
) -> bool {
    if lua.type_at(opts_idx) != LUA_TTABLE {
        return false;
    }
    lua.push_nil();
    while lua.next(opts_idx) {
        if lua.type_at(-2) == LUA_TSTRING && lua.type_at(-1) == LUA_TBOOLEAN {
            let ok = match lua.bytes_at(-2) {
                b"err" => {
                    opts.err = lua.to_bool(-1);
                    true
                }
                b"verbose" => {
                    opts.verbose = lua.to_bool(-1);
                    true
                }
                b"_truncate" => {
                    opts.truncate = lua.to_bool(-1);
                    true
                }
                _ => false,
            };
            if ok {
                lua.pop(1);
                continue;
            }
        }
        lua.set_top(opts_idx);
        return false;
    }
    true
}

#[inline]
fn is_pure_array_index(k: f64, expected_len: usize) -> bool {
    k >= 1.0 && k <= expected_len as f64 && (k as usize) as f64 == k
}

fn is_pure_lua_array(lua: LuaStack, idx: i32, expected_len: usize) -> bool {
    if lua.get_metatable(idx) {
        lua.pop(1);
        return false;
    }
    let mut count = 0usize;
    lua.push_nil();
    while lua.next(idx) {
        lua.pop(1);
        if lua.type_at(-1) != LUA_TNUMBER || !is_pure_array_index(lua.to_number(-1), expected_len) {
            lua.pop(1);
            return false;
        }
        count += 1;
    }
    count == expected_len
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
        let lua = LuaStack::from_raw(lstate);
        let mut opts = empty_echo_options();
        if lua.type_at(1) == LUA_TTABLE
            && lua.type_at(2) == LUA_TBOOLEAN
            && try_parse_echo_opts(lua, 3, &mut opts)
        {
            let nchunks = lua.obj_len(1);
            if nchunks <= 8 && is_pure_lua_array(lua, 1, nchunks) {
                let mut pairs = [[EMPTY_API_OBJECT; 2]; 8];
                let mut outer = [EMPTY_API_OBJECT; 8];
                let mut ok = true;
                for i in 0..nchunks {
                    lua.raw_geti(1, (i + 1) as i32);
                    if lua.type_at(-1) != LUA_TTABLE {
                        ok = false;
                        break;
                    }
                    let plen = lua.obj_len(-1);
                    if (plen != 1 && plen != 2) || !is_pure_lua_array(lua, 4, plen) {
                        ok = false;
                        break;
                    }
                    lua.raw_geti(-1, 1);
                    if lua.type_at(-1) != LUA_TSTRING {
                        ok = false;
                        break;
                    }
                    let b0 = lua.bytes_at(-1);
                    pairs[i][0] = ApiObject {
                        kind: 4,
                        data: crate::decoration::ApiData {
                            string: ApiString {
                                data: b0.as_ptr().cast_mut(),
                                size: b0.len(),
                            },
                        },
                    };
                    if plen == 2 {
                        lua.raw_geti(-2, 2);
                        let t1 = lua.type_at(-1);
                        if t1 == LUA_TSTRING {
                            let b1 = lua.bytes_at(-1);
                            pairs[i][1] = ApiObject {
                                kind: 4,
                                data: crate::decoration::ApiData {
                                    string: ApiString {
                                        data: b1.as_ptr().cast_mut(),
                                        size: b1.len(),
                                    },
                                },
                            };
                        } else if t1 == LUA_TNUMBER {
                            let v = lua.to_number(-1);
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
                    lua.set_top(3);
                }
                lua.set_top(3);
                if ok {
                    let history = lua.to_bool(2);
                    let chunks_arr = ApiArray {
                        size: nchunks,
                        capacity: 8,
                        items: outer.as_mut_ptr(),
                    };
                    let _active = ActiveLstateGuard::enter(lstate);
                    let mut ret =
                        reovim_ui::api::vim::nvim_echo(chunks_arr, history, &opts, &mut err);
                    drop(_active);
                    if err.kind != -1 {
                        return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
                    }
                    match ret.kind {
                        0 => lua.push_nil(),
                        2 => lua.push_number(ret.data.integer as f64),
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
        let mut arg3 = empty_echo_opts_dict();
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
            let _active = ActiveLstateGuard::enter(lstate);
            let mut ret =
                reovim_ui::api::vim::nvim_echo(arg1, arg2, (&raw const arg3).cast(), &mut err);
            nlua_push_Object(lstate, &mut ret, 3);
            drop(_active);
        }
        nlua_api_finish(lstate, &mut arena, &mut err, err_param, 1)
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_get_all_options_info(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_get_all_options_info()` (zero Arena/ApiDict,
    // 13 stack-pinned field keys + 3 scope strings + 4 type strings + `lua_rawset`).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            0,
            c"nvim_get_all_options_info".as_ptr().cast(),
            1,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let lua = LuaStack::from_raw(lstate);
        lua.check_stack(32);
        let base = lua.get_top();
        // Pin outer table at `base + 1` so we can simply `lua.set_top(base + 1)` at exit.
        lua.create_table(0, reovim_options::options::OPTION_INFO_COUNT as i32);
        let outer_idx = base + 1;

        const KEYS: [&[u8]; 13] = [
            b"name",
            b"shortname",
            b"scope",
            b"global_local",
            b"commalist",
            b"flaglist",
            b"was_set",
            b"last_set_sid",
            b"last_set_linenr",
            b"last_set_chan",
            b"type",
            b"default",
            b"allows_duplicates",
        ];
        const SCOPES: [&[u8]; 3] = [b"global", b"win", b"buf"];
        const TYPES: [&[u8]; 4] = [b"nil", b"boolean", b"number", b"string"];
        let k_base = base + 2;
        for k in KEYS {
            lua.push_bytes(k);
        }
        let s_base = k_base + 13;
        for s in SCOPES {
            lua.push_bytes(s);
        }
        let t_base = s_base + 3;
        for t in TYPES {
            lua.push_bytes(t);
        }
        let empty_idx = t_base + 4;
        lua.push_bytes(b"");

        reovim_options::options::for_each_option_info(|v| {
            let name_bytes = if v.name.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(v.name.cast()).to_bytes()
            };
            if name_bytes.is_empty() {
                lua.push_value(empty_idx);
            } else {
                lua.push_bytes(name_bytes);
            }
            let name_slot = lua.get_top();
            lua.create_table(0, 13);

            // name (reuses outer key string!)
            lua.push_value(k_base);
            lua.push_value(name_slot);
            lua.raw_set(-3);

            // shortname
            lua.push_value(k_base + 1);
            if v.shortname.is_null() || *v.shortname == 0 {
                lua.push_value(empty_idx);
            } else {
                lua.push_cstr(core::ffi::CStr::from_ptr(v.shortname.cast()));
            }
            lua.raw_set(-3);

            // scope
            lua.push_value(k_base + 2);
            lua.push_value(s_base + i32::from(v.scope_idx));
            lua.raw_set(-3);

            // global_local, commalist, flaglist, was_set
            for (slot, val) in [
                (3, v.global_local),
                (4, v.commalist),
                (5, v.flaglist),
                (6, v.was_set),
            ] {
                lua.push_value(k_base + slot);
                lua.push_bool(val);
                lua.raw_set(-3);
            }

            // last_set_sid, last_set_linenr, last_set_chan
            for (slot, val) in [
                (7, v.last_set_sid as f64),
                (8, v.last_set_linenr as f64),
                (9, v.last_set_chan as f64),
            ] {
                lua.push_value(k_base + slot);
                lua.push_number(val);
                lua.raw_set(-3);
            }

            // type
            lua.push_value(k_base + 10);
            lua.push_value(t_base + i32::from(v.type_idx));
            lua.raw_set(-3);

            // default
            lua.push_value(k_base + 11);
            match v.default.kind {
                0 => lua.push_nil(),
                1 => lua.push_bool(v.default.data.boolean),
                2 => lua.push_number(v.default.data.integer as f64),
                4 => {
                    let s = v.default.data.string;
                    if s.size == 0 || s.data.is_null() {
                        lua.push_value(empty_idx);
                    } else {
                        lua.push_bytes(core::slice::from_raw_parts(s.data, s.size));
                    }
                }
                _ => {
                    let mut def = v.default;
                    nlua_push_Object(lstate, &mut def, 3);
                }
            }
            lua.raw_set(-3);

            // allows_duplicates
            lua.push_value(k_base + 12);
            lua.push_bool(v.allows_duplicates);
            lua.raw_set(-3);

            // outer[name] = inner
            lua.raw_set(outer_idx);
        });

        lua.set_top(outer_idx);
        1
    }
}

fn try_parse_get_commands_opts(lua: LuaStack, opts_idx: i32, builtin: &mut bool) -> bool {
    if lua.type_at(opts_idx) != LUA_TTABLE {
        return false;
    }
    *builtin = false;
    lua.push_nil();
    while lua.next(opts_idx) {
        if lua.type_at(-2) == LUA_TSTRING
            && lua.type_at(-1) == LUA_TBOOLEAN
            && lua.bytes_at(-2) == b"builtin"
        {
            *builtin = lua.to_bool(-1);
            lua.pop(1);
            continue;
        }
        lua.set_top(opts_idx);
        return false;
    }
    true
}

fn set_empty_dict_metatable(lua: LuaStack) {
    lua.push_empty_dict_ref();
    lua.set_metatable(-2);
}

unsafe fn push_commands_dict(lstate: *mut State, buffer: *mut c_void) {
    // SAFETY: Caller verified `lstate` is valid and `buffer` is null or a valid `buf_T*`.
    // Pushes one Lua table onto `lstate` using 15 stack-pinned field keys and `lua_rawset`.
    unsafe {
        let lua = LuaStack::from_raw(lstate);
        lua.check_stack(32);
        let base = lua.get_top();
        let count = reovim_features::completion::metadata::commands_count(buffer);
        lua.create_table(0, count as i32);
        let outer_idx = base + 1;
        if count == 0 {
            set_empty_dict_metatable(lua);
            return;
        }
        const KEYS: [&[u8]; 15] = [
            b"name",
            b"definition",
            b"script_id",
            b"bang",
            b"bar",
            b"register",
            b"keepscript",
            b"preview",
            b"callback",
            b"nargs",
            b"complete",
            b"complete_arg",
            b"count",
            b"range",
            b"addr",
        ];
        let k_base = base + 2;
        for k in KEYS {
            lua.push_bytes(k);
        }
        let empty_idx = k_base + 15;
        lua.push_bytes(b"");
        let zero_idx = empty_idx + 1;
        lua.push_bytes(b"0");
        let pct_idx = zero_idx + 1;
        lua.push_bytes(b"%");
        let dot_idx = pct_idx + 1;
        lua.push_bytes(b".");

        let mut num_buf = [0u8; 24];
        reovim_features::completion::metadata::for_each_command(buffer, |v| {
            let name_bytes = if v.name.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(v.name.cast()).to_bytes()
            };
            if name_bytes.is_empty() {
                lua.push_value(empty_idx);
            } else {
                lua.push_bytes(name_bytes);
            }
            let name_slot = lua.get_top();
            lua.create_table(0, 15);

            // name
            lua.push_value(k_base);
            lua.push_value(name_slot);
            lua.raw_set(-3);

            // definition
            lua.push_value(k_base + 1);
            if v.definition.is_null() || *v.definition == 0 {
                lua.push_value(empty_idx);
            } else {
                lua.push_cstr(core::ffi::CStr::from_ptr(v.definition.cast()));
            }
            lua.raw_set(-3);

            // script_id
            lua.push_value(k_base + 2);
            lua.push_number(v.script_id as f64);
            lua.raw_set(-3);

            // bang, bar, register, keepscript
            for (slot, val) in [(3, v.bang), (4, v.bar), (5, v.register), (6, v.keepscript)] {
                lua.push_value(k_base + slot);
                lua.push_bool(val);
                lua.raw_set(-3);
            }

            // preview
            if v.preview_ref != -2 {
                lua.push_value(k_base + 7);
                super::executor::retired::nlua_pushref(lstate, v.preview_ref);
                lua.raw_set(-3);
            }

            // callback
            if v.native_ref != 0 {
                let engine = crate::script::ScriptEngine::Native;
                let copied = crate::script::copy_ref(engine, v.native_ref);
                let mut obj = crate::script::api_object::script_ref_object(engine, copied);
                lua.push_value(k_base + 8);
                nlua_push_Object(lstate, &mut obj, 3);
                lua.raw_set(-3);
                api_luarefs_free_object(obj);
            } else if v.lua_ref != -2 {
                lua.push_value(k_base + 8);
                super::executor::retired::nlua_pushref(lstate, v.lua_ref);
                lua.raw_set(-3);
            }

            // nargs
            lua.push_value(k_base + 9);
            if v.nargs == 0 {
                lua.push_value(empty_idx);
            } else if v.nargs == b'0' {
                lua.push_value(zero_idx);
            } else {
                lua.push_bytes(&[v.nargs]);
            }
            lua.raw_set(-3);

            // complete
            if v.completion_ref != -2 {
                lua.push_value(k_base + 10);
                super::executor::retired::nlua_pushref(lstate, v.completion_ref);
                lua.raw_set(-3);
            } else if !v.complete_name.is_null() {
                lua.push_value(k_base + 10);
                lua.push_cstr(core::ffi::CStr::from_ptr(v.complete_name.cast()));
                lua.raw_set(-3);
            }

            // complete_arg
            if !v.complete_arg.is_null() {
                lua.push_value(k_base + 11);
                lua.push_cstr(core::ffi::CStr::from_ptr(v.complete_arg.cast()));
                lua.raw_set(-3);
            }

            // count
            if let Some(c) = v.count {
                lua.push_value(k_base + 12);
                if c < 0 {
                    lua.push_value(zero_idx);
                } else {
                    lua.push_bytes(format_u64_stack(c as u64, &mut num_buf));
                }
                lua.raw_set(-3);
            }

            // range
            if v.range_kind != 0 {
                lua.push_value(k_base + 13);
                match v.range_kind {
                    1 => lua.push_value(pct_idx),
                    2 => lua.push_value(dot_idx),
                    _ => lua.push_bytes(format_u64_stack(v.range_num as u64, &mut num_buf)),
                }
                lua.raw_set(-3);
            }

            // addr
            if !v.addr.is_null() {
                lua.push_value(k_base + 14);
                lua.push_cstr(core::ffi::CStr::from_ptr(v.addr.cast()));
                lua.raw_set(-3);
            }

            // outer[name] = inner
            lua.raw_set(outer_idx);
        });

        lua.set_top(outer_idx);
    }
}

#[inline(always)]
fn format_u64_stack(mut v: u64, buf: &mut [u8; 24]) -> &[u8] {
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    &buf[pos..]
}

unsafe extern "C-unwind" fn nlua_api_nvim_get_commands(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_get_commands(opts)` (zero Arena/ApiDict).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(lstate, 1, c"nvim_get_commands".as_ptr().cast(), 1, &mut err) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let mut builtin = false;
        if try_parse_get_commands_opts(LuaStack::from_raw(lstate), 1, &mut builtin) && !builtin {
            push_commands_dict(lstate, core::ptr::null_mut());
            return 1;
        }
        let mut arena = Arena {
            block: core::ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut err_param: *const u8 = core::ptr::null();
        let mut arg1 = KeyDict_get_commands { builtin: false };
        'call: {
            nlua_pop_keydict(
                lstate,
                (&raw mut arg1).cast(),
                KeyDict_get_commands_get_field,
                (&raw mut err_param).cast(),
                &mut arena,
                &mut err,
            );
            if err.kind != -1 {
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lstate);
            let ret = reovim_ui::api::command::entry_nvim_get_commands(
                (&raw const arg1).cast(),
                &mut arena,
                &mut err,
            );
            nlua_push_Dict(lstate, ret, 3);
            drop(_active);
        }
        nlua_api_finish(lstate, &mut arena, &mut err, err_param, 1)
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_buf_get_commands(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_buf_get_commands(buffer, opts)` (zero Arena).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            2,
            c"nvim_buf_get_commands".as_ptr().cast(),
            1,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let lua = LuaStack::from_raw(lstate);
        let mut builtin = false;
        if lua.type_at(1) == LUA_TNUMBER && try_parse_get_commands_opts(lua, 2, &mut builtin) {
            let num = lua.to_number(1);
            if (num as i32) as f64 == num {
                let handle = num as i32;
                if handle == -1 {
                    if !builtin {
                        push_commands_dict(lstate, core::ptr::null_mut());
                        return 1;
                    }
                    // `handle == -1` with `builtin == true` falls through to `entry_nvim_buf_get_commands`
                    // so it raises the exact upstream `builtin=true not implemented` error.
                } else {
                    let buf =
                        crate::api::helpers::reovim_api_find_buffer_by_handle(handle, &mut err);
                    if buf.is_null() {
                        return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
                    }
                    if builtin {
                        lua.create_table(0, 0);
                        set_empty_dict_metatable(lua);
                    } else {
                        push_commands_dict(lstate, buf);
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
        let mut arg2 = KeyDict_get_commands { builtin: false };
        'call: {
            nlua_pop_keydict(
                lstate,
                (&raw mut arg2).cast(),
                KeyDict_get_commands_get_field,
                (&raw mut err_param).cast(),
                &mut arena,
                &mut err,
            );
            if err.kind != -1 {
                break 'call;
            }
            let arg1 = nlua_pop_handle(lstate, &mut arena, &mut err);
            if err.kind != -1 {
                err_param = c"buf".as_ptr().cast();
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lstate);
            let ret = reovim_ui::api::command::entry_nvim_buf_get_commands(
                arg1,
                (&raw const arg2).cast(),
                &mut arena,
                &mut err,
            );
            nlua_push_Dict(lstate, ret, 3);
            drop(_active);
        }
        nlua_api_finish(lstate, &mut arena, &mut err, err_param, 1)
    }
}

unsafe extern "C-unwind" fn nlua_api_nvim_set_current_buf(lstate: *mut State) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_set_current_buf(buf)` (zero Arena, full buffer path).
    unsafe {
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        if !nlua_api_prologue(
            lstate,
            1,
            c"nvim_set_current_buf".as_ptr().cast(),
            3,
            &mut err,
        ) {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        let buf = nlua_read_handle(lstate, 1, &mut err);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, c"buf".as_ptr().cast());
        }
        let _active = ActiveLstateGuard::enter(lstate);
        reovim_ui::api::vim::nvim_set_current_buf(buf, &mut err);
        drop(_active);
        if err.kind != -1 {
            return nlua_api_error_cold(lstate, &mut err, core::ptr::null());
        }
        0
    }
}

include!(concat!(env!("OUT_DIR"), "/lua_api_bindings.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_u64_stack_formats_zero_and_multi_digit_values() {
        let mut buf = [0u8; 24];
        assert_eq!(format_u64_stack(0, &mut buf), b"0");
        assert_eq!(format_u64_stack(42, &mut buf), b"42");
        assert_eq!(
            format_u64_stack(u64::MAX, &mut buf),
            b"18446744073709551615"
        );
    }

    #[test]
    fn is_pure_array_index_validates_1_based_integral_bounds() {
        assert!(is_pure_array_index(1.0, 3));
        assert!(is_pure_array_index(3.0, 3));
        assert!(!is_pure_array_index(0.0, 3));
        assert!(!is_pure_array_index(4.0, 3));
        assert!(!is_pure_array_index(1.5, 3));
        assert!(!is_pure_array_index(f64::NAN, 3));
        assert!(!is_pure_array_index(1.0, 0));
    }
}
