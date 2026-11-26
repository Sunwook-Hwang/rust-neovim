// Rust port of libmpack Lua binding (`upstream/neovim/src/mpack/lmpack.c`).
//
// Copyright (c) 2016 Thiago de Arruda
//
// Permission is hereby granted, free of charge, to any person
// obtaining a copy of this software and associated documentation
// files (the "Software"), to deal in the Software without
// restriction, including without limitation the rights to use,
// copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the
// Software is furnished to do so, subject to the following
// conditions:
//
// The above copyright notice and this permission notice shall be
// included in all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES
// OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
// NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT
// HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
// WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
// OTHER DEALINGS IN THE SOFTWARE.

//! LuaJIT `vim.mpack` binding (`luaopen_mpack`), replacing `upstream/neovim/src/mpack/lmpack.c`.

use super::{
    MPACK_EOF, MPACK_ERROR, MPACK_MAX_OBJECT_DEPTH, MPACK_NOMEM, MPACK_OK, MPACK_RPC_NOTIFICATION,
    MPACK_RPC_REQUEST, MPACK_RPC_RESPONSE, MPACK_TOKEN_ARRAY, MPACK_TOKEN_BIN, MPACK_TOKEN_BOOLEAN,
    MPACK_TOKEN_CHUNK, MPACK_TOKEN_EXT, MPACK_TOKEN_FLOAT, MPACK_TOKEN_MAP, MPACK_TOKEN_NIL,
    MPACK_TOKEN_SINT, MPACK_TOKEN_STR, MPACK_TOKEN_UINT, RpcMessage, RpcSession, Token,
    UnpackerReader, pack_array, pack_bin, pack_boolean, pack_ext, pack_map, pack_nil, pack_number,
    pack_str, read_slice, unpack_boolean, unpack_number, write_token,
};
use crate::ffi::luajit::{
    lua_call, lua_checkstack, lua_createtable, lua_getfield, lua_getmetatable, lua_gettable,
    lua_gettop, lua_insert, lua_isnumber, lua_isstring, lua_newuserdata, lua_next, lua_objlen,
    lua_pushboolean, lua_pushcclosure, lua_pushinteger, lua_pushlstring, lua_pushnil,
    lua_pushnumber, lua_pushstring, lua_pushvalue, lua_rawequal, lua_rawgeti, lua_rawset,
    lua_rawseti, lua_remove, lua_replace, lua_setfield, lua_setmetatable, lua_settable, lua_settop,
    lua_toboolean, lua_tolstring, lua_tonumber, lua_type, luaL_argerror, luaL_checklstring,
    luaL_checknumber, luaL_checkudata, luaL_error, luaL_newmetatable, luaL_ref, luaL_register,
    luaL_unref,
};
use crate::lua::converter::State;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const LUA_REGISTRYINDEX: i32 = -10000;
const LUA_NOREF: i32 = -2;
const LUA_REFNIL: i32 = -1;

const LUA_TNIL: i32 = 0;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;
const LUA_TFUNCTION: i32 = 6;
const LUA_TUSERDATA: i32 = 7;

const UNPACKER_META_NAME: &CStr = c"mpack.Unpacker";
const PACKER_META_NAME: &CStr = c"mpack.Packer";
const SESSION_META_NAME: &CStr = c"mpack.Session";
const NIL_NAME: &CStr = c"mpack.NIL";
const EMPTY_DICT_NAME: &CStr = c"mpack.empty_dict";

#[repr(C)]
struct LuaReg {
    name: *const u8,
    func: Option<unsafe extern "C-unwind" fn(*mut State) -> i32>,
}

// SAFETY: `LuaReg` only holds static C string pointers and function pointers.
unsafe impl Sync for LuaReg {}

#[derive(Clone, Copy)]
struct StackNode {
    tok: Token,
    pos: usize,
    key_visited: bool,
    on_stack: bool,
    ref0: i32,
    ref1: i32,
}

impl Default for StackNode {
    fn default() -> Self {
        Self {
            tok: Token::default(),
            pos: 0,
            key_visited: false,
            on_stack: false,
            ref0: LUA_NOREF,
            ref1: LUA_NOREF,
        }
    }
}

struct UnpackerState {
    reader: UnpackerReader,
    stack: Vec<StackNode>,
    exiting: bool,
    max_depth: Option<usize>,
    reg: i32,
    ext: i32,
    mtdict: i32,
    unpacking: bool,
    string_buf: Vec<u8>,
    direct_chunk: Option<(*const u8, usize)>,
    /// Input bytes of the current `unpacker_parse_slice` call not yet spent on table
    /// pre-sizing; see `presize`.
    presize_budget: usize,
}

#[derive(Clone, Copy)]
enum PackFrame {
    Array {
        on_stack: bool,
        /// Lua stack index when `on_stack == true`, or `p.reg` ref when `on_stack == false`.
        table_loc: i32,
        pos: usize,
        len: usize,
    },
    Map {
        on_stack: bool,
        /// Lua stack index when `on_stack == true`, or `p.reg` ref when `on_stack == false`.
        table_loc: i32,
        /// Unused when `on_stack == true` (key lives at `table_loc + 1`); `p.reg` ref when `on_stack == false`.
        key_ref: i32,
        pos: usize,
        len: usize,
        need_val: bool,
    },
}

impl PackFrame {
    #[inline]
    fn table_loc(self) -> (bool, i32) {
        match self {
            Self::Array {
                on_stack,
                table_loc,
                ..
            }
            | Self::Map {
                on_stack,
                table_loc,
                ..
            } => (on_stack, table_loc),
        }
    }
}

struct PackerState {
    frames: Vec<PackFrame>,
    max_depth: Option<usize>,
    reg: i32,
    ext: i32,
    mtdict: i32,
    packing: bool,
    is_bin: bool,
    is_bin_fn: i32,
}

struct SessionState {
    reg: i32,
    session: RpcSession,
    unpacked_type: i32,
    unpacked_msg: RpcMessage,
    method_or_error: i32,
    args_or_result: i32,
    unpacker: i32,
}

#[repr(C)]
struct UnpackerBox {
    inner: *mut UnpackerState,
}

#[repr(C)]
struct PackerBox {
    inner: *mut PackerState,
}

#[repr(C)]
struct SessionBox {
    inner: *mut SessionState,
}

#[inline]
unsafe fn lua_pop(l: *mut State, n: i32) {
    unsafe { lua_settop(l, -n - 1) }
}

#[inline]
unsafe fn lua_newtable(l: *mut State) {
    unsafe { lua_createtable(l, 0, 0) }
}

#[inline]
unsafe fn lua_isnil(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) == LUA_TNIL }
}

#[inline]
unsafe fn lua_istable(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) == LUA_TTABLE }
}

#[inline]
unsafe fn lua_isfunction(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) == LUA_TFUNCTION }
}

#[inline]
unsafe fn lua_isboolean(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) == LUA_TBOOLEAN }
}

#[inline]
unsafe fn lua_isuserdata(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) == LUA_TUSERDATA }
}

#[inline]
unsafe fn lua_isnoneornil(l: *mut State, idx: i32) -> bool {
    unsafe { lua_type(l, idx) <= 0 }
}

#[inline]
unsafe fn lua_error_msg(l: *mut State, msg: &CStr) -> i32 {
    unsafe { luaL_error(l, c"%s".as_ptr().cast(), msg.as_ptr()) }
}

unsafe fn lmpack_ref(l: *mut State, reg: i32) -> i32 {
    unsafe {
        lua_rawgeti(l, LUA_REGISTRYINDEX, reg);
        lua_pushvalue(l, -2);
        let rv = luaL_ref(l, -2);
        lua_pop(l, 2);
        rv
    }
}

unsafe fn lmpack_unref(l: *mut State, reg: i32, r: i32) {
    unsafe {
        lua_rawgeti(l, LUA_REGISTRYINDEX, reg);
        luaL_unref(l, -1, r);
        lua_pop(l, 1);
    }
}

unsafe fn lmpack_geti(l: *mut State, reg: i32, r: i32) {
    unsafe {
        lua_rawgeti(l, LUA_REGISTRYINDEX, reg);
        lua_rawgeti(l, -1, r);
        lua_replace(l, -2);
    }
}

unsafe fn lmpack_shallow_copy(l: *mut State) {
    unsafe {
        lua_newtable(l);
        lua_pushnil(l);
        while lua_next(l, -3) != 0 {
            lua_pushvalue(l, -2);
            lua_insert(l, -2);
            lua_settable(l, -4);
        }
        lua_remove(l, -2);
    }
}

unsafe fn lmpack_isunpacker(l: *mut State, index: i32) -> bool {
    unsafe {
        if !lua_isuserdata(l, index) || lua_getmetatable(l, index) == 0 {
            return false;
        }
        lua_getfield(l, LUA_REGISTRYINDEX, UNPACKER_META_NAME.as_ptr().cast());
        let rv = lua_rawequal(l, -1, -2) != 0;
        lua_pop(l, 2);
        rv
    }
}

unsafe fn lmpack_objlen(l: *mut State, is_array: Option<&mut bool>) -> u32 {
    unsafe {
        if lua_type(l, -1) != LUA_TTABLE {
            let len = lua_objlen(l, -1);
            return len.min(u32::MAX as usize) as u32;
        }
        let mut len: usize = 0;
        let mut max: usize = 0;
        let mut isarr = true;
        lua_pushnil(l);
        while lua_next(l, -2) != 0 {
            lua_pop(l, 1);
            if isarr && lua_type(l, -1) == LUA_TNUMBER {
                let n = lua_tonumber(l, -1);
                if n > 0.0 && (n as usize) as f64 == n {
                    let ni = n as usize;
                    if ni > max {
                        max = ni;
                    }
                } else {
                    isarr = false;
                }
            } else {
                isarr = false;
            }
            len += 1;
        }
        if len > 0
            && let Some(flag) = is_array
        {
            *flag = isarr && max == len;
        }
        len.min(u32::MAX as usize) as u32
    }
}

unsafe fn check_unpacker(l: *mut State, index: i32) -> &'static mut UnpackerState {
    unsafe {
        let bx =
            luaL_checkudata(l, index, UNPACKER_META_NAME.as_ptr().cast()).cast::<UnpackerBox>();
        if (*bx).inner.is_null() {
            luaL_error(l, c"mpack.Unpacker already finalized".as_ptr().cast());
        }
        &mut *(*bx).inner
    }
}

unsafe fn check_packer(l: *mut State, index: i32) -> &'static mut PackerState {
    unsafe {
        let bx = luaL_checkudata(l, index, PACKER_META_NAME.as_ptr().cast()).cast::<PackerBox>();
        if (*bx).inner.is_null() {
            luaL_error(l, c"mpack.Packer already finalized".as_ptr().cast());
        }
        &mut *(*bx).inner
    }
}

unsafe fn check_session(l: *mut State, index: i32) -> &'static mut SessionState {
    unsafe {
        let bx = luaL_checkudata(l, index, SESSION_META_NAME.as_ptr().cast()).cast::<SessionBox>();
        if (*bx).inner.is_null() {
            luaL_error(l, c"mpack.Session already finalized".as_ptr().cast());
        }
        &mut *(*bx).inner
    }
}

// ---------------------------------------------------------------------------
// Unpacker core (enter / exit / streaming parse)
// ---------------------------------------------------------------------------

/// Table pre-size for a container whose header claims `claimed` elements of at least
/// `min_bytes` input bytes each. Header lengths are untrusted and nested headers can all
/// claim the same remaining input, so the hint is paid from a budget of the input bytes of
/// the current parse call. Honest input keeps its full pre-size; lying headers reserve at
/// most one slot per input byte.
fn presize(budget: &mut usize, claimed: usize, min_bytes: usize) -> i32 {
    let n = claimed.min(65_536).min(*budget / min_bytes);
    *budget -= n * min_bytes;
    n as i32
}

unsafe fn unpacker_enter(l: *mut State, u: &mut UnpackerState, idx: usize, nil_idx: i32) {
    unsafe {
        let tok = u.stack[idx].tok;
        match tok.kind {
            MPACK_TOKEN_NIL => lua_pushvalue(l, nil_idx),
            MPACK_TOKEN_BOOLEAN => lua_pushboolean(l, i32::from(unpack_boolean(tok))),
            MPACK_TOKEN_UINT | MPACK_TOKEN_SINT | MPACK_TOKEN_FLOAT => {
                lua_pushnumber(l, unpack_number(tok));
            }
            MPACK_TOKEN_CHUNK => {
                let len = tok.length as usize;
                let single_chunk = u.string_buf.is_empty()
                    && u.direct_chunk.is_none()
                    && idx > 0
                    && tok.length == u.stack[idx - 1].tok.length;
                if single_chunk {
                    u.direct_chunk = Some((tok.data.chunk_ptr, len));
                } else {
                    if let Some((prev_ptr, prev_len)) = u.direct_chunk.take() {
                        let prev = core::slice::from_raw_parts(prev_ptr, prev_len);
                        if u.string_buf.try_reserve(prev_len + len).is_err() {
                            luaL_error(l, c"out of memory".as_ptr().cast());
                        }
                        u.string_buf.extend_from_slice(prev);
                    }
                    let chunk = core::slice::from_raw_parts(tok.data.chunk_ptr, len);
                    if u.string_buf.try_reserve(chunk.len()).is_err() {
                        luaL_error(l, c"out of memory".as_ptr().cast());
                    }
                    u.string_buf.extend_from_slice(chunk);
                }
            }
            MPACK_TOKEN_BIN | MPACK_TOKEN_STR | MPACK_TOKEN_EXT => {
                u.direct_chunk = None;
                u.string_buf.clear();
            }
            MPACK_TOKEN_ARRAY => {
                let narr = presize(&mut u.presize_budget, tok.length as usize, 1);
                lua_createtable(l, narr, 0);
                if u.reg == LUA_NOREF || lua_checkstack(l, 16) != 0 {
                    u.stack[idx].on_stack = true;
                    u.stack[idx].ref0 = lua_gettop(l);
                } else {
                    u.stack[idx].on_stack = false;
                    u.stack[idx].ref0 = lmpack_ref(l, u.reg);
                }
            }
            MPACK_TOKEN_MAP => {
                // A map entry is a key and a value: at least 2 input bytes.
                let nrec = presize(&mut u.presize_budget, tok.length as usize, 2);
                lua_createtable(l, 0, nrec);
                if u.reg == LUA_NOREF || lua_checkstack(l, 16) != 0 {
                    u.stack[idx].on_stack = true;
                    u.stack[idx].ref0 = lua_gettop(l);
                } else {
                    u.stack[idx].on_stack = false;
                    u.stack[idx].ref0 = lmpack_ref(l, u.reg);
                }
            }
            _ => {}
        }
    }
}

unsafe fn unpacker_exit(l: *mut State, u: &mut UnpackerState, node: StackNode, mtdict_idx: i32) {
    unsafe {
        let tok = node.tok;
        match tok.kind {
            MPACK_TOKEN_BIN | MPACK_TOKEN_STR | MPACK_TOKEN_EXT => {
                if let Some((ptr, len)) = u.direct_chunk.take() {
                    lua_pushlstring(l, ptr, len);
                } else {
                    lua_pushlstring(l, u.string_buf.as_ptr(), u.string_buf.len());
                    u.string_buf.clear();
                }
                if tok.kind == MPACK_TOKEN_EXT && u.ext != LUA_NOREF {
                    lua_checkstack(l, 6);
                    let ext_type = tok.data.ext_type;
                    lmpack_geti(l, u.reg, u.ext);
                    lua_rawgeti(l, -1, ext_type);
                    if lua_isfunction(l, -1) {
                        lua_pushinteger(l, ext_type as isize);
                        lua_pushvalue(l, -4);
                        lua_call(l, 2, 1);
                        lua_replace(l, -3);
                    } else {
                        lua_pop(l, 1);
                    }
                    lua_pop(l, 1);
                }
            }
            MPACK_TOKEN_ARRAY | MPACK_TOKEN_MAP => {
                if !node.on_stack {
                    lmpack_geti(l, u.reg, node.ref0);
                    lmpack_unref(l, u.reg, node.ref0);
                }
                if !node.key_visited && tok.kind == MPACK_TOKEN_MAP {
                    lua_pushvalue(l, mtdict_idx);
                    lua_setmetatable(l, -2);
                }
            }
            _ => {}
        }

        if let Some(parent) = u.stack.last_mut()
            && parent.tok.kind < MPACK_TOKEN_BIN
        {
            if parent.on_stack {
                let parent_idx = parent.ref0;
                if parent.tok.kind == MPACK_TOKEN_ARRAY {
                    if parent.pos <= i32::MAX as usize {
                        lua_rawseti(l, parent_idx, parent.pos as i32);
                    } else {
                        lua_pushnumber(l, parent.pos as f64);
                        lua_insert(l, -2);
                        lua_settable(l, parent_idx);
                    }
                } else if parent.key_visited {
                    // Key is on top of stack; leave it live for the paired value.
                    parent.ref1 = lua_gettop(l);
                } else {
                    // Stack top is `[..., key, val]`; insert into `parent_idx` and pop both.
                    lua_rawset(l, parent_idx);
                }
            } else {
                // Registry fallback when Lua stack headroom was exhausted at extreme depth.
                lmpack_geti(l, u.reg, parent.ref0);
                if parent.tok.kind == MPACK_TOKEN_ARRAY {
                    if parent.pos <= i32::MAX as usize {
                        lua_pushvalue(l, -2);
                        lua_rawseti(l, -2, parent.pos as i32);
                    } else {
                        lua_pushnumber(l, parent.pos as f64);
                        lua_pushvalue(l, -3);
                        lua_settable(l, -3);
                    }
                } else if parent.key_visited {
                    lua_pushvalue(l, -2);
                    parent.ref1 = lmpack_ref(l, u.reg);
                } else {
                    lmpack_geti(l, u.reg, parent.ref1);
                    lmpack_unref(l, u.reg, parent.ref1);
                    lua_pushvalue(l, -3);
                    lua_rawset(l, -3);
                }
                lua_pop(l, 2);
            }
        }
    }
}

unsafe fn unpacker_spill_stack(l: *mut State, u: &mut UnpackerState) {
    unsafe {
        if u.reg == LUA_NOREF || u.stack.is_empty() {
            return;
        }
        for node in u.stack.iter_mut().rev() {
            if !node.on_stack {
                continue;
            }
            if node.tok.kind == MPACK_TOKEN_MAP && node.key_visited {
                node.ref1 = lmpack_ref(l, u.reg);
            }
            if node.tok.kind == MPACK_TOKEN_ARRAY || node.tok.kind == MPACK_TOKEN_MAP {
                node.ref0 = lmpack_ref(l, u.reg);
            }
            node.on_stack = false;
        }
    }
}

unsafe fn unpacker_pop(u: &mut UnpackerState) -> Option<StackNode> {
    let top = u.stack.last()?;
    if top.tok.kind > MPACK_TOKEN_CHUNK && top.pos < top.tok.length as usize {
        return None;
    }
    let popped = u.stack.pop().unwrap();
    if let Some(parent) = u.stack.last_mut() {
        if popped.tok.kind == MPACK_TOKEN_CHUNK {
            parent.pos += popped.tok.length as usize;
        } else if parent.tok.kind == MPACK_TOKEN_MAP {
            if parent.key_visited {
                parent.pos += 1;
            }
            parent.key_visited = !parent.key_visited;
        } else {
            parent.pos += 1;
        }
    }
    Some(popped)
}

unsafe fn unpacker_parse_slice(l: *mut State, u: &mut UnpackerState, buf: &[u8]) -> (i32, usize) {
    u.presize_budget = buf.len();
    unsafe {
        lua_checkstack(l, 16);
        let base_top = lua_gettop(l);
        if u.reg != LUA_NOREF {
            lmpack_geti(l, u.reg, u.mtdict);
        } else {
            lua_getfield(l, LUA_REGISTRYINDEX, EMPTY_DICT_NAME.as_ptr().cast());
        }
        let mtdict_idx = base_top + 1;
        lua_getfield(l, LUA_REGISTRYINDEX, NIL_NAME.as_ptr().cast());
        let nil_idx = base_top + 2;

        // Restore any containers/keys spilled to `u.reg` by a previous streaming pause/error.
        if !u.stack.is_empty() {
            debug_assert!(u.reg != LUA_NOREF);
            for node in &mut u.stack {
                if (node.tok.kind == MPACK_TOKEN_ARRAY || node.tok.kind == MPACK_TOKEN_MAP)
                    && !node.on_stack
                    && lua_checkstack(l, 16) != 0
                {
                    lmpack_geti(l, u.reg, node.ref0);
                    lmpack_unref(l, u.reg, node.ref0);
                    node.ref0 = lua_gettop(l);
                    if node.tok.kind == MPACK_TOKEN_MAP && node.key_visited {
                        lmpack_geti(l, u.reg, node.ref1);
                        lmpack_unref(l, u.reg, node.ref1);
                        node.ref1 = lua_gettop(l);
                    }
                    node.on_stack = true;
                }
            }
        }

        let mut pos = 0usize;
        let mut status = MPACK_EOF;
        while pos < buf.len() && status != MPACK_OK {
            let saved = pos;
            let (st, n, tok) = read_slice(&mut u.reader, &buf[pos..]);
            pos += n;
            if st == MPACK_EOF {
                status = MPACK_EOF;
                continue;
            }
            if st == MPACK_ERROR {
                unpacker_spill_stack(l, u);
                lua_settop(l, base_top);
                return (MPACK_ERROR, saved);
            }
            if let Some(limit) = u.max_depth
                && u.stack.len() >= limit
            {
                unpacker_spill_stack(l, u);
                lua_settop(l, base_top);
                return (MPACK_NOMEM, saved);
            }
            let idx = u.stack.len();
            u.stack.push(StackNode {
                tok,
                ..StackNode::default()
            });
            // Children of this token must fit in the bytes left after it.
            u.presize_budget = u.presize_budget.min(buf.len() - pos);
            unpacker_enter(l, u, idx, nil_idx);
            u.exiting = true;
            while u.exiting {
                u.exiting = false;
                while let Some(node) = unpacker_pop(u) {
                    unpacker_exit(l, u, node, mtdict_idx);
                    if u.stack.is_empty() {
                        status = MPACK_OK;
                        break;
                    }
                }
            }
        }

        if status == MPACK_OK {
            lua_replace(l, mtdict_idx);
            lua_settop(l, mtdict_idx);
        } else {
            unpacker_spill_stack(l, u);
            lua_settop(l, base_top);
        }
        (status, pos)
    }
}

unsafe fn unpacker_unpack_str(l: *mut State, u: &mut UnpackerState, buf: &[u8]) -> (i32, usize) {
    unsafe {
        if u.unpacking {
            lua_error_msg(
                l,
                c"Unpacker instance already working. Use another Unpacker or mpack.decode() if you need to decode from the ext handler",
            );
        }
        u.unpacking = true;
        let (rv, consumed) = unpacker_parse_slice(l, u, buf);
        u.unpacking = false;
        if rv == MPACK_ERROR {
            lua_error_msg(l, c"invalid msgpack string");
        }
        (rv, consumed)
    }
}

// ---------------------------------------------------------------------------
// Packer core (enter / exit / unparse into Vec<u8>)
// ---------------------------------------------------------------------------

unsafe fn packer_unparse(
    l: *mut State,
    p: &mut PackerState,
    root_idx: i32,
    out: &mut Vec<u8>,
) -> i32 {
    unsafe {
        lua_checkstack(l, 16);
        let base_top = lua_gettop(l);
        if p.reg != LUA_NOREF && p.mtdict != LUA_NOREF {
            lmpack_geti(l, p.reg, p.mtdict);
        } else {
            lua_getfield(l, LUA_REGISTRYINDEX, EMPTY_DICT_NAME.as_ptr().cast());
        }
        let mtdict_idx = base_top + 1;
        lua_getfield(l, LUA_REGISTRYINDEX, NIL_NAME.as_ptr().cast());
        let nil_idx = base_top + 2;

        p.frames.clear();
        lua_pushvalue(l, root_idx);
        let mut have_value = true;

        loop {
            if !have_value {
                let Some(top) = p.frames.last_mut() else {
                    lua_settop(l, base_top);
                    return MPACK_OK;
                };
                match top {
                    PackFrame::Array {
                        on_stack,
                        table_loc,
                        pos,
                        len,
                    } => {
                        if *pos >= *len {
                            let (stk, tloc) = (*on_stack, *table_loc);
                            p.frames.pop();
                            if stk {
                                lua_settop(l, tloc - 1);
                            } else {
                                lmpack_unref(l, p.reg, tloc);
                            }
                            continue;
                        }
                        *pos += 1;
                        let p_val = *pos;
                        let (stk, tloc) = (*on_stack, *table_loc);
                        if stk {
                            if p_val <= i32::MAX as usize {
                                lua_rawgeti(l, tloc, p_val as i32);
                            } else {
                                lua_pushnumber(l, p_val as f64);
                                lua_gettable(l, tloc);
                            }
                        } else {
                            lmpack_geti(l, p.reg, tloc);
                            if p_val <= i32::MAX as usize {
                                lua_rawgeti(l, -1, p_val as i32);
                            } else {
                                lua_pushnumber(l, p_val as f64);
                                lua_gettable(l, -2);
                            }
                            lua_remove(l, -2);
                        }
                    }
                    PackFrame::Map {
                        on_stack,
                        table_loc,
                        key_ref,
                        pos,
                        len,
                        need_val,
                    } => {
                        if *on_stack {
                            if *need_val {
                                // Value is already at `table_loc + 2` (top of stack).
                                *pos += 1;
                                *need_val = false;
                            } else if *pos >= *len {
                                let tloc = *table_loc;
                                p.frames.pop();
                                lua_settop(l, tloc - 1);
                                continue;
                            } else {
                                let tloc = *table_loc;
                                // Top of stack is `table_loc + 1` (previous key, or nil).
                                let res = lua_next(l, tloc);
                                debug_assert!(res != 0);
                                // Now `table_loc + 1` = key, `table_loc + 2` = val.
                                *need_val = true;
                                lua_pushvalue(l, tloc + 1);
                            }
                        } else if !*need_val && *pos >= *len {
                            let (tref, kref) = (*table_loc, *key_ref);
                            p.frames.pop();
                            lmpack_unref(l, p.reg, tref);
                            lmpack_unref(l, p.reg, kref);
                            continue;
                        } else {
                            let (tref, kref) = (*table_loc, *key_ref);
                            lmpack_geti(l, p.reg, tref);
                            lmpack_geti(l, p.reg, kref);
                            let res = lua_next(l, -2);
                            debug_assert!(res != 0);
                            if *need_val {
                                lmpack_unref(l, p.reg, kref);
                                lua_pushvalue(l, -2);
                                *key_ref = lmpack_ref(l, p.reg);
                                lua_replace(l, -2);
                                *pos += 1;
                                *need_val = false;
                            } else {
                                lua_pop(l, 1);
                                *need_val = true;
                            }
                            lua_remove(l, -2);
                        }
                    }
                }
            }
            have_value = false;

            if let Some(limit) = p.max_depth
                && p.frames.len() >= limit
            {
                lua_settop(l, base_top);
                return MPACK_NOMEM;
            }

            let ty = lua_type(l, -1);
            match ty {
                LUA_TBOOLEAN => {
                    let tok = pack_boolean(lua_toboolean(l, -1) != 0);
                    let _ = write_token(&tok, out);
                    lua_pop(l, 1);
                }
                LUA_TNUMBER => {
                    let tok = pack_number(lua_tonumber(l, -1));
                    let _ = write_token(&tok, out);
                    lua_pop(l, 1);
                }
                LUA_TSTRING => {
                    let mut is_bin = p.is_bin;
                    if is_bin && p.is_bin_fn != LUA_NOREF {
                        lua_checkstack(l, 4);
                        lmpack_geti(l, p.reg, p.is_bin_fn);
                        lua_pushvalue(l, -2);
                        lua_call(l, 1, 1);
                        is_bin = lua_toboolean(l, -1) != 0;
                        lua_pop(l, 1);
                    }
                    let mut slen: usize = 0;
                    let ptr = lua_tolstring(l, -1, &raw mut slen);
                    let len = slen.min(u32::MAX as usize) as u32;
                    if let Some(limit) = p.max_depth
                        && len > 0
                        && p.frames.len() + 1 >= limit
                    {
                        lua_settop(l, base_top);
                        return MPACK_NOMEM;
                    }
                    let tok = if is_bin { pack_bin(len) } else { pack_str(len) };
                    let _ = write_token(&tok, out);
                    if len > 0 {
                        let bytes = core::slice::from_raw_parts(ptr, len as usize);
                        out.extend_from_slice(bytes);
                    }
                    lua_pop(l, 1);
                }
                LUA_TTABLE => {
                    let has_meta = lua_getmetatable(l, -1) != 0;
                    let mut has_mtdict = false;
                    if has_meta && (p.reg == LUA_NOREF || p.mtdict != LUA_NOREF) {
                        has_mtdict = lua_rawequal(l, -1, mtdict_idx) != 0;
                    }
                    let mut encoded_ext = false;
                    if p.ext != LUA_NOREF && has_meta && !has_mtdict {
                        lua_checkstack(l, 6);
                        lmpack_geti(l, p.reg, p.ext);
                        lua_pushvalue(l, -2);
                        lua_gettable(l, -2);
                        if lua_isfunction(l, -1) {
                            lua_pushvalue(l, -4);
                            lua_call(l, 1, 2);
                            let ext = lua_tonumber(l, -2);
                            if lua_isnumber(l, -2) == 0
                                || ext < 0.0
                                || ext > 127.0
                                || (ext as i32) as f64 != ext
                            {
                                lua_error_msg(
                                    l,
                                    c"the first result from ext packer must be an integer between 0 and 127",
                                );
                            }
                            if lua_isstring(l, -1) == 0 {
                                lua_error_msg(
                                    l,
                                    c"the second result from ext packer must be a string",
                                );
                            }
                            let mut slen: usize = 0;
                            let ptr = lua_tolstring(l, -1, &raw mut slen);
                            let len = slen.min(u32::MAX as usize) as u32;
                            if let Some(limit) = p.max_depth
                                && len > 0
                                && p.frames.len() + 1 >= limit
                            {
                                lua_settop(l, base_top);
                                return MPACK_NOMEM;
                            }
                            let tok = pack_ext(ext as i32, len);
                            let _ = write_token(&tok, out);
                            if len > 0 {
                                let bytes = core::slice::from_raw_parts(ptr, len as usize);
                                out.extend_from_slice(bytes);
                            }
                            // Pop: ext_str, ext_type, ext_table, metatable, table.
                            lua_pop(l, 5);
                            encoded_ext = true;
                        } else {
                            // Pop non-function result and ext_table.
                            lua_pop(l, 2);
                        }
                    }
                    if !encoded_ext {
                        if has_meta {
                            lua_pop(l, 1);
                        }
                        let val_idx = lua_gettop(l);
                        let mut is_cycle = false;
                        for anc in p.frames.iter().rev() {
                            let (stk, loc) = anc.table_loc();
                            let eq = if stk {
                                lua_rawequal(l, loc, val_idx) != 0
                            } else {
                                lmpack_geti(l, p.reg, loc);
                                let r = lua_rawequal(l, -1, val_idx) != 0;
                                lua_pop(l, 1);
                                r
                            };
                            if eq {
                                is_cycle = true;
                                break;
                            }
                        }
                        if is_cycle {
                            let tok = pack_nil();
                            let _ = write_token(&tok, out);
                            lua_pop(l, 1);
                        } else {
                            let mut is_array = !has_mtdict;
                            let len = lmpack_objlen(l, Some(&mut is_array));
                            let tok = if is_array {
                                pack_array(len)
                            } else {
                                pack_map(len)
                            };
                            let _ = write_token(&tok, out);
                            if len == 0 {
                                lua_pop(l, 1);
                            } else if is_array {
                                if p.reg == LUA_NOREF || lua_checkstack(l, 16) != 0 {
                                    p.frames.push(PackFrame::Array {
                                        on_stack: true,
                                        table_loc: val_idx,
                                        pos: 0,
                                        len: len as usize,
                                    });
                                } else {
                                    let tref = lmpack_ref(l, p.reg);
                                    p.frames.push(PackFrame::Array {
                                        on_stack: false,
                                        table_loc: tref,
                                        pos: 0,
                                        len: len as usize,
                                    });
                                }
                            } else if p.reg == LUA_NOREF || lua_checkstack(l, 16) != 0 {
                                lua_pushnil(l);
                                p.frames.push(PackFrame::Map {
                                    on_stack: true,
                                    table_loc: val_idx,
                                    key_ref: LUA_NOREF,
                                    pos: 0,
                                    len: len as usize,
                                    need_val: false,
                                });
                            } else {
                                let tref = lmpack_ref(l, p.reg);
                                p.frames.push(PackFrame::Map {
                                    on_stack: false,
                                    table_loc: tref,
                                    key_ref: LUA_REFNIL,
                                    pos: 0,
                                    len: len as usize,
                                    need_val: false,
                                });
                            }
                        }
                    }
                }
                LUA_TUSERDATA if lua_rawequal(l, -1, nil_idx) != 0 => {
                    let tok = pack_nil();
                    let _ = write_token(&tok, out);
                    lua_pop(l, 1);
                }
                other => {
                    luaL_error(
                        l,
                        c"can't serialize object of type %d".as_ptr().cast(),
                        other,
                    );
                    unreachable!()
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Lua C-API entrypoints (Unpacker, Packer, Session, encode, decode, NIL)
// ---------------------------------------------------------------------------

unsafe extern "C-unwind" fn lmpack_unpacker_new(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) > 1 {
            return lua_error_msg(l, c"expecting at most 1 table argument");
        }
        let ud = lua_newuserdata(l, size_of::<UnpackerBox>()).cast::<UnpackerBox>();
        lua_newtable(l);
        let reg = luaL_ref(l, LUA_REGISTRYINDEX);
        lua_getfield(l, LUA_REGISTRYINDEX, EMPTY_DICT_NAME.as_ptr().cast());
        let mtdict = lmpack_ref(l, reg);
        let mut ext = LUA_NOREF;
        if lua_istable(l, 1) {
            lua_getfield(l, 1, c"ext".as_ptr().cast());
            if !lua_isnil(l, -1) {
                if !lua_istable(l, -1) {
                    luaL_unref(l, LUA_REGISTRYINDEX, reg);
                    return lua_error_msg(l, c"\"ext\" option must be a table");
                }
                lmpack_shallow_copy(l);
            }
            ext = lmpack_ref(l, reg);
        }
        let state = Box::new(UnpackerState {
            reader: UnpackerReader::default(),
            stack: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            exiting: false,
            max_depth: None,
            reg,
            ext,
            mtdict,
            unpacking: false,
            string_buf: Vec::new(),
            direct_chunk: None,
            presize_budget: 0,
        });
        (*ud).inner = Box::into_raw(state);
        lua_getfield(l, LUA_REGISTRYINDEX, UNPACKER_META_NAME.as_ptr().cast());
        lua_setmetatable(l, -2);
        1
    }
}

unsafe extern "C-unwind" fn lmpack_unpacker_delete(l: *mut State) -> i32 {
    unsafe {
        let bx = luaL_checkudata(l, 1, UNPACKER_META_NAME.as_ptr().cast()).cast::<UnpackerBox>();
        if !(*bx).inner.is_null() {
            let state = Box::from_raw((*bx).inner);
            (*bx).inner = ptr::null_mut();
            if state.ext != LUA_NOREF {
                lmpack_unref(l, state.reg, state.ext);
            }
            luaL_unref(l, LUA_REGISTRYINDEX, state.reg);
        }
        0
    }
}

unsafe extern "C-unwind" fn lmpack_unpacker_unpack(l: *mut State) -> i32 {
    unsafe {
        let argc = lua_gettop(l);
        if !(2..=3).contains(&argc) {
            return lua_error_msg(l, c"expecting between 2 and 3 arguments");
        }
        let u = check_unpacker(l, 1);
        let mut len: usize = 0;
        let ptr = luaL_checklstring(l, 2, &raw mut len);
        let startpos = if argc == 3 {
            luaL_checknumber(l, 3)
        } else {
            1.0
        };
        if startpos <= 0.0 {
            return luaL_argerror(
                l,
                3,
                c"start position must be greater than zero".as_ptr().cast(),
            );
        }
        if (startpos as usize) as f64 != startpos {
            return luaL_argerror(l, 3, c"start position must be an integer".as_ptr().cast());
        }
        let start = startpos as usize;
        if start > len {
            return luaL_argerror(
                l,
                3,
                c"start position must be less than or equal to the input string length"
                    .as_ptr()
                    .cast(),
            );
        }
        let offset = start - 1;
        let slice = if len == 0 {
            &[]
        } else {
            &core::slice::from_raw_parts(ptr, len)[offset..]
        };
        let (result, consumed) = unpacker_unpack_str(l, u, slice);
        if result == MPACK_EOF {
            lua_pushnil(l);
        }
        lua_pushinteger(l, (offset + consumed + 1) as isize);
        2
    }
}

unsafe extern "C-unwind" fn lmpack_packer_new(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) > 1 {
            return lua_error_msg(l, c"expecting at most 1 table argument");
        }
        let ud = lua_newuserdata(l, size_of::<PackerBox>()).cast::<PackerBox>();
        lua_newtable(l);
        let reg = luaL_ref(l, LUA_REGISTRYINDEX);
        lua_getfield(l, LUA_REGISTRYINDEX, EMPTY_DICT_NAME.as_ptr().cast());
        let mtdict = lmpack_ref(l, reg);
        let mut ext = LUA_NOREF;
        let mut is_bin = false;
        let mut is_bin_fn = LUA_NOREF;
        if lua_istable(l, 1) {
            lua_getfield(l, 1, c"ext".as_ptr().cast());
            if !lua_isnil(l, -1) {
                if !lua_istable(l, -1) {
                    luaL_unref(l, LUA_REGISTRYINDEX, reg);
                    return lua_error_msg(l, c"\"ext\" option must be a table");
                }
                lmpack_shallow_copy(l);
            }
            ext = lmpack_ref(l, reg);
            lua_getfield(l, 1, c"is_bin".as_ptr().cast());
            if !lua_isnil(l, -1) {
                if !lua_isboolean(l, -1) && !lua_isfunction(l, -1) {
                    luaL_unref(l, LUA_REGISTRYINDEX, reg);
                    return lua_error_msg(l, c"\"is_bin\" option must be a boolean or function");
                }
                is_bin = lua_toboolean(l, -1) != 0;
                if lua_isfunction(l, -1) {
                    is_bin_fn = lmpack_ref(l, reg);
                } else {
                    lua_pop(l, 1);
                }
            } else {
                lua_pop(l, 1);
            }
        }
        let state = Box::new(PackerState {
            frames: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            max_depth: None,
            reg,
            ext,
            mtdict,
            packing: false,
            is_bin,
            is_bin_fn,
        });
        (*ud).inner = Box::into_raw(state);
        lua_getfield(l, LUA_REGISTRYINDEX, PACKER_META_NAME.as_ptr().cast());
        lua_setmetatable(l, -2);
        1
    }
}

unsafe extern "C-unwind" fn lmpack_packer_delete(l: *mut State) -> i32 {
    unsafe {
        let bx = luaL_checkudata(l, 1, PACKER_META_NAME.as_ptr().cast()).cast::<PackerBox>();
        if !(*bx).inner.is_null() {
            let state = Box::from_raw((*bx).inner);
            (*bx).inner = ptr::null_mut();
            if state.ext != LUA_NOREF {
                lmpack_unref(l, state.reg, state.ext);
            }
            luaL_unref(l, LUA_REGISTRYINDEX, state.reg);
        }
        0
    }
}

unsafe extern "C-unwind" fn lmpack_packer_pack(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) != 2 {
            return lua_error_msg(l, c"expecting exactly 2 arguments");
        }
        let p = check_packer(l, 1);
        if p.packing {
            return lua_error_msg(
                l,
                c"Packer instance already working. Use another Packer or mpack.encode() if you need to encode from the ext handler",
            );
        }
        let mut out = Vec::with_capacity(128);
        p.packing = true;
        let _ = packer_unparse(l, p, 2, &mut out);
        p.packing = false;
        lua_pushlstring(l, out.as_ptr(), out.len());
        1
    }
}

unsafe extern "C-unwind" fn lmpack_session_new(l: *mut State) -> i32 {
    unsafe {
        let ud = lua_newuserdata(l, size_of::<SessionBox>()).cast::<SessionBox>();
        lua_newtable(l);
        let reg = luaL_ref(l, LUA_REGISTRYINDEX);
        let mut unpacker = LUA_REFNIL;
        if lua_istable(l, 1) {
            lua_getfield(l, 1, c"unpack".as_ptr().cast());
            if !lmpack_isunpacker(l, -1) {
                luaL_unref(l, LUA_REGISTRYINDEX, reg);
                return lua_error_msg(l, c"\"unpack\" option must be a mpack.Unpacker instance");
            }
            unpacker = lmpack_ref(l, reg);
        }
        let state = Box::new(SessionState {
            reg,
            session: RpcSession::new(0),
            unpacked_type: MPACK_EOF,
            unpacked_msg: RpcMessage::default(),
            method_or_error: LUA_NOREF,
            args_or_result: LUA_NOREF,
            unpacker,
        });
        (*ud).inner = Box::into_raw(state);
        lua_getfield(l, LUA_REGISTRYINDEX, SESSION_META_NAME.as_ptr().cast());
        lua_setmetatable(l, -2);
        1
    }
}

unsafe extern "C-unwind" fn lmpack_session_delete(l: *mut State) -> i32 {
    unsafe {
        let bx = luaL_checkudata(l, 1, SESSION_META_NAME.as_ptr().cast()).cast::<SessionBox>();
        if !(*bx).inner.is_null() {
            let state = Box::from_raw((*bx).inner);
            (*bx).inner = ptr::null_mut();
            lmpack_unref(l, state.reg, state.unpacker);
            luaL_unref(l, LUA_REGISTRYINDEX, state.reg);
        }
        0
    }
}

unsafe extern "C-unwind" fn lmpack_session_receive(l: *mut State) -> i32 {
    unsafe {
        let argc = lua_gettop(l);
        if !(2..=3).contains(&argc) {
            return lua_error_msg(l, c"expecting between 2 and 3 arguments");
        }
        let s = check_session(l, 1);
        let mut len: usize = 0;
        let ptr = luaL_checklstring(l, 2, &raw mut len);
        let startpos = if argc == 3 {
            luaL_checknumber(l, 3)
        } else {
            1.0
        };
        if startpos <= 0.0 {
            return luaL_argerror(
                l,
                3,
                c"start position must be greater than zero".as_ptr().cast(),
            );
        }
        if (startpos as usize) as f64 != startpos {
            return luaL_argerror(l, 3, c"start position must be an integer".as_ptr().cast());
        }
        let start = startpos as usize;
        if start > len {
            return luaL_argerror(
                l,
                3,
                c"start position must be less than or equal to the input string length"
                    .as_ptr()
                    .cast(),
            );
        }
        let offset = start - 1;
        let full = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(ptr, len)
        };
        let mut pos = offset;

        let mut rcount = 3;
        let mut unpacker: Option<&mut UnpackerState> = None;
        if s.unpacker != LUA_REFNIL {
            lmpack_geti(l, s.reg, s.unpacker);
            unpacker = Some(check_unpacker(l, -1));
            rcount += 2;
            lua_pop(l, 1);
        }

        loop {
            if s.unpacked_type == MPACK_EOF {
                let (ty, n) = s.session.receive_slice(&full[pos..], &mut s.unpacked_msg);
                pos += n;
                s.unpacked_type = ty;
                if unpacker.is_none() || s.unpacked_type == MPACK_EOF {
                    break;
                }
            }
            let Some(u) = unpacker.as_deref_mut() else {
                break;
            };
            let (res, n) = unpacker_unpack_str(l, u, &full[pos..]);
            pos += n;
            if res == MPACK_EOF {
                break;
            }
            if s.method_or_error == LUA_NOREF {
                s.method_or_error = lmpack_ref(l, s.reg);
            } else {
                s.args_or_result = lmpack_ref(l, s.reg);
                break;
            }
        }

        let done =
            s.unpacked_type != MPACK_EOF && (s.args_or_result != LUA_NOREF || unpacker.is_none());
        if !done {
            lua_pushnil(l);
            lua_pushnil(l);
            if unpacker.is_some() {
                lua_pushnil(l);
                lua_pushnil(l);
            }
            lua_pushinteger(l, (pos + 1) as isize);
            return rcount;
        }

        match s.unpacked_type {
            MPACK_RPC_REQUEST => {
                lua_pushstring(l, c"request".as_ptr().cast());
                lua_pushnumber(l, f64::from(s.unpacked_msg.id));
            }
            MPACK_RPC_RESPONSE => {
                lua_pushstring(l, c"response".as_ptr().cast());
                lmpack_geti(l, s.reg, s.unpacked_msg.data);
            }
            MPACK_RPC_NOTIFICATION => {
                lua_pushstring(l, c"notification".as_ptr().cast());
                lua_pushnil(l);
            }
            _ => return lua_error_msg(l, c"invalid msgpack-rpc string"),
        }
        s.unpacked_type = MPACK_EOF;

        if unpacker.is_some() {
            lmpack_geti(l, s.reg, s.method_or_error);
            lmpack_geti(l, s.reg, s.args_or_result);
            lmpack_unref(l, s.reg, s.method_or_error);
            lmpack_unref(l, s.reg, s.args_or_result);
            s.method_or_error = LUA_NOREF;
            s.args_or_result = LUA_NOREF;
        }
        lua_pushinteger(l, (pos + 1) as isize);
        rcount
    }
}

unsafe extern "C-unwind" fn lmpack_session_request(l: *mut State) -> i32 {
    unsafe {
        let top = lua_gettop(l);
        if !(1..=2).contains(&top) {
            return lua_error_msg(l, c"expecting 1 or 2 arguments");
        }
        let s = check_session(l, 1);
        let data = if lua_isnoneornil(l, 2) {
            LUA_NOREF
        } else {
            lmpack_ref(l, s.reg)
        };
        let bytes = s.session.encode_request(data);
        lua_pushlstring(l, bytes.as_ptr(), bytes.len());
        1
    }
}

unsafe extern "C-unwind" fn lmpack_session_reply(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) != 2 {
            return lua_error_msg(l, c"expecting exactly 2 arguments");
        }
        let s = check_session(l, 1);
        let id = lua_tonumber(l, 2);
        if (id as usize) as f64 != id || !(0.0..=f64::from(u32::MAX)).contains(&id) {
            return luaL_argerror(l, 2, c"invalid request id".as_ptr().cast());
        }
        let bytes = s.session.encode_reply(id as u32);
        lua_pushlstring(l, bytes.as_ptr(), bytes.len());
        1
    }
}

unsafe extern "C-unwind" fn lmpack_session_notify(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) != 1 {
            return lua_error_msg(l, c"expecting exactly 1 argument");
        }
        let s = check_session(l, 1);
        let bytes = s.session.encode_notify();
        lua_pushlstring(l, bytes.as_ptr(), bytes.len());
        1
    }
}

unsafe extern "C-unwind" fn lmpack_nil_tostring(l: *mut State) -> i32 {
    unsafe {
        lua_pushstring(l, NIL_NAME.as_ptr().cast());
        1
    }
}

unsafe extern "C-unwind" fn lmpack_unpack(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) != 1 {
            return lua_error_msg(l, c"expecting exactly 1 argument");
        }
        let mut len: usize = 0;
        let ptr = luaL_checklstring(l, 1, &raw mut len);
        let slice = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(ptr, len)
        };
        let mut u = UnpackerState {
            reader: UnpackerReader::default(),
            stack: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            exiting: false,
            max_depth: Some(MPACK_MAX_OBJECT_DEPTH as usize),
            reg: LUA_NOREF,
            ext: LUA_NOREF,
            mtdict: LUA_NOREF,
            unpacking: false,
            string_buf: Vec::new(),
            direct_chunk: None,
            presize_budget: 0,
        };
        let (result, consumed) = unpacker_parse_slice(l, &mut u, slice);
        if result == MPACK_NOMEM {
            return lua_error_msg(l, c"object was too deep to unpack");
        }
        if result == MPACK_EOF {
            return lua_error_msg(l, c"incomplete msgpack string");
        }
        if result == MPACK_ERROR {
            return lua_error_msg(l, c"invalid msgpack string");
        }
        if result == MPACK_OK && consumed < len {
            return lua_error_msg(l, c"trailing data in msgpack string");
        }
        1
    }
}

unsafe extern "C-unwind" fn lmpack_pack(l: *mut State) -> i32 {
    unsafe {
        if lua_gettop(l) != 1 {
            return lua_error_msg(l, c"expecting exactly 1 argument");
        }
        let mut p = PackerState {
            frames: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            max_depth: Some(MPACK_MAX_OBJECT_DEPTH as usize),
            reg: LUA_NOREF,
            ext: LUA_NOREF,
            mtdict: LUA_NOREF,
            packing: false,
            is_bin: false,
            is_bin_fn: LUA_NOREF,
        };
        let mut out = Vec::with_capacity(128);
        let result = packer_unparse(l, &mut p, 1, &mut out);
        if result == MPACK_NOMEM {
            return lua_error_msg(l, c"object was too deep to pack");
        }
        lua_pushlstring(l, out.as_ptr(), out.len());
        1
    }
}

static UNPACKER_METHODS: [LuaReg; 3] = [
    LuaReg {
        name: c"__call".as_ptr().cast(),
        func: Some(lmpack_unpacker_unpack),
    },
    LuaReg {
        name: c"__gc".as_ptr().cast(),
        func: Some(lmpack_unpacker_delete),
    },
    LuaReg {
        name: ptr::null(),
        func: None,
    },
];

static PACKER_METHODS: [LuaReg; 3] = [
    LuaReg {
        name: c"__call".as_ptr().cast(),
        func: Some(lmpack_packer_pack),
    },
    LuaReg {
        name: c"__gc".as_ptr().cast(),
        func: Some(lmpack_packer_delete),
    },
    LuaReg {
        name: ptr::null(),
        func: None,
    },
];

static SESSION_METHODS: [LuaReg; 6] = [
    LuaReg {
        name: c"receive".as_ptr().cast(),
        func: Some(lmpack_session_receive),
    },
    LuaReg {
        name: c"request".as_ptr().cast(),
        func: Some(lmpack_session_request),
    },
    LuaReg {
        name: c"reply".as_ptr().cast(),
        func: Some(lmpack_session_reply),
    },
    LuaReg {
        name: c"notify".as_ptr().cast(),
        func: Some(lmpack_session_notify),
    },
    LuaReg {
        name: c"__gc".as_ptr().cast(),
        func: Some(lmpack_session_delete),
    },
    LuaReg {
        name: ptr::null(),
        func: None,
    },
];

static MPACK_FUNCTIONS: [LuaReg; 6] = [
    LuaReg {
        name: c"Unpacker".as_ptr().cast(),
        func: Some(lmpack_unpacker_new),
    },
    LuaReg {
        name: c"Packer".as_ptr().cast(),
        func: Some(lmpack_packer_new),
    },
    LuaReg {
        name: c"Session".as_ptr().cast(),
        func: Some(lmpack_session_new),
    },
    LuaReg {
        name: c"decode".as_ptr().cast(),
        func: Some(lmpack_unpack),
    },
    LuaReg {
        name: c"encode".as_ptr().cast(),
        func: Some(lmpack_pack),
    },
    LuaReg {
        name: ptr::null(),
        func: None,
    },
];

/// Register the `mpack` Lua module (`vim.mpack`).
///
/// # Safety
/// `state` must be a valid initialized LuaJIT state pointer.
pub unsafe extern "C-unwind" fn luaopen_mpack(state: *mut State) -> i32 {
    unsafe {
        luaL_newmetatable(state, UNPACKER_META_NAME.as_ptr().cast());
        lua_pushvalue(state, -1);
        lua_setfield(state, -2, c"__index".as_ptr().cast());
        luaL_register(state, ptr::null(), UNPACKER_METHODS.as_ptr().cast());
        lua_pop(state, 1);

        luaL_newmetatable(state, PACKER_META_NAME.as_ptr().cast());
        lua_pushvalue(state, -1);
        lua_setfield(state, -2, c"__index".as_ptr().cast());
        luaL_register(state, ptr::null(), PACKER_METHODS.as_ptr().cast());
        lua_pop(state, 1);

        luaL_newmetatable(state, SESSION_META_NAME.as_ptr().cast());
        lua_pushvalue(state, -1);
        lua_setfield(state, -2, c"__index".as_ptr().cast());
        luaL_register(state, ptr::null(), SESSION_METHODS.as_ptr().cast());
        lua_pop(state, 1);

        lua_getfield(state, LUA_REGISTRYINDEX, NIL_NAME.as_ptr().cast());
        if lua_isnil(state, -1) {
            let _ = lua_newuserdata(state, size_of::<*mut c_void>());
            lua_createtable(state, 0, 1);
            lua_pushstring(state, c"__tostring".as_ptr().cast());
            lua_pushcclosure(state, lmpack_nil_tostring, 0);
            lua_settable(state, -3);
            lua_setmetatable(state, -2);
            lua_setfield(state, LUA_REGISTRYINDEX, NIL_NAME.as_ptr().cast());
        }
        lua_pop(state, 1);

        lua_newtable(state);
        luaL_register(state, ptr::null(), MPACK_FUNCTIONS.as_ptr().cast());
        lua_getfield(state, LUA_REGISTRYINDEX, NIL_NAME.as_ptr().cast());
        lua_setfield(state, -2, c"NIL".as_ptr().cast());
        1
    }
}

#[cfg(test)]
mod tests {
    use super::presize;

    #[test]
    fn presize_keeps_honest_lengths() {
        // [[1,2,3], {a=1}]: 1 + (1+3) + (1+2+2) bytes.
        let mut budget = 12;
        assert_eq!(presize(&mut budget, 2, 1), 2);
        assert_eq!(presize(&mut budget, 3, 1), 3);
        assert_eq!(presize(&mut budget, 1, 2), 1);
        assert_eq!(budget, 5);
    }

    #[test]
    fn presize_is_bounded_by_input_bytes_for_lying_headers() {
        // 200 nested array32 headers that each claim 65536 elements (1000 input bytes).
        let input = 200 * 5;
        let mut budget = input;
        let total: usize = (0..200)
            .map(|_| presize(&mut budget, 65_536, 1) as usize)
            .sum();
        assert_eq!(total, input);
        assert_eq!(presize(&mut budget, 65_536, 1), 0);
        // Maps pay two bytes per entry.
        let mut budget = 9;
        assert_eq!(presize(&mut budget, 65_536, 2), 4);
        assert_eq!(presize(&mut budget, 65_536, 2), 0);
    }

    #[test]
    fn presize_keeps_the_existing_cap() {
        let mut budget = usize::MAX;
        assert_eq!(presize(&mut budget, 1 << 31, 1), 65_536);
    }
}
