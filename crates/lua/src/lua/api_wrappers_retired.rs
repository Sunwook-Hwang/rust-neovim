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
    super::stack::{LuaStack, SafeLuaFn},
    State, empty_api_dict, nil_object, pop_array, pop_boolean, pop_dict, pop_float_val,
    pop_handle_val, pop_integer_val, pop_keydict, pop_object, pop_ref, pop_string, push_array,
    push_boolean, push_dict, push_float, push_handle, push_integer, push_keydict, push_object,
    push_string, read_float_at, read_handle_at, read_integer_at, read_string_at, run_conv,
};
use crate::lua::converter::executor::retired::active_lstate;
use crate::{
    allocation::Arena,
    api::{
        dispatch_retired::*,
        helpers::{
            api_clear_error, api_free_dict, api_free_object, api_free_string,
            entry_api_free_array as api_free_array,
            entry_api_luarefs_free_dict as api_luarefs_free_dict,
            entry_api_luarefs_free_object as api_luarefs_free_object,
            entry_api_set_error as api_set_error,
        },
        keyset::KeyDict,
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

#[cold]
#[inline(never)]
fn nlua_api_prologue_wrong_argc(nargs: i32, err: &mut ApiError) -> bool {
    let fmt = if nargs == 1 {
        c"Expected %d argument"
    } else {
        c"Expected %d arguments"
    };
    // SAFETY: `err` is a live mutable reference and `fmt` matches the single `i32` argument.
    unsafe {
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

const NO_ERROR: ApiError = ApiError {
    kind: -1,
    message: core::ptr::null_mut(),
};

const NO_ARENA: Arena = Arena {
    block: core::ptr::null_mut(),
    position: 0,
    size: 0,
};

/// The Lua state that was active before [`set_active`].
struct PreviousState(*mut State);

/// Makes `state` the active Lua state of the main thread.
#[inline(always)]
fn set_active(state: PreviousState) -> PreviousState {
    // SAFETY: `active_lstate` belongs to the main thread, which runs every API wrapper.
    PreviousState(unsafe { active_lstate.get().replace(state.0) })
}

/// Restores the active Lua state when it goes, also when an error unwinds through the wrapper.
struct ActiveLstateGuard(PreviousState);

impl ActiveLstateGuard {
    #[inline(always)]
    fn enter(lua: LuaStack) -> Self {
        Self(set_active(PreviousState(lua.as_ptr())))
    }
}

impl Drop for ActiveLstateGuard {
    #[inline(always)]
    fn drop(&mut self) {
        set_active(PreviousState(self.0.0));
    }
}

#[cold]
#[inline(never)]
fn nlua_api_prologue_flags_slow(
    lua: LuaStack,
    api_name: &core::ffi::CStr,
    flags: u8,
    err: &mut ApiError,
) -> bool {
    if (flags & 1) != 0 && !nlua_is_deferred_safe() {
        let name = api_name.to_string_lossy();
        lua.raise_fast_api_disabled(&name);
    }
    // SAFETY: `err` is a live mutable reference, `textlock` is thread-confined on the main
    // editor thread, and both error message pointers are static NUL-terminated C strings.
    unsafe {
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
fn nlua_api_prologue(
    lua: LuaStack,
    nargs: i32,
    api_name: &core::ffi::CStr,
    flags: u8,
    err: &mut ApiError,
) -> bool {
    if lua.get_top() != nargs {
        return nlua_api_prologue_wrong_argc(nargs, err);
    }
    if flags != 0 && (((flags & 1) != 0 && !nlua_is_deferred_safe()) || (flags & 6) != 0) {
        return nlua_api_prologue_flags_slow(lua, api_name, flags, err);
    }
    true
}

#[cold]
#[inline(never)]
fn nlua_api_error_cold(lua: LuaStack, err: &mut ApiError, err_param: Option<&[u8]>) -> i32 {
    lua.push_where(1);
    let mut parts = 2;
    if let Some(param) = err_param {
        lua.push_bytes(b"Invalid '");
        lua.push_bytes(param);
        lua.push_bytes(b"': ");
        parts += 3;
    }
    // SAFETY: `err.message` is null or a valid NUL-terminated heap string; `api_clear_error`
    // frees it and resets `err.kind = -1`.
    unsafe {
        // The message may quote the caller's own bytes, which need not be UTF-8.
        lua.push_bytes(if err.message.is_null() {
            &[]
        } else {
            core::ffi::CStr::from_ptr(err.message.cast()).to_bytes()
        });
        api_clear_error(err);
    }
    lua.concat(parts);
    // Nothing is owned here: a frame with something to drop is one more stop of the unwinding.
    lua.rethrow_error()
}

#[inline(always)]
fn nlua_api_finish(
    lua: LuaStack,
    arena: &mut Arena,
    err: &mut ApiError,
    err_param: Option<&core::ffi::CStr>,
    ret_count: i32,
) -> i32 {
    if !arena.block.is_null() {
        // SAFETY: the blocks belong to the arena of this call, and nothing reads them after it.
        unsafe {
            crate::allocation::reovim_arena_mem_free(crate::allocation::reovim_arena_finish(arena));
        }
    }
    if err.kind != -1 {
        return nlua_api_error_cold(lua, err, err_param.map(core::ffi::CStr::to_bytes));
    }
    ret_count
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

extern "C-unwind" fn nlua_api_nvim_list_runtime_paths(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_list_runtime_paths()` (zero Arena/ApiArray).
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 0, c"nvim_list_runtime_paths", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        lua.create_table(16, 0);
        let mut ctx = LuaRtpCtx { lua, idx: 1 };
        let _active = ActiveLstateGuard::enter(lua);
        reovim_ui::api::vim::for_each_runtime_path(
            push_rtp_lua_cb,
            (&raw mut ctx).cast(),
            &mut err,
        );
        drop(_active);
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, None);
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

extern "C-unwind" fn nlua_api_nvim_create_augroup(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_create_augroup(name, opts)` (zero Arena).
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 2, c"nvim_create_augroup", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        let mut opts = reovim_ui::api::autocmd::GroupOptions {
            present: 0,
            clear: false,
        };
        if lua.type_at(1) == LUA_TSTRING && try_parse_augroup_opts(lua, 2, &mut opts) {
            let name_bytes = lua.bytes_at(1);
            let _active = ActiveLstateGuard::enter(lua);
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
                return nlua_api_error_cold(lua, &mut err, None);
            }
            lua.push_number(ret as f64);
            return 1;
        }
        let mut arena = NO_ARENA;
        let mut err_param = None;
        let mut arg2 = KeyDict_create_augroup::default();
        'call: {
            pop_keydict(lua, &mut arg2, &mut err_param, &mut arena, &mut err);
            if err.kind != -1 {
                break 'call;
            }
            let arg1 = pop_string(lua, Some(&mut arena), &mut err);
            if err.kind != -1 {
                err_param = Some(c"name");
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lua);
            let ret = reovim_ui::api::autocmd::entry_nvim_create_augroup(
                LUA_INTERNAL_CALL,
                arg1,
                &*(&raw const arg2).cast(),
                &mut err,
            );
            lua.push_number(ret as f64);
            drop(_active);
        }
        nlua_api_finish(lua, &mut arena, &mut err, err_param, 1)
    }
}

const LUA_TBOOLEAN: i32 = 1;
const LUA_TTABLE: i32 = 5;

extern "C-unwind" fn nlua_api_nvim_get_mode(lua: LuaStack) -> i32 {
    let mut err = NO_ERROR;
    if !nlua_api_prologue(lua, 0, c"nvim_get_mode", 0, &mut err) {
        return nlua_api_error_cold(lua, &mut err, None);
    }
    let (text, mode_len) = reovim_edit::input::state::current_mode_bytes();
    let blocking = reovim_edit::input::os::reovim_input_blocking();
    lua.create_table(0, 2);
    lua.push_bytes(b"mode");
    lua.push_bytes(&text[..mode_len]);
    lua.raw_set(-3);
    lua.push_bytes(b"blocking");
    lua.push_bool(blocking);
    lua.raw_set(-3);
    1
}

extern "C-unwind" fn nlua_api_nvim_list_bufs(lua: LuaStack) -> i32 {
    let mut err = NO_ERROR;
    if !nlua_api_prologue(lua, 0, c"nvim_list_bufs", 1, &mut err) {
        return nlua_api_error_cold(lua, &mut err, None);
    }
    lua.create_table(8, 0);
    for (idx, buf) in reovim_base::live_state::buffers().enumerate() {
        lua.push_number(f64::from(buf.number()));
        lua.raw_seti(-2, idx as i32 + 1);
    }
    1
}

extern "C-unwind" fn nlua_api_nvim_buf_add_highlight(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_buf_add_highlight` (zero Arena).
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 6, c"nvim_buf_add_highlight", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        let col_end = run_conv(lua, &mut err, 0, |lua| read_integer_at(lua, 6));
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"col_end"));
        }
        let col_start = run_conv(lua, &mut err, 0, |lua| read_integer_at(lua, 5));
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"col_start"));
        }
        let line = run_conv(lua, &mut err, 0, |lua| read_integer_at(lua, 4));
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"line"));
        }
        let hl_group = run_conv(lua, &mut err, EMPTY_API_STRING, |lua| {
            read_string_at(lua, 3)
        });
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"hl_group"));
        }
        let ns = run_conv(lua, &mut err, 0, |lua| read_integer_at(lua, 2));
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"ns_id"));
        }
        let buf = run_conv(lua, &mut err, -1, |lua| read_handle_at(lua, 1));
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, Some(b"buffer"));
        }
        let ret = reovim_ui::api::deprecated::entry_nvim_buf_add_highlight(
            buf, ns, hl_group, line, col_start, col_end, &mut err,
        );
        if err.kind != -1 {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        lua.push_number(ret as f64);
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

extern "C-unwind" fn nlua_api_nvim_echo(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_echo(chunks, history, opts)` with zero-Arena
    // stack-allocated fast path for 0..=8 `[text]` / `[text, hl]` chunks and simple opts.
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 3, c"nvim_echo", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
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
                    let _active = ActiveLstateGuard::enter(lua);
                    let mut ret =
                        reovim_ui::api::vim::nvim_echo(chunks_arr, history, &opts, &mut err);
                    drop(_active);
                    if err.kind != -1 {
                        return nlua_api_error_cold(lua, &mut err, None);
                    }
                    match ret.kind {
                        0 => lua.push_nil(),
                        2 => lua.push_number(ret.data.integer as f64),
                        _ => push_object(lua, &mut ret, 3),
                    }
                    return 1;
                }
            }
        }
        let mut arena = NO_ARENA;
        let mut err_param = None;
        let mut arg3 = KeyDict_echo_opts::default();
        'call: {
            pop_keydict(lua, &mut arg3, &mut err_param, &mut arena, &mut err);
            if err.kind != -1 {
                break 'call;
            }
            let arg2 = pop_boolean(lua);
            if err.kind != -1 {
                err_param = Some(c"history");
                break 'call;
            }
            let arg1 = pop_array(lua, Some(&mut arena), &mut err);
            if err.kind != -1 {
                err_param = Some(c"chunks");
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lua);
            let mut ret =
                reovim_ui::api::vim::nvim_echo(arg1, arg2, &*(&raw const arg3).cast(), &mut err);
            push_object(lua, &mut ret, 3);
            drop(_active);
        }
        nlua_api_finish(lua, &mut arena, &mut err, err_param, 1)
    }
}

extern "C-unwind" fn nlua_api_nvim_get_all_options_info(lua: LuaStack) -> i32 {
    let mut err = NO_ERROR;
    if !nlua_api_prologue(lua, 0, c"nvim_get_all_options_info", 1, &mut err) {
        return nlua_api_error_cold(lua, &mut err, None);
    }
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
        lua.push_cstr(v.name);
        let name_slot = lua.get_top();
        lua.create_table(0, 13);

        // name (reuses outer key string!)
        lua.push_value(k_base);
        lua.push_value(name_slot);
        lua.raw_set(-3);

        // shortname
        lua.push_value(k_base + 1);
        match v.shortname {
            Some(name) => lua.push_cstr(name),
            None => lua.push_value(empty_idx),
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
        match v.default {
            reovim_base::option_table::OptionDefault::Boolean(value) if value.tri_state() == -1 => {
                lua.push_nil()
            }
            reovim_base::option_table::OptionDefault::Boolean(value) => {
                lua.push_bool(value.tri_state() != 0)
            }
            reovim_base::option_table::OptionDefault::Number(value) => {
                lua.push_number(value.get() as f64)
            }
            reovim_base::option_table::OptionDefault::Text { .. } => {
                v.default.read_text(|text| lua.push_cstr(text));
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

fn push_commands_dict(lua: LuaStack, buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>) {
    let buffer = buffer.map_or(core::ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: `buffer` is null (global commands) or a validated `LiveBuffer` pointer.
    // Pushes one Lua table onto `lua` using 15 stack-pinned field keys and `lua_rawset`.
    unsafe {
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
                super::executor::retired::nlua_pushref(lua.as_ptr(), v.preview_ref);
                lua.raw_set(-3);
            }

            // callback
            if v.native_ref != 0 {
                let engine = crate::script::ScriptEngine::Native;
                let copied = crate::script::copy_ref(engine, v.native_ref);
                let mut obj = crate::script::api_object::script_ref_object(engine, copied);
                lua.push_value(k_base + 8);
                push_object(lua, &mut obj, 3);
                lua.raw_set(-3);
                api_luarefs_free_object(obj);
            } else if v.lua_ref != -2 {
                lua.push_value(k_base + 8);
                super::executor::retired::nlua_pushref(lua.as_ptr(), v.lua_ref);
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
                super::executor::retired::nlua_pushref(lua.as_ptr(), v.completion_ref);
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

extern "C-unwind" fn nlua_api_nvim_get_commands(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_get_commands(opts)` (zero Arena/ApiDict).
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 1, c"nvim_get_commands", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        let mut builtin = false;
        if try_parse_get_commands_opts(lua, 1, &mut builtin) && !builtin {
            push_commands_dict(lua, None);
            return 1;
        }
        let mut arena = NO_ARENA;
        let mut err_param = None;
        let mut arg1 = KeyDict_get_commands { builtin: false };
        'call: {
            pop_keydict(lua, &mut arg1, &mut err_param, &mut arena, &mut err);
            if err.kind != -1 {
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lua);
            let ret = reovim_ui::api::command::entry_nvim_get_commands(
                (&raw const arg1).cast(),
                &mut arena,
                &mut err,
            );
            push_dict(lua, ret, 3);
            drop(_active);
        }
        nlua_api_finish(lua, &mut arena, &mut err, err_param, 1)
    }
}

extern "C-unwind" fn nlua_api_nvim_buf_get_commands(lua: LuaStack) -> i32 {
    // SAFETY: Direct Lua C API wrapper for `nvim_buf_get_commands(buffer, opts)` (zero Arena).
    unsafe {
        let mut err = NO_ERROR;
        if !nlua_api_prologue(lua, 2, c"nvim_buf_get_commands", 1, &mut err) {
            return nlua_api_error_cold(lua, &mut err, None);
        }
        let mut builtin = false;
        if lua.type_at(1) == LUA_TNUMBER && try_parse_get_commands_opts(lua, 2, &mut builtin) {
            let num = lua.to_number(1);
            if (num as i32) as f64 == num {
                let handle = num as i32;
                if handle == -1 {
                    if !builtin {
                        push_commands_dict(lua, None);
                        return 1;
                    }
                    // `handle == -1` with `builtin == true` falls through to `entry_nvim_buf_get_commands`
                    // so it raises the exact upstream `builtin=true not implemented` error.
                } else {
                    let Some(buf) = reovim_base::typed_refs::LiveBuffer::from_raw(
                        crate::api::helpers::reovim_api_find_buffer_by_handle(handle, &mut err),
                    ) else {
                        return nlua_api_error_cold(lua, &mut err, None);
                    };
                    if builtin {
                        lua.create_table(0, 0);
                        set_empty_dict_metatable(lua);
                    } else {
                        push_commands_dict(lua, Some(buf));
                    }
                    return 1;
                }
            }
        }
        let mut arena = NO_ARENA;
        let mut err_param = None;
        let mut arg2 = KeyDict_get_commands { builtin: false };
        'call: {
            pop_keydict(lua, &mut arg2, &mut err_param, &mut arena, &mut err);
            if err.kind != -1 {
                break 'call;
            }
            let arg1 = run_conv(lua, &mut err, -1, pop_handle_val);
            if err.kind != -1 {
                err_param = Some(c"buf");
                break 'call;
            }
            let _active = ActiveLstateGuard::enter(lua);
            let ret = reovim_ui::api::command::entry_nvim_buf_get_commands(
                arg1,
                (&raw const arg2).cast(),
                &mut arena,
                &mut err,
            );
            push_dict(lua, ret, 3);
            drop(_active);
        }
        nlua_api_finish(lua, &mut arena, &mut err, err_param, 1)
    }
}

extern "C-unwind" fn nlua_api_nvim_set_current_buf(lua: LuaStack) -> i32 {
    let mut err = NO_ERROR;
    if !nlua_api_prologue(lua, 1, c"nvim_set_current_buf", 3, &mut err) {
        return nlua_api_error_cold(lua, &mut err, None);
    }
    let buf = run_conv(lua, &mut err, -1, |lua| read_handle_at(lua, 1));
    if err.kind != -1 {
        return nlua_api_error_cold(lua, &mut err, Some(b"buf"));
    }
    let _active = ActiveLstateGuard::enter(lua);
    reovim_ui::api::vim::nvim_set_current_buf(buf, &mut err);
    drop(_active);
    if err.kind != -1 {
        return nlua_api_error_cold(lua, &mut err, None);
    }
    0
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
