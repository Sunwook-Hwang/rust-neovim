//! Vendored libmpack token parser bindings.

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
}
