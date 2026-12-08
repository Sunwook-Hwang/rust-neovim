// Rust port of libmpack (originally vendored at `neovim/src/mpack/`).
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

//! Pure-Rust MessagePack tokenizer, converter, object parser stack, and RPC framing.
//!
//! Replaces vendored `neovim/src/mpack/{mpack_core,conv,object,rpc,lmpack}.c`.
//! All parsing, encoding, number conversion, and RPC session state logic is safe Rust;
//! `unsafe` is confined to thin C-pointer adapters for existing `#[repr(C)]` callers and
//! the LuaJIT C API boundary in [`lua`].

use core::{ffi::c_void, ptr};

pub const MPACK_EXCEPTION: i32 = -1;
pub const MPACK_OK: i32 = 0;
pub const MPACK_EOF: i32 = 1;
pub const MPACK_ERROR: i32 = 2;
pub const MPACK_NOMEM: i32 = 3;

pub const MPACK_MAX_TOKEN_LEN: usize = 9;
pub const MPACK_MAX_OBJECT_DEPTH: u32 = 32;
pub const MPACK_RPC_MAX_REQUESTS: usize = 32;

pub const MPACK_TOKEN_NIL: i32 = 1;
pub const MPACK_TOKEN_BOOLEAN: i32 = 2;
pub const MPACK_TOKEN_UINT: i32 = 3;
pub const MPACK_TOKEN_SINT: i32 = 4;
pub const MPACK_TOKEN_FLOAT: i32 = 5;
pub const MPACK_TOKEN_CHUNK: i32 = 6;
pub const MPACK_TOKEN_ARRAY: i32 = 7;
pub const MPACK_TOKEN_MAP: i32 = 8;
pub const MPACK_TOKEN_BIN: i32 = 9;
pub const MPACK_TOKEN_STR: i32 = 10;
pub const MPACK_TOKEN_EXT: i32 = 11;

pub const MPACK_RPC_REQUEST: i32 = MPACK_NOMEM + 1;
pub const MPACK_RPC_RESPONSE: i32 = MPACK_RPC_REQUEST + 1;
pub const MPACK_RPC_NOTIFICATION: i32 = MPACK_RPC_RESPONSE + 1;
pub const MPACK_RPC_ERROR: i32 = MPACK_RPC_NOTIFICATION + 1;
pub const MPACK_RPC_EARRAY: i32 = MPACK_RPC_ERROR;
pub const MPACK_RPC_EARRAYL: i32 = MPACK_RPC_EARRAY + 1;
pub const MPACK_RPC_ETYPE: i32 = MPACK_RPC_EARRAYL + 1;
pub const MPACK_RPC_EMSGID: i32 = MPACK_RPC_ETYPE + 1;
pub const MPACK_RPC_ERESPID: i32 = MPACK_RPC_EMSGID + 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    pub lo: u32,
    pub hi: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union TokenData {
    pub value: Value,
    pub chunk_ptr: *const u8,
    pub ext_type: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Token {
    pub kind: i32,
    pub length: u32,
    pub data: TokenData,
}

impl Default for Token {
    fn default() -> Self {
        Self {
            kind: 0,
            length: 0,
            data: TokenData {
                value: Value { lo: 0, hi: 0 },
            },
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union NodeData {
    pub pointer: *mut c_void,
    pub unsigned: u64,
    pub signed: i64,
    pub float: f64,
}

impl Default for NodeData {
    fn default() -> Self {
        Self { unsigned: 0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Node {
    pub token: Token,
    pub position: usize,
    pub key_visited: i32,
    pub data: [NodeData; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UnpackerReader {
    pub pending: [u8; MPACK_MAX_TOKEN_LEN],
    pub pending_tok: Token,
    pub ppos: usize,
    pub plen: usize,
    pub passthrough: u32,
}

impl UnpackerReader {
    /// Reset streaming reader state without reallocating.
    #[inline]
    pub fn reset(&mut self) {
        self.ppos = 0;
        self.plen = 0;
        self.passthrough = 0;
    }
}

impl Default for UnpackerReader {
    fn default() -> Self {
        Self {
            pending: [0; MPACK_MAX_TOKEN_LEN],
            pending_tok: Token::default(),
            ppos: 0,
            plen: 0,
            passthrough: 0,
        }
    }
}

#[repr(C)]
pub struct Parser {
    pub data: NodeData,
    pub size: u32,
    pub capacity: u32,
    pub status: i32,
    pub exiting: i32,
    pub tokbuf: UnpackerReader,
    pub items: [Node; MPACK_MAX_OBJECT_DEPTH as usize + 1],
}

/// Parser enter/exit walk callback matching `mpack_walk_cb`.
pub type Walk = unsafe extern "C" fn(*mut Parser, *mut Node);

// ---------------------------------------------------------------------------
// Safe Rust conversion helpers (port of conv.c)
// ---------------------------------------------------------------------------

#[inline]
pub fn pack_nil() -> Token {
    Token {
        kind: MPACK_TOKEN_NIL,
        length: 0,
        data: TokenData {
            value: Value { lo: 0, hi: 0 },
        },
    }
}

#[inline]
pub fn pack_boolean(v: bool) -> Token {
    Token {
        kind: MPACK_TOKEN_BOOLEAN,
        length: 1,
        data: TokenData {
            value: Value {
                lo: u32::from(v),
                hi: 0,
            },
        },
    }
}

#[inline]
pub fn pack_uint(v: u64) -> Token {
    Token {
        kind: MPACK_TOKEN_UINT,
        length: 0,
        data: TokenData {
            value: Value {
                lo: v as u32,
                hi: (v >> 32) as u32,
            },
        },
    }
}

#[inline]
pub fn pack_sint(v: i64) -> Token {
    if v < 0 {
        let mut rv = pack_uint(v as u64);
        rv.kind = MPACK_TOKEN_SINT;
        rv
    } else {
        pack_uint(v as u64)
    }
}

#[inline]
pub fn pack_float_fast(v: f64) -> Token {
    if (v as f32) as f64 == v {
        let bits = (v as f32).to_bits();
        Token {
            kind: MPACK_TOKEN_FLOAT,
            length: 4,
            data: TokenData {
                value: Value { lo: bits, hi: 0 },
            },
        }
    } else {
        let bits = v.to_bits();
        Token {
            kind: MPACK_TOKEN_FLOAT,
            length: 8,
            data: TokenData {
                value: Value {
                    lo: bits as u32,
                    hi: (bits >> 32) as u32,
                },
            },
        }
    }
}

/// Pack a Lua double matching libmpack's `mpack_pack_number` byte for byte.
#[inline]
pub fn pack_number(v: f64) -> Token {
    const POW2_32: f64 = 4_294_967_296.0;
    if !v.is_finite() {
        return pack_float_fast(v);
    }
    let vabs = if v < 0.0 { -v } else { v };
    if v < -9_223_372_036_854_775_808.0 || vabs >= 18_446_744_073_709_551_616.0 {
        return pack_float_fast(v);
    }
    let hi_f = (vabs / POW2_32).trunc();
    let hi = hi_f as u32;
    let lo = (vabs - f64::from(hi) * POW2_32) as u32;

    let tok = if v < 0.0 {
        let mut tc_hi = !hi;
        let tc_lo = (!lo).wrapping_add(1);
        if tc_lo == 0 {
            tc_hi = tc_hi.wrapping_add(1);
        }
        let length = if tc_lo == 0 && tc_hi == 0 {
            1
        } else if tc_hi != 0xffff_ffff || tc_lo < 0x8000_0000 {
            // Not sign-extended from 32 bits: needs int 64 (Neovim efa6905a20).
            8
        } else if tc_lo < 0xffff_8000 {
            4
        } else if tc_lo < 0xffff_ff80 {
            2
        } else {
            1
        };
        Token {
            kind: MPACK_TOKEN_SINT,
            length,
            data: TokenData {
                value: Value {
                    lo: tc_lo,
                    hi: tc_hi,
                },
            },
        }
    } else {
        let length = if hi != 0 {
            8
        } else if lo > 0xffff {
            4
        } else if lo > 0xff {
            2
        } else {
            1
        };
        Token {
            kind: MPACK_TOKEN_UINT,
            length,
            data: TokenData {
                value: Value { lo, hi },
            },
        }
    };

    if unpack_number(tok) != v {
        return pack_float_fast(v);
    }
    tok
}

#[inline]
pub fn pack_str(len: u32) -> Token {
    Token {
        kind: MPACK_TOKEN_STR,
        length: len,
        data: TokenData {
            value: Value { lo: 0, hi: 0 },
        },
    }
}

#[inline]
pub fn pack_bin(len: u32) -> Token {
    Token {
        kind: MPACK_TOKEN_BIN,
        length: len,
        data: TokenData {
            value: Value { lo: 0, hi: 0 },
        },
    }
}

#[inline]
pub fn pack_ext(ext_type: i32, len: u32) -> Token {
    Token {
        kind: MPACK_TOKEN_EXT,
        length: len,
        data: TokenData { ext_type },
    }
}

#[inline]
pub fn pack_array(len: u32) -> Token {
    Token {
        kind: MPACK_TOKEN_ARRAY,
        length: len,
        data: TokenData {
            value: Value { lo: 0, hi: 0 },
        },
    }
}

#[inline]
pub fn pack_map(len: u32) -> Token {
    Token {
        kind: MPACK_TOKEN_MAP,
        length: len,
        data: TokenData {
            value: Value { lo: 0, hi: 0 },
        },
    }
}

#[inline]
fn token_value(t: Token) -> Value {
    // SAFETY: Primitive tokens (BOOL/UINT/SINT/FLOAT) always store `data.value`.
    unsafe { t.data.value }
}

/// Extract the extension type tag from an `MPACK_TOKEN_EXT` token.
#[inline]
pub fn token_ext_type(t: Token) -> i32 {
    debug_assert_eq!(t.kind, MPACK_TOKEN_EXT);
    // SAFETY: `MPACK_TOKEN_EXT` tokens always store `data.ext_type`.
    unsafe { t.data.ext_type }
}

#[inline]
pub fn unpack_boolean(t: Token) -> bool {
    let v = token_value(t);
    v.lo != 0 || v.hi != 0
}

#[inline]
pub fn unpack_uint(t: Token) -> u64 {
    let v = token_value(t);
    (u64::from(v.hi) << 32) | u64::from(v.lo)
}

#[inline]
pub fn unpack_sint(t: Token) -> i64 {
    let v = token_value(t);
    let mut rv = u64::from(v.lo);
    if t.length == 8 {
        rv |= u64::from(v.hi) << 32;
    }
    let shift = (t.length * 8) - 1;
    let mask = (1u64 << shift) - 1;
    rv = (!rv & mask).wrapping_add(1);
    -((rv - 1) as i64) - 1
}

#[inline]
pub fn unpack_float_fast(t: Token) -> f64 {
    let v = token_value(t);
    if t.length == 4 {
        f64::from(f32::from_bits(v.lo))
    } else {
        f64::from_bits((u64::from(v.hi) << 32) | u64::from(v.lo))
    }
}

#[inline]
pub fn unpack_number(t: Token) -> f64 {
    const POW2_32: f64 = 4_294_967_296.0;
    if t.kind == MPACK_TOKEN_FLOAT {
        return unpack_float_fast(t);
    }
    let v = token_value(t);
    let mut hi = v.hi;
    let mut lo = v.lo;
    if t.kind == MPACK_TOKEN_SINT {
        if hi == 0 && t.length < 8 {
            let mask = (1u32 << ((t.length * 8) - 1)) - 1;
            lo = !lo & mask;
        } else {
            hi = !hi;
            lo = !lo;
        }
        lo = lo.wrapping_add(1);
        if lo == 0 {
            hi = hi.wrapping_add(1);
        }
    }
    let rv = f64::from(lo) + POW2_32 * f64::from(hi);
    if t.kind == MPACK_TOKEN_SINT { -rv } else { rv }
}

// ---------------------------------------------------------------------------
// Safe Rust tokenizer & writer (port of mpack_core.c)
// ---------------------------------------------------------------------------

#[inline]
fn make_value_token(kind: i32, length: u32, lo: u32, hi: u32) -> Token {
    Token {
        kind,
        length,
        data: TokenData {
            value: Value { lo, hi },
        },
    }
}

#[inline]
fn make_blob_token(kind: i32, length: u32, ext_type: i32) -> Token {
    Token {
        kind,
        length,
        data: TokenData { ext_type },
    }
}

fn rvalue_slice(kind: i32, remaining: u32, buf: &[u8]) -> (i32, usize, Token) {
    let req = remaining as usize;
    if buf.len() < req {
        return (
            MPACK_EOF,
            0,
            Token {
                kind: 0,
                length: remaining,
                ..Token::default()
            },
        );
    }
    let mut lo = 0u32;
    let mut hi = 0u32;
    let mut rem = remaining;
    let mut idx = 0usize;
    while rem > 0 {
        let byte = u32::from(buf[idx]);
        idx += 1;
        rem -= 1;
        let shift = (rem % 4) * 8;
        lo |= byte << shift;
        if rem == 4 {
            hi = lo;
            lo = 0;
        }
    }
    let mut out_kind = kind;
    if kind == MPACK_TOKEN_SINT {
        let msb = match remaining {
            8 => (hi >> 31) != 0,
            4 => (lo >> 31) != 0,
            2 => (lo >> 15) != 0,
            1 => (lo >> 7) != 0,
            _ => false,
        };
        if !msb {
            out_kind = MPACK_TOKEN_UINT;
        }
    }
    (MPACK_OK, idx, make_value_token(out_kind, remaining, lo, hi))
}

fn rblob_slice(kind: i32, tlen: u32, buf: &[u8]) -> (i32, usize, Token) {
    let required = tlen + u32::from(kind == MPACK_TOKEN_EXT);
    if buf.len() < required as usize {
        return (
            MPACK_EOF,
            0,
            Token {
                kind: 0,
                length: required,
                ..Token::default()
            },
        );
    }
    let (_, used, len_tok) = rvalue_slice(MPACK_TOKEN_UINT, tlen, buf);
    let len = token_value(len_tok).lo;
    if kind == MPACK_TOKEN_EXT {
        let ext_type = i32::from(buf[used]);
        (MPACK_OK, used + 1, make_blob_token(kind, len, ext_type))
    } else {
        (MPACK_OK, used, make_blob_token(kind, len, 0))
    }
}

/// Decode a single MessagePack token header from `buf`.
///
/// Returns `(status, bytes_consumed, token)`. On `MPACK_EOF`, `token.length`
/// carries the remaining byte count needed after the lead byte (matching `mpack_rtoken`).
pub fn rtoken_slice(buf: &[u8]) -> (i32, usize, Token) {
    let Some(&t) = buf.first() else {
        return (MPACK_EOF, 0, Token::default());
    };
    let rest = &buf[1..];
    if t < 0x80 {
        return (
            MPACK_OK,
            1,
            make_value_token(MPACK_TOKEN_UINT, 1, u32::from(t), 0),
        );
    }
    if t < 0x90 {
        return (
            MPACK_OK,
            1,
            make_blob_token(MPACK_TOKEN_MAP, u32::from(t & 0x0f), 0),
        );
    }
    if t < 0xa0 {
        return (
            MPACK_OK,
            1,
            make_blob_token(MPACK_TOKEN_ARRAY, u32::from(t & 0x0f), 0),
        );
    }
    if t < 0xc0 {
        return (
            MPACK_OK,
            1,
            make_blob_token(MPACK_TOKEN_STR, u32::from(t & 0x1f), 0),
        );
    }
    if t >= 0xe0 {
        return (
            MPACK_OK,
            1,
            make_value_token(MPACK_TOKEN_SINT, 1, u32::from(t), 0),
        );
    }
    match t {
        0xc0 => (MPACK_OK, 1, make_value_token(MPACK_TOKEN_NIL, 0, 0, 0)),
        0xc2 => (MPACK_OK, 1, make_value_token(MPACK_TOKEN_BOOLEAN, 1, 0, 0)),
        0xc3 => (MPACK_OK, 1, make_value_token(MPACK_TOKEN_BOOLEAN, 1, 1, 0)),
        0xc4..=0xc6 => {
            let (st, n, tok) = rblob_slice(MPACK_TOKEN_BIN, 1u32 << (t - 0xc4), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xc7..=0xc9 => {
            let (st, n, tok) = rblob_slice(MPACK_TOKEN_EXT, 1u32 << (t - 0xc7), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xca | 0xcb => {
            let (st, n, tok) = rvalue_slice(MPACK_TOKEN_FLOAT, 1u32 << (t - 0xc8), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xcc..=0xcf => {
            let (st, n, tok) = rvalue_slice(MPACK_TOKEN_UINT, 1u32 << (t - 0xcc), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xd0..=0xd3 => {
            let (st, n, tok) = rvalue_slice(MPACK_TOKEN_SINT, 1u32 << (t - 0xd0), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xd4..=0xd8 => {
            let Some(&ext_type) = rest.first() else {
                return (
                    MPACK_EOF,
                    1,
                    Token {
                        kind: 0,
                        length: 1,
                        ..Token::default()
                    },
                );
            };
            (
                MPACK_OK,
                2,
                make_blob_token(MPACK_TOKEN_EXT, 1u32 << (t - 0xd4), i32::from(ext_type)),
            )
        }
        0xd9..=0xdb => {
            let (st, n, tok) = rblob_slice(MPACK_TOKEN_STR, 1u32 << (t - 0xd9), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xdc | 0xdd => {
            let (st, n, tok) = rblob_slice(MPACK_TOKEN_ARRAY, 1u32 << (t - 0xdb), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        0xde | 0xdf => {
            let (st, n, tok) = rblob_slice(MPACK_TOKEN_MAP, 1u32 << (t - 0xdd), rest);
            (st, if st == MPACK_OK { 1 + n } else { 1 }, tok)
        }
        _ => (MPACK_ERROR, 1, Token::default()),
    }
}

/// Stateful streaming token reader matching `mpack_read`.
///
/// Returns `(status, bytes_consumed, token)`.
pub fn read_slice(tb: &mut UnpackerReader, buf: &[u8]) -> (i32, usize, Token) {
    if buf.is_empty() {
        return (MPACK_EOF, 0, Token::default());
    }
    if tb.passthrough != 0 {
        let len = (buf.len().min(tb.passthrough as usize)) as u32;
        tb.passthrough -= len;
        let tok = Token {
            kind: MPACK_TOKEN_CHUNK,
            length: len,
            data: TokenData {
                chunk_ptr: buf.as_ptr(),
            },
        };
        return (MPACK_OK, len as usize, tok);
    }

    let initial_ppos = tb.ppos;
    let src: &[u8] = if tb.plen != 0 {
        let need = tb.plen - tb.ppos;
        let count = need.min(buf.len());
        tb.pending[tb.ppos..tb.ppos + count].copy_from_slice(&buf[..count]);
        tb.ppos += count;
        if tb.ppos < tb.plen {
            return (MPACK_EOF, buf.len(), Token::default());
        }
        &tb.pending[..tb.ppos]
    } else {
        buf
    };

    let (status, consumed, tok) = rtoken_slice(src);
    if status != MPACK_OK {
        if status != MPACK_EOF {
            return (MPACK_ERROR, 0, Token::default());
        }
        debug_assert_eq!(tb.plen, 0);
        tb.plen = tok.length as usize + 1;
        debug_assert!(tb.plen <= tb.pending.len());
        let count = tb.plen.min(buf.len());
        tb.pending[..count].copy_from_slice(&buf[..count]);
        tb.ppos = count;
        return (MPACK_EOF, buf.len(), Token::default());
    }

    let advanced = consumed - initial_ppos;
    tb.plen = 0;
    tb.ppos = 0;
    if tok.kind > MPACK_TOKEN_MAP {
        tb.passthrough = tok.length;
    }
    (MPACK_OK, advanced, tok)
}

/// Encode a single token header into `out` (port of `mpack_wtoken`).
pub fn write_token(tok: &Token, out: &mut Vec<u8>) -> i32 {
    match tok.kind {
        MPACK_TOKEN_NIL => out.push(0xc0),
        MPACK_TOKEN_BOOLEAN => out.push(if token_value(*tok).lo != 0 {
            0xc3
        } else {
            0xc2
        }),
        MPACK_TOKEN_UINT => {
            let v = token_value(*tok);
            if v.hi != 0 {
                out.push(0xcf);
                out.extend_from_slice(&v.hi.to_be_bytes());
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else if v.lo > 0xffff {
                out.push(0xce);
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else if v.lo > 0xff {
                out.push(0xcd);
                out.extend_from_slice(&(v.lo as u16).to_be_bytes());
            } else if v.lo > 0x7f {
                out.push(0xcc);
                out.push(v.lo as u8);
            } else {
                out.push(v.lo as u8);
            }
        }
        MPACK_TOKEN_SINT => {
            let v = token_value(*tok);
            // `hi` is all ones for a negative value that fits in 32 bits, or 0 for tokens
            // read back from msgpack, which are not sign-extended (Neovim efa6905a20).
            if (v.hi != 0 && v.hi != 0xffff_ffff) || v.lo < 0x8000_0000 {
                out.push(0xd3);
                out.extend_from_slice(&v.hi.to_be_bytes());
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else if v.lo < 0xffff_8000 {
                out.push(0xd2);
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else if v.lo < 0xffff_ff80 {
                out.push(0xd1);
                out.extend_from_slice(&(v.lo as u16).to_be_bytes());
            } else if v.lo < 0xffff_ffe0 {
                out.push(0xd0);
                out.push(v.lo as u8);
            } else {
                out.push((0x100u32.wrapping_add(v.lo)) as u8);
            }
        }
        MPACK_TOKEN_FLOAT => {
            let v = token_value(*tok);
            if tok.length == 4 {
                out.push(0xca);
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else if tok.length == 8 {
                out.push(0xcb);
                out.extend_from_slice(&v.hi.to_be_bytes());
                out.extend_from_slice(&v.lo.to_be_bytes());
            } else {
                return MPACK_ERROR;
            }
        }
        MPACK_TOKEN_BIN => {
            let len = tok.length;
            if len < 0x100 {
                out.push(0xc4);
                out.push(len as u8);
            } else if len < 0x10000 {
                out.push(0xc5);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xc6);
                out.extend_from_slice(&len.to_be_bytes());
            }
        }
        MPACK_TOKEN_STR => {
            let len = tok.length;
            if len < 0x20 {
                out.push((0xa0 | len) as u8);
            } else if len < 0x100 {
                out.push(0xd9);
                out.push(len as u8);
            } else if len < 0x10000 {
                out.push(0xda);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xdb);
                out.extend_from_slice(&len.to_be_bytes());
            }
        }
        MPACK_TOKEN_EXT => {
            let ext_type = token_ext_type(*tok);
            let t = ext_type as u8;
            let len = tok.length;
            match len {
                1 => {
                    out.push(0xd4);
                    out.push(t);
                }
                2 => {
                    out.push(0xd5);
                    out.push(t);
                }
                4 => {
                    out.push(0xd6);
                    out.push(t);
                }
                8 => {
                    out.push(0xd7);
                    out.push(t);
                }
                16 => {
                    out.push(0xd8);
                    out.push(t);
                }
                _ if len < 0x100 => {
                    out.push(0xc7);
                    out.push(len as u8);
                    out.push(t);
                }
                _ if len < 0x10000 => {
                    out.push(0xc8);
                    out.extend_from_slice(&(len as u16).to_be_bytes());
                    out.push(t);
                }
                _ => {
                    out.push(0xc9);
                    out.extend_from_slice(&len.to_be_bytes());
                    out.push(t);
                }
            }
        }
        MPACK_TOKEN_ARRAY => {
            let len = tok.length;
            if len < 0x10 {
                out.push((0x90 | len) as u8);
            } else if len < 0x10000 {
                out.push(0xdc);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xdd);
                out.extend_from_slice(&len.to_be_bytes());
            }
        }
        MPACK_TOKEN_MAP => {
            let len = tok.length;
            if len < 0x10 {
                out.push((0x80 | len) as u8);
            } else if len < 0x10000 {
                out.push(0xde);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xdf);
                out.extend_from_slice(&len.to_be_bytes());
            }
        }
        _ => return MPACK_ERROR,
    }
    MPACK_OK
}

// ---------------------------------------------------------------------------
// Safe Rust RPC session state machine (port of rpc.c)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
pub struct RpcMessage {
    pub id: u32,
    pub data: i32,
}

#[derive(Clone, Copy, Default)]
struct RpcSlot {
    used: bool,
    msg: RpcMessage,
}

pub struct RpcSession {
    reader: UnpackerReader,
    recv_toks: [Token; 3],
    recv_index: usize,
    request_id: u32,
    slots: Vec<RpcSlot>,
}

impl RpcSession {
    pub fn new(capacity: usize) -> Self {
        let cap = if capacity == 0 {
            MPACK_RPC_MAX_REQUESTS
        } else {
            capacity
        };
        Self {
            reader: UnpackerReader::default(),
            recv_toks: [Token::default(); 3],
            recv_index: 0,
            request_id: 0,
            slots: vec![RpcSlot::default(); cap],
        }
    }

    fn grow(&mut self) {
        let new_cap = self.slots.len() * 2;
        let old = core::mem::replace(&mut self.slots, vec![RpcSlot::default(); new_cap]);
        for slot in old {
            if slot.used {
                let _ = self.put(slot.msg);
            }
        }
    }

    fn put(&mut self, msg: RpcMessage) -> i32 {
        let cap = self.slots.len();
        let mut hash = (msg.id as usize) % cap;
        for _ in 0..cap {
            if !self.slots[hash].used || self.slots[hash].msg.id == msg.id {
                if self.slots[hash].used && self.slots[hash].msg.id == msg.id {
                    return 0;
                }
                self.slots[hash] = RpcSlot { used: true, msg };
                return 1;
            }
            hash = if hash > 0 { hash - 1 } else { cap - 1 };
        }
        -1
    }

    fn pop(&mut self, msg: &mut RpcMessage) -> bool {
        let cap = self.slots.len();
        let mut hash = (msg.id as usize) % cap;
        for _ in 0..cap {
            if self.slots[hash].used && self.slots[hash].msg.id == msg.id {
                *msg = self.slots[hash].msg;
                self.slots[hash].used = false;
                return true;
            }
            hash = if hash > 0 { hash - 1 } else { cap - 1 };
        }
        false
    }

    fn receive_tok(&mut self, tok: Token, msg: &mut RpcMessage) -> i32 {
        if self.recv_index == 0 {
            if tok.kind != MPACK_TOKEN_ARRAY {
                return MPACK_RPC_EARRAY;
            }
            if tok.length < 3 || tok.length > 4 {
                return MPACK_RPC_EARRAYL;
            }
            self.recv_toks[0] = tok;
            self.recv_index = 1;
            return MPACK_EOF;
        }
        if self.recv_index == 1 {
            if tok.kind != MPACK_TOKEN_UINT || tok.length > 1 {
                return MPACK_RPC_ETYPE;
            }
            let lo = token_value(tok).lo;
            if lo > 2 {
                return MPACK_RPC_ETYPE;
            }
            if lo < 2 && self.recv_toks[0].length != 4 {
                return MPACK_RPC_EARRAYL;
            }
            if lo == 2 && self.recv_toks[0].length != 3 {
                return MPACK_RPC_EARRAYL;
            }
            self.recv_toks[1] = tok;
            self.recv_index = 2;
            if lo < 2 {
                return MPACK_EOF;
            }
            self.recv_index = 0;
            return MPACK_RPC_NOTIFICATION;
        }
        debug_assert_eq!(self.recv_index, 2);
        if tok.kind != MPACK_TOKEN_UINT || tok.length > 4 {
            return MPACK_RPC_EMSGID;
        }
        msg.id = token_value(tok).lo;
        msg.data = 0;
        let kind = token_value(self.recv_toks[1]).lo as i32 + MPACK_RPC_REQUEST;
        if kind == MPACK_RPC_RESPONSE && !self.pop(msg) {
            return MPACK_RPC_ERESPID;
        }
        self.recv_index = 0;
        kind
    }

    /// Feed bytes into the RPC session header parser. Returns `(status, bytes_consumed)`.
    pub fn receive_slice(&mut self, buf: &[u8], msg: &mut RpcMessage) -> (i32, usize) {
        let mut pos = 0;
        loop {
            let (st, n, tok) = read_slice(&mut self.reader, &buf[pos..]);
            pos += n;
            if st != MPACK_OK {
                return (st, pos);
            }
            let r = self.receive_tok(tok, msg);
            if r >= MPACK_RPC_REQUEST || pos >= buf.len() {
                return (r, pos);
            }
        }
    }

    pub fn encode_request(&mut self, data: i32) -> Vec<u8> {
        let id = loop {
            let msg = RpcMessage {
                id: self.request_id,
                data,
            };
            let st = self.put(msg);
            if st == -1 {
                self.grow();
                continue;
            }
            self.request_id = (self.request_id + 1) % 0xffff_ffff;
            if st == 1 {
                break msg.id;
            }
        };
        let mut out = Vec::with_capacity(8);
        let _ = write_token(&pack_array(4), &mut out);
        let _ = write_token(&pack_uint(0), &mut out);
        let _ = write_token(&pack_uint(u64::from(id)), &mut out);
        out
    }

    pub fn encode_reply(&self, id: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(8);
        let _ = write_token(&pack_array(4), &mut out);
        let _ = write_token(&pack_uint(1), &mut out);
        let _ = write_token(&pack_uint(u64::from(id)), &mut out);
        out
    }

    pub fn encode_notify(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4);
        let _ = write_token(&pack_array(3), &mut out);
        let _ = write_token(&pack_uint(2), &mut out);
        out
    }
}

// ---------------------------------------------------------------------------
// Safe Rust parser stack helpers
// ---------------------------------------------------------------------------

impl Node {
    #[inline]
    fn reset_for_push(&mut self) {
        self.data = [NodeData::default(); 2];
        self.position = 0;
        self.key_visited = 0;
    }
}

/// Returns `true` when `node` has consumed all expected child elements or chunk bytes.
#[inline]
pub fn node_is_complete(node: &Node) -> bool {
    !(node.token.kind > MPACK_TOKEN_CHUNK && node.position < node.token.length as usize)
}

/// Advance `parent`'s child/byte progress after popping `popped`.
#[inline]
pub fn advance_parent_after_pop(parent: &mut Node, popped: &Node) {
    if parent.position == usize::MAX {
        return;
    }
    if popped.token.kind == MPACK_TOKEN_CHUNK {
        parent.position += popped.token.length as usize;
    } else if parent.token.kind == MPACK_TOKEN_MAP {
        if parent.key_visited != 0 {
            parent.position += 1;
        }
        parent.key_visited = i32::from(parent.key_visited == 0);
    } else {
        parent.position += 1;
    }
}

/// Push a fresh node onto the parser stack slice and return its 1-based slot index.
#[inline]
pub fn parser_push_in_slice(items: &mut [Node], size: &mut u32) -> usize {
    let idx = *size as usize + 1;
    items[idx].reset_for_push();
    *size += 1;
    idx
}

/// Pop the top node if complete, updating its parent's progress, and return the popped slot index.
#[inline]
pub fn parser_pop_in_slice(items: &mut [Node], size: &mut u32) -> Option<usize> {
    let top_idx = *size as usize;
    if !node_is_complete(&items[top_idx]) {
        return None;
    }
    let popped = items[top_idx];
    advance_parent_after_pop(&mut items[top_idx - 1], &popped);
    *size -= 1;
    Some(top_idx)
}

/// Pure Safe Rust msgpack value skipper matching `mpack_parse(..., nop, nop)`.
pub fn skip_value_slice(buf: &[u8]) -> (i32, usize) {
    let mut reader = UnpackerReader::default();
    let mut stack = [0usize; MPACK_MAX_OBJECT_DEPTH as usize + 1];
    stack[0] = 1;
    let mut depth = 0usize;
    let mut pos = 0usize;

    while pos < buf.len() {
        let (status, n, tok) = read_slice(&mut reader, &buf[pos..]);
        if status == MPACK_EOF {
            pos += n;
            continue;
        }
        if status == MPACK_ERROR {
            return (MPACK_ERROR, pos);
        }
        pos += n;

        match tok.kind {
            MPACK_TOKEN_ARRAY if tok.length > 0 => {
                if depth + 1 > MPACK_MAX_OBJECT_DEPTH as usize {
                    return (MPACK_NOMEM, pos);
                }
                stack[depth] -= 1;
                depth += 1;
                stack[depth] = tok.length as usize;
                continue;
            }
            MPACK_TOKEN_MAP if tok.length > 0 => {
                if depth + 1 > MPACK_MAX_OBJECT_DEPTH as usize {
                    return (MPACK_NOMEM, pos);
                }
                stack[depth] -= 1;
                depth += 1;
                stack[depth] = (tok.length as usize).saturating_mul(2);
                continue;
            }
            MPACK_TOKEN_STR | MPACK_TOKEN_BIN | MPACK_TOKEN_EXT if tok.length > 0 => {
                // `read_slice` has set `reader.passthrough = tok.length`; wait for chunks.
                continue;
            }
            MPACK_TOKEN_CHUNK => {
                if reader.passthrough > 0 {
                    continue;
                }
                stack[depth] -= 1;
            }
            _ => {
                stack[depth] -= 1;
            }
        }

        while stack[depth] == 0 {
            if depth == 0 {
                return (MPACK_OK, pos);
            }
            depth -= 1;
        }
    }

    (MPACK_EOF, pos)
}

// ---------------------------------------------------------------------------
// Thin C-ABI-compatible adapters for existing #[repr(C)] call sites
// ---------------------------------------------------------------------------

/// # Safety
/// `parser` must point to a `Parser` struct with at least `capacity + 1` nodes
/// (or `MPACK_MAX_OBJECT_DEPTH + 1` when `capacity == 0`).
pub unsafe fn parser_init(parser: *mut Parser, capacity: u32) {
    // SAFETY: Caller guarantees `parser` has storage for `capacity + 1` (or `MPACK_MAX_OBJECT_DEPTH + 1`) nodes.
    unsafe {
        (*parser).tokbuf.reset();
        (*parser).data.pointer = ptr::null_mut();
        (*parser).capacity = if capacity != 0 {
            capacity
        } else {
            MPACK_MAX_OBJECT_DEPTH
        };
        (*parser).size = 0;
        (*parser).exiting = 0;
        let items_ptr = (*parser).items.as_mut_ptr();
        ptr::write_bytes(items_ptr, 0, (*parser).capacity as usize + 1);
        (*items_ptr).position = usize::MAX;
        (*parser).status = 0;
    }
}

fn parse_tok(parser: &mut Parser, tok: Token, enter: Walk, exit: Walk) -> i32 {
    if parser.status == MPACK_EXCEPTION {
        return MPACK_EXCEPTION;
    }
    let slots_len = parser.capacity as usize + 1;
    let parser_ptr: *mut Parser = parser;
    // SAFETY: `parser` has `capacity + 1` initialized nodes and valid `enter`/`exit` callbacks.
    // Slices over `items` are dropped before invoking `enter` or `exit` to avoid aliasing with `parser`.
    unsafe {
        let items_ptr = (*parser_ptr).items.as_mut_ptr();
        if (*parser_ptr).exiting == 0 {
            if (*parser_ptr).size == (*parser_ptr).capacity {
                return MPACK_NOMEM;
            }
            let idx = {
                let items = core::slice::from_raw_parts_mut(items_ptr, slots_len);
                let mut size = (*parser_ptr).size;
                let idx = parser_push_in_slice(items, &mut size);
                items[idx].token = tok;
                (*parser_ptr).size = size;
                idx
            };
            enter(parser_ptr, items_ptr.add(idx));
            if (*parser_ptr).status == MPACK_EXCEPTION {
                return MPACK_EXCEPTION;
            }
            (*parser_ptr).exiting = 1;
            return MPACK_EOF;
        }
        (*parser_ptr).exiting = 0;
        loop {
            let popped_idx = {
                let items = core::slice::from_raw_parts_mut(items_ptr, slots_len);
                let mut size = (*parser_ptr).size;
                let idx = parser_pop_in_slice(items, &mut size);
                (*parser_ptr).size = size;
                idx
            };
            let Some(idx) = popped_idx else {
                break;
            };
            exit(parser_ptr, items_ptr.add(idx));
            if (*parser_ptr).status == MPACK_EXCEPTION {
                return MPACK_EXCEPTION;
            }
            if (*parser_ptr).size == 0 {
                return MPACK_OK;
            }
        }
        MPACK_EOF
    }
}

/// # Safety
/// `parser`, `data`, and `size` must be valid non-null pointers, and `*data` must
/// be readable for `*size` bytes.
pub unsafe fn parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
    enter: Walk,
    exit: Walk,
) -> i32 {
    // SAFETY: Caller guarantees valid `parser`, `data`, `size`, and readable input buffer.
    unsafe {
        let mut status = MPACK_EOF;
        if (*parser).status == MPACK_EXCEPTION {
            return MPACK_EXCEPTION;
        }
        while *size != 0 && status != 0 {
            let buf_save = *data;
            let len_save = *size;
            let slice = core::slice::from_raw_parts(*data, *size);
            let (st, n, tok) = read_slice(&mut (*parser).tokbuf, slice);
            *data = (*data).add(n);
            *size -= n;
            status = st;
            if status == MPACK_EOF {
                continue;
            }
            if status == MPACK_ERROR {
                *data = buf_save;
                *size = len_save;
                break;
            }
            loop {
                status = parse_tok(&mut *parser, tok, enter, exit);
                if (*parser).status == MPACK_EXCEPTION {
                    return MPACK_EXCEPTION;
                }
                if (*parser).exiting == 0 {
                    break;
                }
            }
            if status == MPACK_NOMEM {
                *data = buf_save;
                *size = len_save;
                break;
            }
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum DecodedEvent {
        Nil,
        Bool(bool),
        Uint(u64),
        Sint(i64),
        Float(u64),
        Array(u32),
        Map(u32),
        Bin(u32),
        Str(u32),
        Ext(i32, u32),
        Bytes(Vec<u8>),
    }

    fn decode_stream_with_chunks(stream: &[u8], chunk_sizes: &[usize]) -> Vec<DecodedEvent> {
        let mut reader = UnpackerReader::default();
        let mut events = Vec::new();
        let mut pos = 0usize;
        let mut ci = 0usize;
        let mut cur_bytes: Option<(usize, Vec<u8>)> = None;

        while pos < stream.len() {
            let step = chunk_sizes[ci % chunk_sizes.len()].min(stream.len() - pos);
            ci += 1;
            let mut slice = &stream[pos..pos + step];
            pos += step;
            while !slice.is_empty() {
                let (st, n, tok) = read_slice(&mut reader, slice);
                slice = &slice[n..];
                if st == MPACK_EOF {
                    break;
                }
                assert_eq!(st, MPACK_OK, "unexpected decode status {st}");
                match tok.kind {
                    MPACK_TOKEN_NIL => events.push(DecodedEvent::Nil),
                    MPACK_TOKEN_BOOLEAN => events.push(DecodedEvent::Bool(unpack_boolean(tok))),
                    MPACK_TOKEN_UINT => events.push(DecodedEvent::Uint(unpack_uint(tok))),
                    MPACK_TOKEN_SINT => events.push(DecodedEvent::Sint(unpack_sint(tok))),
                    MPACK_TOKEN_FLOAT => {
                        events.push(DecodedEvent::Float(unpack_float_fast(tok).to_bits()))
                    }
                    MPACK_TOKEN_ARRAY => events.push(DecodedEvent::Array(tok.length)),
                    MPACK_TOKEN_MAP => events.push(DecodedEvent::Map(tok.length)),
                    MPACK_TOKEN_BIN => {
                        events.push(DecodedEvent::Bin(tok.length));
                        if tok.length > 0 {
                            cur_bytes = Some((tok.length as usize, Vec::new()));
                        } else {
                            events.push(DecodedEvent::Bytes(Vec::new()));
                        }
                    }
                    MPACK_TOKEN_STR => {
                        events.push(DecodedEvent::Str(tok.length));
                        if tok.length > 0 {
                            cur_bytes = Some((tok.length as usize, Vec::new()));
                        } else {
                            events.push(DecodedEvent::Bytes(Vec::new()));
                        }
                    }
                    MPACK_TOKEN_EXT => {
                        let ext = token_ext_type(tok);
                        events.push(DecodedEvent::Ext(ext, tok.length));
                        if tok.length > 0 {
                            cur_bytes = Some((tok.length as usize, Vec::new()));
                        } else {
                            events.push(DecodedEvent::Bytes(Vec::new()));
                        }
                    }
                    MPACK_TOKEN_CHUNK => {
                        // SAFETY: `read_slice` set `chunk_ptr` into the live `slice` with `tok.length` bytes.
                        let chunk = unsafe {
                            core::slice::from_raw_parts(tok.data.chunk_ptr, tok.length as usize)
                        };
                        let (rem, buf) = cur_bytes.as_mut().expect("chunk without header");
                        buf.extend_from_slice(chunk);
                        *rem -= chunk.len();
                        if *rem == 0 {
                            let (_, done) = cur_bytes.take().unwrap();
                            events.push(DecodedEvent::Bytes(done));
                        }
                    }
                    other => panic!("unexpected token kind {other}"),
                }
            }
        }
        assert!(cur_bytes.is_none(), "incomplete blob at end of stream");
        assert_eq!(reader.plen, 0);
        assert_eq!(reader.passthrough, 0);
        events
    }

    fn unhex(s: &str) -> Vec<u8> {
        assert_eq!(s.len() % 2, 0);
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn split_messages_decode_identically() {
        let fixture_path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/vendored/mpack/rpc_golden.json"
        );
        let text = std::fs::read_to_string(fixture_path).expect("read rpc_golden.json");
        let mut streams = Vec::new();
        for key in ["\"request_hex\": \"", "\"response_hex\": \""] {
            let start = text.find(key).expect("hex key") + key.len();
            let end = text[start..].find('"').expect("closing quote") + start;
            streams.push(unhex(&text[start..end]));
        }

        for stream in &streams {
            assert!(!stream.is_empty());
            let expected = decode_stream_with_chunks(stream, &[stream.len()]);
            assert!(!expected.is_empty());

            // 1-byte chunks
            assert_eq!(decode_stream_with_chunks(stream, &[1]), expected);
            // Prime chunk sizes
            assert_eq!(decode_stream_with_chunks(stream, &[2, 3, 5, 7]), expected);
            // Every single 2-way split boundary across the entire RPC stream
            for split in 1..stream.len() {
                let got = decode_stream_with_chunks(stream, &[split, stream.len() - split]);
                assert_eq!(got, expected, "mismatch at split boundary {split}");
            }
        }
    }

    #[test]
    fn boundary_numbers_round_trip() {
        let ints: &[f64] = &[
            0.0,
            127.0,
            128.0,
            255.0,
            256.0,
            65535.0,
            65536.0,
            4_294_967_295.0,
            4_294_967_296.0,
            -1.0,
            -32.0,
            -33.0,
            -128.0,
            -129.0,
            -32768.0,
            -32769.0,
            -2_147_483_648.0,
            -2_147_483_649.0,
            9_007_199_254_740_991.0,
            -9_007_199_254_740_991.0,
            9_007_199_254_740_992.0,
            -9_007_199_254_740_992.0,
            9_223_372_036_854_775_808.0,
            -9_223_372_036_854_775_808.0,
            -18_446_744_073_709_549_568.0,
            -18_446_744_073_709_551_616.0,
            18_446_744_073_709_551_616.0,
            0.5,
            1e308,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for &v in ints {
            let tok = pack_number(v);
            let mut out = Vec::new();
            assert_eq!(write_token(&tok, &mut out), MPACK_OK);
            let mut reader = UnpackerReader::default();
            let (st, n, dec) = read_slice(&mut reader, &out);
            assert_eq!(st, MPACK_OK);
            assert_eq!(n, out.len());
            assert_eq!(unpack_number(dec), v, "round-trip failed for {v}");
        }
        assert_eq!(
            pack_number(-18_446_744_073_709_549_568.0).kind,
            MPACK_TOKEN_FLOAT
        );
    }

    #[test]
    fn unpack_number_sint_len8_hi0_no_panic() {
        let tok = make_value_token(MPACK_TOKEN_SINT, 8, 0x800, 0);
        let v = unpack_number(tok);
        assert!(v.is_finite());
    }

    #[test]
    fn receive_tok_checks_kind_before_value() {
        let mut sess = RpcSession::new(4);
        let mut msg = RpcMessage::default();
        assert_eq!(sess.receive_tok(pack_array(4), &mut msg), MPACK_EOF);
        assert_eq!(sess.receive_tok(pack_ext(1, 2), &mut msg), MPACK_RPC_ETYPE);
    }

    #[test]
    fn parser_stack_slice_tracks_map_and_chunk_progress() {
        let mut items = [Node::default(); 8];
        items[0].position = usize::MAX;
        let mut size = 0u32;

        // Push a 1-entry map: incomplete until both key and value are popped.
        let map_idx = parser_push_in_slice(&mut items, &mut size);
        assert_eq!(map_idx, 1);
        items[map_idx].token = pack_map(1);
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), None);

        // Push key (uint) -> completes immediately, toggles map's key_visited.
        let key_idx = parser_push_in_slice(&mut items, &mut size);
        items[key_idx].token = pack_uint(7);
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), Some(2));
        assert_eq!(items[map_idx].key_visited, 1);
        assert_eq!(items[map_idx].position, 0);

        // Push value (3-byte str) + 3-byte chunk -> completes str, then completes map.
        let str_idx = parser_push_in_slice(&mut items, &mut size);
        items[str_idx].token = pack_str(3);
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), None);

        let chunk_idx = parser_push_in_slice(&mut items, &mut size);
        items[chunk_idx].token = Token {
            kind: MPACK_TOKEN_CHUNK,
            length: 3,
            ..Token::default()
        };
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), Some(3));
        assert_eq!(items[str_idx].position, 3);
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), Some(2));
        assert_eq!(items[map_idx].position, 1);
        assert_eq!(items[map_idx].key_visited, 0);
        assert_eq!(parser_pop_in_slice(&mut items, &mut size), Some(1));
        assert_eq!(size, 0);
    }
}
