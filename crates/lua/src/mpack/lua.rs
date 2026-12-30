// Rust port of libmpack Lua binding (`neovim/src/mpack/lmpack.c`).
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

//! LuaJIT `vim.mpack` binding (`luaopen_mpack`), replacing `neovim/src/mpack/lmpack.c`.

use super::{
    MPACK_EOF, MPACK_ERROR, MPACK_MAX_OBJECT_DEPTH, MPACK_NOMEM, MPACK_OK, MPACK_RPC_NOTIFICATION,
    MPACK_RPC_REQUEST, MPACK_RPC_RESPONSE, MPACK_TOKEN_ARRAY, MPACK_TOKEN_BIN, MPACK_TOKEN_BOOLEAN,
    MPACK_TOKEN_CHUNK, MPACK_TOKEN_EXT, MPACK_TOKEN_FLOAT, MPACK_TOKEN_MAP, MPACK_TOKEN_NIL,
    MPACK_TOKEN_SINT, MPACK_TOKEN_STR, MPACK_TOKEN_UINT, RpcMessage, RpcSession, Token,
    UnpackerReader, pack_array, pack_bin, pack_boolean, pack_ext, pack_map, pack_nil, pack_number,
    pack_str, read_slice, token_ext_type, unpack_boolean, unpack_number, write_token,
};
use crate::lua::stack::{LuaStack, SafeLuaFn};
use core::ffi::{CStr, c_void};
use std::borrow::Cow;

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

fn with_unpacker<R>(lua: LuaStack, index: i32, f: impl FnOnce(&mut UnpackerState) -> R) -> R {
    lua.with_boxed_mut(index, UNPACKER_META_NAME, f)
        .unwrap_or_else(|| lua.raise_error("mpack.Unpacker already finalized"))
}

fn with_packer<R>(lua: LuaStack, index: i32, f: impl FnOnce(&mut PackerState) -> R) -> R {
    lua.with_boxed_mut(index, PACKER_META_NAME, f)
        .unwrap_or_else(|| lua.raise_error("mpack.Packer already finalized"))
}

fn with_session<R>(lua: LuaStack, index: i32, f: impl FnOnce(&mut SessionState) -> R) -> R {
    lua.with_boxed_mut(index, SESSION_META_NAME, f)
        .unwrap_or_else(|| lua.raise_error("mpack.Session already finalized"))
}

fn register_metatable(lua: LuaStack, meta: &CStr, methods: &[(&CStr, SafeLuaFn)]) {
    lua.new_metatable(meta);
    lua.push_value(-1);
    lua.set_field(-2, c"__index");
    lua.register_fns(methods);
    lua.pop(1);
}

#[inline]
fn lua_newtable(lua: LuaStack) {
    lua.create_table(0, 0);
}

#[inline]
fn lua_isnil(lua: LuaStack, idx: i32) -> bool {
    lua.type_at(idx) == LUA_TNIL
}

#[inline]
fn lua_istable(lua: LuaStack, idx: i32) -> bool {
    lua.type_at(idx) == LUA_TTABLE
}

#[inline]
fn lua_isfunction(lua: LuaStack, idx: i32) -> bool {
    lua.type_at(idx) == LUA_TFUNCTION
}

fn lmpack_ref(lua: LuaStack, reg: i32) -> i32 {
    lua.raw_geti(LUA_REGISTRYINDEX, reg);
    lua.push_value(-2);
    let rv = lua.ref_registry(-2);
    lua.pop(2);
    rv
}

fn lmpack_unref(lua: LuaStack, reg: i32, r: i32) {
    lua.raw_geti(LUA_REGISTRYINDEX, reg);
    lua.unref_registry(-1, r);
    lua.pop(1);
}

fn lmpack_geti(lua: LuaStack, reg: i32, r: i32) {
    lua.raw_geti(LUA_REGISTRYINDEX, reg);
    lua.raw_geti(-1, r);
    lua.replace(-2);
}

fn lmpack_shallow_copy(lua: LuaStack) {
    lua_newtable(lua);
    lua.push_nil();
    while lua.next(-3) {
        lua.push_value(-2);
        lua.insert(-2);
        lua.set_table(-4);
    }
    lua.remove(-2);
}

fn lmpack_isunpacker(lua: LuaStack, index: i32) -> bool {
    if lua.type_at(index) != LUA_TUSERDATA || !lua.get_metatable(index) {
        return false;
    }
    lua.get_field(LUA_REGISTRYINDEX, UNPACKER_META_NAME);
    let rv = lua.raw_equal(-1, -2);
    lua.pop(2);
    rv
}

fn lmpack_objlen(lua: LuaStack, is_array: Option<&mut bool>) -> u32 {
    if lua.type_at(-1) != LUA_TTABLE {
        let len = lua.obj_len(-1);
        return len.min(u32::MAX as usize) as u32;
    }
    let mut len: usize = 0;
    let mut max: usize = 0;
    let mut isarr = true;
    lua.push_nil();
    while lua.next(-2) {
        lua.pop(1);
        if isarr && lua.type_at(-1) == LUA_TNUMBER {
            let n = lua.to_number(-1);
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

fn unpacker_enter<'a>(
    lua: LuaStack,
    u: &mut UnpackerState,
    idx: usize,
    nil_idx: i32,
    chunk: &'a [u8],
    direct_chunk: &mut Option<&'a [u8]>,
) {
    let tok = u.stack[idx].tok;
    match tok.kind {
        MPACK_TOKEN_NIL => lua.push_value(nil_idx),
        MPACK_TOKEN_BOOLEAN => lua.push_bool(unpack_boolean(tok)),
        MPACK_TOKEN_UINT | MPACK_TOKEN_SINT | MPACK_TOKEN_FLOAT => {
            lua.push_number(unpack_number(tok));
        }
        MPACK_TOKEN_CHUNK => {
            let single_chunk = u.string_buf.is_empty()
                && direct_chunk.is_none()
                && idx > 0
                && tok.length == u.stack[idx - 1].tok.length;
            if single_chunk {
                *direct_chunk = Some(chunk);
            } else {
                if let Some(prev) = direct_chunk.take() {
                    if reovim_base::allocation::fallible(|| {
                        u.string_buf.try_reserve(prev.len() + chunk.len())
                    })
                    .is_err()
                    {
                        lua.raise_error("out of memory");
                    }
                    u.string_buf.extend_from_slice(prev);
                }
                if reovim_base::allocation::fallible(|| u.string_buf.try_reserve(chunk.len()))
                    .is_err()
                {
                    lua.raise_error("out of memory");
                }
                u.string_buf.extend_from_slice(chunk);
            }
        }
        MPACK_TOKEN_BIN | MPACK_TOKEN_STR | MPACK_TOKEN_EXT => {
            *direct_chunk = None;
            u.string_buf.clear();
        }
        MPACK_TOKEN_ARRAY => {
            let narr = presize(&mut u.presize_budget, tok.length as usize, 1);
            lua.create_table(narr, 0);
            if u.reg == LUA_NOREF || lua.check_stack(16) {
                u.stack[idx].on_stack = true;
                u.stack[idx].ref0 = lua.get_top();
            } else {
                u.stack[idx].on_stack = false;
                u.stack[idx].ref0 = lmpack_ref(lua, u.reg);
            }
        }
        MPACK_TOKEN_MAP => {
            // A map entry is a key and a value: at least 2 input bytes.
            let nrec = presize(&mut u.presize_budget, tok.length as usize, 2);
            lua.create_table(0, nrec);
            if u.reg == LUA_NOREF || lua.check_stack(16) {
                u.stack[idx].on_stack = true;
                u.stack[idx].ref0 = lua.get_top();
            } else {
                u.stack[idx].on_stack = false;
                u.stack[idx].ref0 = lmpack_ref(lua, u.reg);
            }
        }
        _ => {}
    }
}

fn unpacker_exit(
    lua: LuaStack,
    u: &mut UnpackerState,
    node: StackNode,
    mtdict_idx: i32,
    direct_chunk: &mut Option<&[u8]>,
) {
    let tok = node.tok;
    match tok.kind {
        MPACK_TOKEN_BIN | MPACK_TOKEN_STR | MPACK_TOKEN_EXT => {
            if let Some(bytes) = direct_chunk.take() {
                lua.push_bytes(bytes);
            } else {
                lua.push_bytes(&u.string_buf);
                u.string_buf.clear();
            }
            if tok.kind == MPACK_TOKEN_EXT && u.ext != LUA_NOREF {
                lua.check_stack(6);
                let ext_type = token_ext_type(tok);
                lmpack_geti(lua, u.reg, u.ext);
                lua.raw_geti(-1, ext_type);
                if lua_isfunction(lua, -1) {
                    lua.push_integer(ext_type as isize);
                    lua.push_value(-4);
                    lua.call(2, 1);
                    lua.replace(-3);
                } else {
                    lua.pop(1);
                }
                lua.pop(1);
            }
        }
        MPACK_TOKEN_ARRAY | MPACK_TOKEN_MAP => {
            if !node.on_stack {
                lmpack_geti(lua, u.reg, node.ref0);
                lmpack_unref(lua, u.reg, node.ref0);
            }
            if !node.key_visited && tok.kind == MPACK_TOKEN_MAP {
                lua.push_value(mtdict_idx);
                lua.set_metatable(-2);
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
                    lua.raw_seti(parent_idx, parent.pos as i32);
                } else {
                    lua.push_number(parent.pos as f64);
                    lua.insert(-2);
                    lua.set_table(parent_idx);
                }
            } else if parent.key_visited {
                // Key is on top of stack; leave it live for the paired value.
                parent.ref1 = lua.get_top();
            } else {
                // Stack top is `[..., key, val]`; insert into `parent_idx` and pop both.
                lua.raw_set(parent_idx);
            }
        } else {
            // Registry fallback when Lua stack headroom was exhausted at extreme depth.
            lmpack_geti(lua, u.reg, parent.ref0);
            if parent.tok.kind == MPACK_TOKEN_ARRAY {
                if parent.pos <= i32::MAX as usize {
                    lua.push_value(-2);
                    lua.raw_seti(-2, parent.pos as i32);
                } else {
                    lua.push_number(parent.pos as f64);
                    lua.push_value(-3);
                    lua.set_table(-3);
                }
            } else if parent.key_visited {
                lua.push_value(-2);
                parent.ref1 = lmpack_ref(lua, u.reg);
            } else {
                lmpack_geti(lua, u.reg, parent.ref1);
                lmpack_unref(lua, u.reg, parent.ref1);
                lua.push_value(-3);
                lua.raw_set(-3);
            }
            lua.pop(2);
        }
    }
}

fn unpacker_spill_stack(lua: LuaStack, u: &mut UnpackerState) {
    if u.reg == LUA_NOREF || u.stack.is_empty() {
        return;
    }
    for node in u.stack.iter_mut().rev() {
        if !node.on_stack {
            continue;
        }
        if node.tok.kind == MPACK_TOKEN_MAP && node.key_visited {
            node.ref1 = lmpack_ref(lua, u.reg);
        }
        if node.tok.kind == MPACK_TOKEN_ARRAY || node.tok.kind == MPACK_TOKEN_MAP {
            node.ref0 = lmpack_ref(lua, u.reg);
        }
        node.on_stack = false;
    }
}

fn unpacker_pop(u: &mut UnpackerState) -> Option<StackNode> {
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

fn unpacker_parse_slice(lua: LuaStack, u: &mut UnpackerState, buf: &[u8]) -> (i32, usize) {
    u.presize_budget = buf.len();
    lua.check_stack(16);
    let base_top = lua.get_top();
    if u.reg != LUA_NOREF {
        lmpack_geti(lua, u.reg, u.mtdict);
    } else {
        lua.get_field(LUA_REGISTRYINDEX, EMPTY_DICT_NAME);
    }
    let mtdict_idx = base_top + 1;
    lua.get_field(LUA_REGISTRYINDEX, NIL_NAME);
    let nil_idx = base_top + 2;

    // Restore any containers/keys spilled to `u.reg` by a previous streaming pause/error.
    if !u.stack.is_empty() {
        debug_assert!(u.reg != LUA_NOREF);
        for node in &mut u.stack {
            if (node.tok.kind == MPACK_TOKEN_ARRAY || node.tok.kind == MPACK_TOKEN_MAP)
                && !node.on_stack
                && lua.check_stack(16)
            {
                lmpack_geti(lua, u.reg, node.ref0);
                lmpack_unref(lua, u.reg, node.ref0);
                node.ref0 = lua.get_top();
                if node.tok.kind == MPACK_TOKEN_MAP && node.key_visited {
                    lmpack_geti(lua, u.reg, node.ref1);
                    lmpack_unref(lua, u.reg, node.ref1);
                    node.ref1 = lua.get_top();
                }
                node.on_stack = true;
            }
        }
    }

    let mut pos = 0usize;
    let mut status = MPACK_EOF;
    let mut direct_chunk: Option<&[u8]> = None;
    while pos < buf.len() && status != MPACK_OK {
        let saved = pos;
        let (st, n, tok) = read_slice(&mut u.reader, &buf[pos..]);
        pos += n;
        if st == MPACK_EOF {
            status = MPACK_EOF;
            continue;
        }
        if st == MPACK_ERROR {
            unpacker_spill_stack(lua, u);
            lua.set_top(base_top);
            return (MPACK_ERROR, saved);
        }
        if let Some(limit) = u.max_depth
            && u.stack.len() >= limit
        {
            unpacker_spill_stack(lua, u);
            lua.set_top(base_top);
            return (MPACK_NOMEM, saved);
        }
        let idx = u.stack.len();
        u.stack.push(StackNode {
            tok,
            ..StackNode::default()
        });
        // Children of this token must fit in the bytes left after it.
        u.presize_budget = u.presize_budget.min(buf.len() - pos);
        unpacker_enter(lua, u, idx, nil_idx, &buf[saved..pos], &mut direct_chunk);
        u.exiting = true;
        while u.exiting {
            u.exiting = false;
            while let Some(node) = unpacker_pop(u) {
                unpacker_exit(lua, u, node, mtdict_idx, &mut direct_chunk);
                if u.stack.is_empty() {
                    status = MPACK_OK;
                    break;
                }
            }
        }
    }

    if status == MPACK_OK {
        lua.replace(mtdict_idx);
        lua.set_top(mtdict_idx);
    } else {
        unpacker_spill_stack(lua, u);
        lua.set_top(base_top);
    }
    (status, pos)
}

fn unpacker_unpack_str(lua: LuaStack, u: &mut UnpackerState, buf: &[u8]) -> (i32, usize) {
    if u.unpacking {
        lua.raise_error(
            "Unpacker instance already working. Use another Unpacker or mpack.decode() if you need to decode from the ext handler",
        );
    }
    u.unpacking = true;
    let (rv, consumed) = unpacker_parse_slice(lua, u, buf);
    u.unpacking = false;
    if rv == MPACK_ERROR {
        lua.raise_error("invalid msgpack string");
    }
    (rv, consumed)
}

// ---------------------------------------------------------------------------
// Packer core (enter / exit / unparse into Vec<u8>)
// ---------------------------------------------------------------------------

/// Why a value was not packed. The entry points raise it after the packer and its buffer are gone:
/// a frame that still owns something is one more stop of the unwinding.
enum PackError {
    TooDeep,
    Message(Cow<'static, str>),
}

impl AsRef<[u8]> for PackError {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::TooDeep => b"object was too deep to pack",
            Self::Message(text) => text.as_bytes(),
        }
    }
}

/// Adds the bytes of a string to the message. nvim keeps the message in the memory of Lua, so a string
/// that does not fit is a Lua error.
fn append(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), PackError> {
    let fits = bytes.len() <= out.capacity() - out.len();
    if !fits && reovim_base::allocation::fallible(|| out.try_reserve(bytes.len())).is_err() {
        return Err(PackError::Message("not enough memory".into()));
    }
    out.extend_from_slice(bytes);
    Ok(())
}

fn packer_unparse(
    lua: LuaStack,
    p: &mut PackerState,
    root_idx: i32,
    out: &mut Vec<u8>,
) -> Result<(), PackError> {
    lua.check_stack(16);
    let base_top = lua.get_top();
    if p.reg != LUA_NOREF && p.mtdict != LUA_NOREF {
        lmpack_geti(lua, p.reg, p.mtdict);
    } else {
        lua.get_field(LUA_REGISTRYINDEX, EMPTY_DICT_NAME);
    }
    let mtdict_idx = base_top + 1;
    lua.get_field(LUA_REGISTRYINDEX, NIL_NAME);
    let nil_idx = base_top + 2;

    p.frames.clear();
    lua.push_value(root_idx);
    let mut have_value = true;

    loop {
        if !have_value {
            let Some(top) = p.frames.last_mut() else {
                lua.set_top(base_top);
                return Ok(());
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
                            lua.set_top(tloc - 1);
                        } else {
                            lmpack_unref(lua, p.reg, tloc);
                        }
                        continue;
                    }
                    *pos += 1;
                    let p_val = *pos;
                    let (stk, tloc) = (*on_stack, *table_loc);
                    if stk {
                        if p_val <= i32::MAX as usize {
                            lua.raw_geti(tloc, p_val as i32);
                        } else {
                            lua.push_number(p_val as f64);
                            lua.get_table(tloc);
                        }
                    } else {
                        lmpack_geti(lua, p.reg, tloc);
                        if p_val <= i32::MAX as usize {
                            lua.raw_geti(-1, p_val as i32);
                        } else {
                            lua.push_number(p_val as f64);
                            lua.get_table(-2);
                        }
                        lua.remove(-2);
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
                            lua.set_top(tloc - 1);
                            continue;
                        } else {
                            let tloc = *table_loc;
                            // Top of stack is `table_loc + 1` (previous key, or nil).
                            let res = lua.next(tloc);
                            debug_assert!(res);
                            // Now `table_loc + 1` = key, `table_loc + 2` = val.
                            *need_val = true;
                            lua.push_value(tloc + 1);
                        }
                    } else if !*need_val && *pos >= *len {
                        let (tref, kref) = (*table_loc, *key_ref);
                        p.frames.pop();
                        lmpack_unref(lua, p.reg, tref);
                        lmpack_unref(lua, p.reg, kref);
                        continue;
                    } else {
                        let (tref, kref) = (*table_loc, *key_ref);
                        lmpack_geti(lua, p.reg, tref);
                        lmpack_geti(lua, p.reg, kref);
                        let res = lua.next(-2);
                        debug_assert!(res);
                        if *need_val {
                            lmpack_unref(lua, p.reg, kref);
                            lua.push_value(-2);
                            *key_ref = lmpack_ref(lua, p.reg);
                            lua.replace(-2);
                            *pos += 1;
                            *need_val = false;
                        } else {
                            lua.pop(1);
                            *need_val = true;
                        }
                        lua.remove(-2);
                    }
                }
            }
        }
        have_value = false;

        if let Some(limit) = p.max_depth
            && p.frames.len() >= limit
        {
            lua.set_top(base_top);
            return Err(PackError::TooDeep);
        }

        let ty = lua.type_at(-1);
        match ty {
            LUA_TBOOLEAN => {
                let tok = pack_boolean(lua.to_bool(-1));
                let _ = write_token(&tok, out);
                lua.pop(1);
            }
            LUA_TNUMBER => {
                let tok = pack_number(lua.to_number(-1));
                let _ = write_token(&tok, out);
                lua.pop(1);
            }
            LUA_TSTRING => {
                let mut is_bin = p.is_bin;
                if is_bin && p.is_bin_fn != LUA_NOREF {
                    lua.check_stack(4);
                    lmpack_geti(lua, p.reg, p.is_bin_fn);
                    lua.push_value(-2);
                    lua.call(1, 1);
                    is_bin = lua.to_bool(-1);
                    lua.pop(1);
                }
                let bytes = lua.bytes_at(-1);
                let len = bytes.len().min(u32::MAX as usize) as u32;
                if let Some(limit) = p.max_depth
                    && len > 0
                    && p.frames.len() + 1 >= limit
                {
                    lua.set_top(base_top);
                    return Err(PackError::TooDeep);
                }
                let tok = if is_bin { pack_bin(len) } else { pack_str(len) };
                let _ = write_token(&tok, out);
                if len > 0 {
                    append(out, &bytes[..len as usize])?;
                }
                lua.pop(1);
            }
            LUA_TTABLE => {
                let has_meta = lua.get_metatable(-1);
                let mut has_mtdict = false;
                if has_meta && (p.reg == LUA_NOREF || p.mtdict != LUA_NOREF) {
                    has_mtdict = lua.raw_equal(-1, mtdict_idx);
                }
                let mut encoded_ext = false;
                if p.ext != LUA_NOREF && has_meta && !has_mtdict {
                    lua.check_stack(6);
                    lmpack_geti(lua, p.reg, p.ext);
                    lua.push_value(-2);
                    lua.get_table(-2);
                    if lua_isfunction(lua, -1) {
                        lua.push_value(-4);
                        lua.call(1, 2);
                        let ext = lua.to_number(-2);
                        if !lua.is_number(-2)
                            || !(0.0..=127.0).contains(&ext)
                            || (ext as i32) as f64 != ext
                        {
                            return Err(PackError::Message(
                                "the first result from ext packer must be an integer between 0 and 127"
                                    .into(),
                            ));
                        }
                        if !lua.is_string(-1) {
                            return Err(PackError::Message(
                                "the second result from ext packer must be a string".into(),
                            ));
                        }
                        let bytes = lua.bytes_at(-1);
                        let len = bytes.len().min(u32::MAX as usize) as u32;
                        if let Some(limit) = p.max_depth
                            && len > 0
                            && p.frames.len() + 1 >= limit
                        {
                            lua.set_top(base_top);
                            return Err(PackError::TooDeep);
                        }
                        let tok = pack_ext(ext as i32, len);
                        let _ = write_token(&tok, out);
                        if len > 0 {
                            append(out, &bytes[..len as usize])?;
                        }
                        // Pop: ext_str, ext_type, ext_table, metatable, table.
                        lua.pop(5);
                        encoded_ext = true;
                    } else {
                        // Pop non-function result and ext_table.
                        lua.pop(2);
                    }
                }
                if !encoded_ext {
                    if has_meta {
                        lua.pop(1);
                    }
                    let val_idx = lua.get_top();
                    let mut is_cycle = false;
                    for anc in p.frames.iter().rev() {
                        let (stk, loc) = anc.table_loc();
                        let eq = if stk {
                            lua.raw_equal(loc, val_idx)
                        } else {
                            lmpack_geti(lua, p.reg, loc);
                            let r = lua.raw_equal(-1, val_idx);
                            lua.pop(1);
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
                        lua.pop(1);
                    } else {
                        let mut is_array = !has_mtdict;
                        let len = lmpack_objlen(lua, Some(&mut is_array));
                        let tok = if is_array {
                            pack_array(len)
                        } else {
                            pack_map(len)
                        };
                        let _ = write_token(&tok, out);
                        if len == 0 {
                            lua.pop(1);
                        } else if is_array {
                            if p.reg == LUA_NOREF || lua.check_stack(16) {
                                p.frames.push(PackFrame::Array {
                                    on_stack: true,
                                    table_loc: val_idx,
                                    pos: 0,
                                    len: len as usize,
                                });
                            } else {
                                let tref = lmpack_ref(lua, p.reg);
                                p.frames.push(PackFrame::Array {
                                    on_stack: false,
                                    table_loc: tref,
                                    pos: 0,
                                    len: len as usize,
                                });
                            }
                        } else if p.reg == LUA_NOREF || lua.check_stack(16) {
                            lua.push_nil();
                            p.frames.push(PackFrame::Map {
                                on_stack: true,
                                table_loc: val_idx,
                                key_ref: LUA_NOREF,
                                pos: 0,
                                len: len as usize,
                                need_val: false,
                            });
                        } else {
                            let tref = lmpack_ref(lua, p.reg);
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
            LUA_TUSERDATA if lua.raw_equal(-1, nil_idx) => {
                let tok = pack_nil();
                let _ = write_token(&tok, out);
                lua.pop(1);
            }
            other => {
                return Err(PackError::Message(
                    format!("can't serialize object of type {other}").into(),
                ));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Lua C-API entrypoints (Unpacker, Packer, Session, encode, decode, NIL)
// ---------------------------------------------------------------------------

extern "C-unwind" fn lmpack_unpacker_new(lua: LuaStack) -> i32 {
    if lua.get_top() > 1 {
        lua.raise_error("expecting at most 1 table argument");
    }
    lua_newtable(lua);
    let reg = lua.ref_registry(LUA_REGISTRYINDEX);
    lua.get_field(LUA_REGISTRYINDEX, EMPTY_DICT_NAME);
    let mtdict = lmpack_ref(lua, reg);
    let mut ext = LUA_NOREF;
    if lua_istable(lua, 1) {
        lua.get_field(1, c"ext");
        if !lua_isnil(lua, -1) {
            if !lua_istable(lua, -1) {
                lua.unref_registry(LUA_REGISTRYINDEX, reg);
                lua.raise_error("\"ext\" option must be a table");
            }
            lmpack_shallow_copy(lua);
        }
        ext = lmpack_ref(lua, reg);
    }
    lua.push_boxed(
        UnpackerState {
            reader: UnpackerReader::default(),
            stack: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            exiting: false,
            max_depth: None,
            reg,
            ext,
            mtdict,
            unpacking: false,
            string_buf: Vec::new(),
            presize_budget: 0,
        },
        UNPACKER_META_NAME,
    );
    1
}

extern "C-unwind" fn lmpack_unpacker_delete(lua: LuaStack) -> i32 {
    if let Some(state) = lua.take_boxed::<UnpackerState>(1, UNPACKER_META_NAME) {
        if state.ext != LUA_NOREF {
            lmpack_unref(lua, state.reg, state.ext);
        }
        lua.unref_registry(LUA_REGISTRYINDEX, state.reg);
    }
    0
}

extern "C-unwind" fn lmpack_unpacker_unpack(lua: LuaStack) -> i32 {
    let argc = lua.get_top();
    if !(2..=3).contains(&argc) {
        lua.raise_error("expecting between 2 and 3 arguments");
    }
    with_unpacker(lua, 1, |u| {
        let input = lua.check_lstring(2);
        let startpos = if argc == 3 { lua.check_number(3) } else { 1.0 };
        if startpos.is_nan() || startpos <= 0.0 {
            return lua.arg_error(3, c"start position must be greater than zero");
        }
        if (startpos as usize) as f64 != startpos {
            return lua.arg_error(3, c"start position must be an integer");
        }
        let start = startpos as usize;
        if start > input.len() {
            return lua.arg_error(
                3,
                c"start position must be less than or equal to the input string length",
            );
        }
        let offset = start - 1;
        let slice = &input[offset..];
        let (result, consumed) = unpacker_unpack_str(lua, u, slice);
        if result == MPACK_EOF {
            lua.push_nil();
        }
        lua.push_integer((offset + consumed + 1) as isize);
        2
    })
}

extern "C-unwind" fn lmpack_packer_new(lua: LuaStack) -> i32 {
    if lua.get_top() > 1 {
        lua.raise_error("expecting at most 1 table argument");
    }
    lua_newtable(lua);
    let reg = lua.ref_registry(LUA_REGISTRYINDEX);
    lua.get_field(LUA_REGISTRYINDEX, EMPTY_DICT_NAME);
    let mtdict = lmpack_ref(lua, reg);
    let mut ext = LUA_NOREF;
    let mut is_bin = false;
    let mut is_bin_fn = LUA_NOREF;
    if lua_istable(lua, 1) {
        lua.get_field(1, c"ext");
        if !lua_isnil(lua, -1) {
            if !lua_istable(lua, -1) {
                lua.unref_registry(LUA_REGISTRYINDEX, reg);
                lua.raise_error("\"ext\" option must be a table");
            }
            lmpack_shallow_copy(lua);
        }
        ext = lmpack_ref(lua, reg);
        lua.get_field(1, c"is_bin");
        if !lua_isnil(lua, -1) {
            if lua.type_at(-1) != LUA_TBOOLEAN && !lua_isfunction(lua, -1) {
                lua.unref_registry(LUA_REGISTRYINDEX, reg);
                lua.raise_error("\"is_bin\" option must be a boolean or function");
            }
            is_bin = lua.to_bool(-1);
            if lua_isfunction(lua, -1) {
                is_bin_fn = lmpack_ref(lua, reg);
            } else {
                lua.pop(1);
            }
        } else {
            lua.pop(1);
        }
    }
    lua.push_boxed(
        PackerState {
            frames: Vec::with_capacity(MPACK_MAX_OBJECT_DEPTH as usize),
            max_depth: None,
            reg,
            ext,
            mtdict,
            packing: false,
            is_bin,
            is_bin_fn,
        },
        PACKER_META_NAME,
    );
    1
}

extern "C-unwind" fn lmpack_packer_delete(lua: LuaStack) -> i32 {
    if let Some(state) = lua.take_boxed::<PackerState>(1, PACKER_META_NAME) {
        if state.ext != LUA_NOREF {
            lmpack_unref(lua, state.reg, state.ext);
        }
        lua.unref_registry(LUA_REGISTRYINDEX, state.reg);
    }
    0
}

extern "C-unwind" fn lmpack_packer_pack(lua: LuaStack) -> i32 {
    if lua.get_top() != 2 {
        lua.raise_error("expecting exactly 2 arguments");
    }
    with_packer(lua, 1, |p| {
        if p.packing {
            lua.raise_error(
                "Packer instance already working. Use another Packer or mpack.encode() if you need to encode from the ext handler",
            );
        }
        let mut out = Vec::with_capacity(128);
        p.packing = true;
        if let Err(error @ PackError::Message(_)) = packer_unparse(lua, p, 2, &mut out) {
            // `packing` stays set, as in nvim: the error leaves the call before it is reset.
            drop(out);
            lua.raise_error(error);
        }
        p.packing = false;
        lua.push_bytes(&out);
        1
    })
}

extern "C-unwind" fn lmpack_session_new(lua: LuaStack) -> i32 {
    lua_newtable(lua);
    let reg = lua.ref_registry(LUA_REGISTRYINDEX);
    let mut unpacker = LUA_REFNIL;
    if lua_istable(lua, 1) {
        lua.get_field(1, c"unpack");
        if !lmpack_isunpacker(lua, -1) {
            lua.unref_registry(LUA_REGISTRYINDEX, reg);
            lua.raise_error("\"unpack\" option must be a mpack.Unpacker instance");
        }
        unpacker = lmpack_ref(lua, reg);
    }
    lua.push_boxed(
        SessionState {
            reg,
            session: RpcSession::new(0),
            unpacked_type: MPACK_EOF,
            unpacked_msg: RpcMessage::default(),
            method_or_error: LUA_NOREF,
            args_or_result: LUA_NOREF,
            unpacker,
        },
        SESSION_META_NAME,
    );
    1
}

extern "C-unwind" fn lmpack_session_delete(lua: LuaStack) -> i32 {
    if let Some(state) = lua.take_boxed::<SessionState>(1, SESSION_META_NAME) {
        lmpack_unref(lua, state.reg, state.unpacker);
        lua.unref_registry(LUA_REGISTRYINDEX, state.reg);
    }
    0
}

extern "C-unwind" fn lmpack_session_receive(lua: LuaStack) -> i32 {
    let argc = lua.get_top();
    if !(2..=3).contains(&argc) {
        lua.raise_error("expecting between 2 and 3 arguments");
    }
    with_session(lua, 1, |s| {
        let full = lua.check_lstring(2);
        let startpos = if argc == 3 { lua.check_number(3) } else { 1.0 };
        if startpos.is_nan() || startpos <= 0.0 {
            return lua.arg_error(3, c"start position must be greater than zero");
        }
        if (startpos as usize) as f64 != startpos {
            return lua.arg_error(3, c"start position must be an integer");
        }
        let start = startpos as usize;
        if start > full.len() {
            return lua.arg_error(
                3,
                c"start position must be less than or equal to the input string length",
            );
        }
        let offset = start - 1;
        let mut pos = offset;

        let mut rcount = 3;
        let has_unpacker = s.unpacker != LUA_REFNIL;
        if has_unpacker {
            lmpack_geti(lua, s.reg, s.unpacker);
            rcount += 2;
            with_unpacker(lua, -1, |u| {
                lua.pop(1);
                loop {
                    if s.unpacked_type == MPACK_EOF {
                        let (ty, n) = s.session.receive_slice(&full[pos..], &mut s.unpacked_msg);
                        pos += n;
                        s.unpacked_type = ty;
                        if s.unpacked_type == MPACK_EOF {
                            break;
                        }
                    }
                    let (res, n) = unpacker_unpack_str(lua, u, &full[pos..]);
                    pos += n;
                    if res == MPACK_EOF {
                        break;
                    }
                    if s.method_or_error == LUA_NOREF {
                        s.method_or_error = lmpack_ref(lua, s.reg);
                    } else {
                        s.args_or_result = lmpack_ref(lua, s.reg);
                        break;
                    }
                }
            });
        } else if s.unpacked_type == MPACK_EOF {
            let (ty, n) = s.session.receive_slice(&full[pos..], &mut s.unpacked_msg);
            pos += n;
            s.unpacked_type = ty;
        }

        let done = s.unpacked_type != MPACK_EOF && (s.args_or_result != LUA_NOREF || !has_unpacker);
        if !done {
            lua.push_nil();
            lua.push_nil();
            if has_unpacker {
                lua.push_nil();
                lua.push_nil();
            }
            lua.push_integer((pos + 1) as isize);
            return rcount;
        }

        match s.unpacked_type {
            MPACK_RPC_REQUEST => {
                lua.push_cstr(c"request");
                lua.push_number(f64::from(s.unpacked_msg.id));
            }
            MPACK_RPC_RESPONSE => {
                lua.push_cstr(c"response");
                lmpack_geti(lua, s.reg, s.unpacked_msg.data);
            }
            MPACK_RPC_NOTIFICATION => {
                lua.push_cstr(c"notification");
                lua.push_nil();
            }
            _ => lua.raise_error("invalid msgpack-rpc string"),
        }
        s.unpacked_type = MPACK_EOF;

        if has_unpacker {
            lmpack_geti(lua, s.reg, s.method_or_error);
            lmpack_geti(lua, s.reg, s.args_or_result);
            lmpack_unref(lua, s.reg, s.method_or_error);
            lmpack_unref(lua, s.reg, s.args_or_result);
            s.method_or_error = LUA_NOREF;
            s.args_or_result = LUA_NOREF;
        }
        lua.push_integer((pos + 1) as isize);
        rcount
    })
}

extern "C-unwind" fn lmpack_session_request(lua: LuaStack) -> i32 {
    let top = lua.get_top();
    if !(1..=2).contains(&top) {
        lua.raise_error("expecting 1 or 2 arguments");
    }
    with_session(lua, 1, |s| {
        let data = if lua.type_at(2) <= 0 {
            LUA_NOREF
        } else {
            lmpack_ref(lua, s.reg)
        };
        let bytes = s.session.encode_request(data);
        lua.push_bytes(&bytes);
        1
    })
}

extern "C-unwind" fn lmpack_session_reply(lua: LuaStack) -> i32 {
    if lua.get_top() != 2 {
        lua.raise_error("expecting exactly 2 arguments");
    }
    with_session(lua, 1, |s| {
        let id = lua.to_number(2);
        if (id as usize) as f64 != id || !(0.0..=f64::from(u32::MAX)).contains(&id) {
            return lua.arg_error(2, c"invalid request id");
        }
        let bytes = s.session.encode_reply(id as u32);
        lua.push_bytes(&bytes);
        1
    })
}

extern "C-unwind" fn lmpack_session_notify(lua: LuaStack) -> i32 {
    if lua.get_top() != 1 {
        lua.raise_error("expecting exactly 1 argument");
    }
    with_session(lua, 1, |s| {
        let bytes = s.session.encode_notify();
        lua.push_bytes(&bytes);
        1
    })
}

extern "C-unwind" fn lmpack_nil_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(NIL_NAME);
    1
}

extern "C-unwind" fn lmpack_unpack(lua: LuaStack) -> i32 {
    if lua.get_top() != 1 {
        lua.raise_error("expecting exactly 1 argument");
    }
    let slice = lua.check_lstring(1);
    let len = slice.len();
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
        presize_budget: 0,
    };
    let (result, consumed) = unpacker_parse_slice(lua, &mut u, slice);
    drop(u);
    if result == MPACK_NOMEM {
        lua.raise_error("object was too deep to unpack");
    }
    if result == MPACK_EOF {
        lua.raise_error("incomplete msgpack string");
    }
    if result == MPACK_ERROR {
        lua.raise_error("invalid msgpack string");
    }
    if result == MPACK_OK && consumed < len {
        lua.raise_error("trailing data in msgpack string");
    }
    1
}

extern "C-unwind" fn lmpack_pack(lua: LuaStack) -> i32 {
    if lua.get_top() != 1 {
        lua.raise_error("expecting exactly 1 argument");
    }
    match pack_argument(lua) {
        Ok(()) => 1,
        Err(error) => lua.raise_error(error),
    }
}

/// Packs argument 1 and pushes the message.
fn pack_argument(lua: LuaStack) -> Result<(), PackError> {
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
    packer_unparse(lua, &mut p, 1, &mut out)?;
    lua.push_bytes(&out);
    Ok(())
}

const UNPACKER_METHODS: &[(&CStr, SafeLuaFn)] = &[
    (c"__call", lmpack_unpacker_unpack),
    (c"__gc", lmpack_unpacker_delete),
];

const PACKER_METHODS: &[(&CStr, SafeLuaFn)] = &[
    (c"__call", lmpack_packer_pack),
    (c"__gc", lmpack_packer_delete),
];

const SESSION_METHODS: &[(&CStr, SafeLuaFn)] = &[
    (c"receive", lmpack_session_receive),
    (c"request", lmpack_session_request),
    (c"reply", lmpack_session_reply),
    (c"notify", lmpack_session_notify),
    (c"__gc", lmpack_session_delete),
];

const MPACK_FUNCTIONS: &[(&CStr, SafeLuaFn)] = &[
    (c"Unpacker", lmpack_unpacker_new),
    (c"Packer", lmpack_packer_new),
    (c"Session", lmpack_session_new),
    (c"decode", lmpack_unpack),
    (c"encode", lmpack_pack),
];

/// Register the `mpack` Lua module (`vim.mpack`).
pub(crate) extern "C-unwind" fn luaopen_mpack(lua: LuaStack) -> i32 {
    register_metatable(lua, UNPACKER_META_NAME, UNPACKER_METHODS);
    register_metatable(lua, PACKER_META_NAME, PACKER_METHODS);
    register_metatable(lua, SESSION_META_NAME, SESSION_METHODS);

    lua.get_field(LUA_REGISTRYINDEX, NIL_NAME);
    if lua_isnil(lua, -1) {
        let _ = lua.new_userdata(size_of::<*mut c_void>());
        lua.create_table(0, 1);
        lua.push_cstr(c"__tostring");
        lua.push_cclosure(lmpack_nil_tostring, 0);
        lua.set_table(-3);
        lua.set_metatable(-2);
        lua.set_field(LUA_REGISTRYINDEX, NIL_NAME);
    }
    lua.pop(1);

    lua_newtable(lua);
    lua.register_fns(MPACK_FUNCTIONS);
    lua.get_field(LUA_REGISTRYINDEX, NIL_NAME);
    lua.set_field(-2, c"NIL");
    1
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

    #[test]
    fn unpacker_handles_single_and_streaming_multi_chunk_strings() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        vm.open_libs();
        let lua = vm.stack();
        assert_eq!(super::luaopen_mpack(lua), 1);
        lua.set_field(-10002, c"mpack");
        vm.eval(
            br#"
            local encoded = mpack.encode({ "hello world", "", string.rep("ab", 100) })
            local decoded = mpack.decode(encoded)
            assert(decoded[1] == "hello world" and decoded[2] == "" and #decoded[3] == 200)
            local u = mpack.Unpacker()
            local out, pos
            for i = 1, #encoded do
                out, pos = u(encoded:sub(i, i))
            end
            assert(type(out) == "table" and out[1] == "hello world" and out[2] == "" and out[3] == string.rep("ab", 100))
            "#,
            c"mpack chunk test",
        )
        .expect("mpack chunk test");
    }

    #[test]
    fn unpacker_dispatches_ext_type_handler_via_safe_token_accessor() {
        let vm = crate::lua::stack::OwnedLuaState::new();
        vm.open_libs();
        let lua = vm.stack();
        assert_eq!(super::luaopen_mpack(lua), 1);
        lua.set_field(-10002, c"mpack");
        vm.eval(
            br#"
            local mt = {}
            local packer = mpack.Packer({
                ext = {
                    [mt] = function(v) return 7, v.payload end,
                },
            })
            local unpacker = mpack.Unpacker({
                ext = {
                    [7] = function(t, s) return tostring(t) .. ":" .. s end,
                },
            })
            local encoded = packer(setmetatable({ payload = "rvim" }, mt))
            local decoded = unpacker(encoded)
            assert(decoded == "7:rvim", "unexpected ext decode: " .. tostring(decoded))
            "#,
            c"mpack ext test",
        )
        .expect("mpack ext test");
    }
}
