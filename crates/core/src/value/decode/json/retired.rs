//! Retired `eval/decode.c` (REOVIM_RUST_CORE): its six exported entry points, the
//! `reovim_decode_host` table and the two `static` error callbacks the table named now live
//! here. Every scalar host field is the value of the original C initializer and every
//! pointer names the same object or function (checked by
//! `tests/evalrpc_retired_decode_encode_verify.py`).
#![allow(non_upper_case_globals)]
use super::super::msgpack::{
    Parser, reovim_mpack_error_free, reovim_mpack_parse, reovim_mpack_unpack,
};
use super::*;
use crate::value::expression::{ExpressionHost, evaluator::EvaluatorHost};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_value_host: ValueHost;
    static reovim_expression_host: ExpressionHost;
    static reovim_evaluator_host: EvaluatorHost;
    static eval_msgpack_type_lists: [*const List; 8];
    fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
}

/// `kMPInteger`, `kMPMap` and `kMPExt` of `MessagePackType`.
const MP_INTEGER: i32 = 2;
const MP_MAP: i32 = 6;
const MP_EXT: i32 = 7;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_json_sized_error(format: *const u8, length: i32, text: *const u8) {
    unsafe {
        crate::message::semsg_fmt(
            format,
            &[
                crate::message::FormatArg::Signed(i64::from(length)),
                crate::message::FormatArg::Str(text),
            ],
        );
    }
}
unsafe extern "C" fn reovim_json_conversion_error(
    floating: bool,
    length: i32,
    text: *const u8,
    consumed: usize,
    expected: usize,
) {
    unsafe {
        let fmt = if floating {
            c"E685: internal error: while converting number \"%.*s\" to float string2float consumed %zu bytes in place of %zu"
        } else {
            c"E685: internal error: while converting number \"%.*s\" to integer vim_str2nr consumed %i bytes in place of %zu"
        };
        crate::message::semsg_fmt(
            fmt.as_ptr().cast(),
            &[
                crate::message::FormatArg::Signed(i64::from(length)),
                crate::message::FormatArg::Str(text),
                if floating {
                    crate::message::FormatArg::Unsigned(consumed as u64)
                } else {
                    crate::message::FormatArg::Signed(i64::from(consumed as i32))
                },
                crate::message::FormatArg::Unsigned(expected as u64),
            ],
        );
    }
}

/// The two ported static callbacks, in this order, for the verify test.
#[repr(C)]
pub struct RetiredDecodeCallbacks {
    sized_error: unsafe extern "C" fn(*const u8, i32, *const u8),
    conversion_error: unsafe extern "C" fn(bool, i32, *const u8, usize, usize),
}
#[unsafe(no_mangle)]
pub static reovim_decode_native_callbacks: RetiredDecodeCallbacks = RetiredDecodeCallbacks {
    sized_error: reovim_json_sized_error,
    conversion_error: reovim_json_conversion_error,
};

// SAFETY: the table is immutable; it only names C/Rust objects and functions.
unsafe impl Sync for DecodeHost {}
#[unsafe(no_mangle)]
pub static reovim_decode_host: DecodeHost = DecodeHost {
    values: &raw const reovim_value_host,
    types: (&raw const eval_msgpack_type_lists).cast(),
    map_kind: MP_MAP,
    integer_kind: MP_INTEGER,
    expression: &raw const reovim_expression_host,
    realloc: xrealloc,
    sized_error: reovim_json_sized_error,
    evaluator: &raw const reovim_evaluator_host,
    extension_kind: MP_EXT,
    conversion_error: reovim_json_conversion_error,
};

/// # Safety
/// `decode_create_map_special_dict()` contract: `output` is writable.
#[unsafe(export_name = "decode_create_map_special_dict")]
pub unsafe extern "C" fn retired_decode_create_map_special_dict(
    output: *mut Value,
    length: isize,
) -> *mut List {
    unsafe { reovim_decode_map(&reovim_decode_host, output, length) }
}
/// # Safety
/// `decode_string()` contract: `text` is readable for `length` bytes.
#[unsafe(export_name = "decode_string")]
pub unsafe extern "C" fn retired_decode_string(
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    unsafe { reovim_decode_string(&reovim_decode_host, text, length, force_blob, allocated) }
}
/// # Safety
/// `json_decode_string()` contract: `buffer` is readable for `length` bytes.
#[unsafe(export_name = "json_decode_string")]
pub unsafe extern "C" fn retired_json_decode_string(
    buffer: *const u8,
    length: usize,
    result: *mut Value,
) -> i32 {
    unsafe { reovim_json_decode(&reovim_decode_host, buffer, length, result) }
}
/// # Safety
/// `typval_parser_error_free()` contract: `parser` is an active typval parser.
#[unsafe(export_name = "typval_parser_error_free")]
pub unsafe extern "C" fn retired_typval_parser_error_free(parser: *mut Parser) {
    unsafe { reovim_mpack_error_free(&reovim_decode_host, parser) }
}
/// # Safety
/// `mpack_parse_typval()` contract: cursor and size describe readable input.
#[unsafe(export_name = "mpack_parse_typval")]
pub unsafe extern "C" fn retired_mpack_parse_typval(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    unsafe { reovim_mpack_parse(&reovim_decode_host, parser, data, size) }
}
/// # Safety
/// `unpack_typval()` contract: cursor and size describe readable input.
#[unsafe(export_name = "unpack_typval")]
pub unsafe extern "C" fn retired_unpack_typval(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    unsafe { reovim_mpack_unpack(&reovim_decode_host, data, size, result) }
}
