//! Vendored libmpack token parser bindings.

use crate::event::unpacker::{Reader as UnpackerReader, Token as UnpackerToken};
use crate::value::decode::msgpack::{Node, Parser, Token};

/// Parser enter/exit walk callback.
pub(crate) type Walk = unsafe extern "C" fn(*mut Parser, *mut Node);

unsafe extern "C" {
    pub(crate) fn mpack_unpack_boolean(token: Token) -> bool;
    pub(crate) fn mpack_unpack_sint(token: Token) -> i64;
    pub(crate) fn mpack_unpack_uint(token: Token) -> u64;
    pub(crate) fn mpack_unpack_float_fast(token: Token) -> f64;
    pub(crate) fn mpack_parser_init(parser: *mut Parser, capacity: u32);
    pub(crate) fn mpack_parse(
        parser: *mut Parser,
        data: *mut *const u8,
        size: *mut usize,
        enter: Walk,
        exit: Walk,
    ) -> i32;
    pub(crate) fn mpack_tokbuf_init(reader: *mut UnpackerReader);
    pub(crate) fn mpack_read(
        reader: *mut UnpackerReader,
        data: *mut *const u8,
        size: *mut usize,
        token: *mut UnpackerToken,
    ) -> i32;
    pub(crate) fn mpack_rtoken(
        data: *mut *const u8,
        size: *mut usize,
        token: *mut UnpackerToken,
    ) -> i32;
}
