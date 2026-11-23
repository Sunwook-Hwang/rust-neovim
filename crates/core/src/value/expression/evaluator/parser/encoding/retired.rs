//! Retired `eval/encode.c` (REOVIM_RUST_CORE): its exported entry points (including the
//! `encode_vim_to_{echo,msgpack}` bridges `reovim_encode_entry.c.h` generated), the
//! `encode_{bool,special}_var_names` tables, the `reovim_codec_host` table, the
//! `did_echo_string_emsg` flag and the `static` callbacks the table named now live here.
//! Every scalar host field is the value of the original C initializer and every pointer
//! names the same object or function (checked by
//! `tests/evalrpc_retired_decode_encode_verify.py`).
#![allow(non_upper_case_globals)]
use super::*;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_evaluator_host: EvaluatorHost;
    static eval_msgpack_type_lists: [*const List; 8];
    static mut IObuff: [u8; IOSIZE];
}

/// `IOSIZE` (`1024 + 1`).
const IOSIZE: usize = 1025;
/// `kMPString` of `MessagePackType`.
const MP_STRING: usize = 4;

/// `const char *const` name tables indexed by `BoolVarValue` / `SpecialVarValue`.
#[repr(transparent)]
pub struct VarNames<const N: usize>([*const u8; N]);
// SAFETY: the tables only hold pointers to immutable string literals.
unsafe impl<const N: usize> Sync for VarNames<N> {}
/// `[kBoolVarFalse] = "v:false", [kBoolVarTrue] = "v:true"`.
#[unsafe(no_mangle)]
pub static encode_bool_var_names: VarNames<2> =
    VarNames([c"v:false".as_ptr().cast(), c"v:true".as_ptr().cast()]);
/// `[kSpecialVarNull] = "v:null"`.
#[unsafe(no_mangle)]
pub static encode_special_var_names: VarNames<1> = VarNames([c"v:null".as_ptr().cast()]);

/// `static bool did_echo_string_emsg` of encode.c, reached through `reovim_codec_host`.
static mut did_echo_string_emsg: bool = false;

/// `encode_vim_to_<name>()` as `reovim_encode_entry.c.h` generated it.
unsafe fn walk(
    format: i32,
    specials: bool,
    output: *mut c_void,
    tv: *mut Value,
    name: *const u8,
) -> i32 {
    let host = WalkHost {
        evaluator: &raw const reovim_evaluator_host,
        specials,
        types: (&raw const eval_msgpack_type_lists).cast(),
        format,
    };
    unsafe { reovim_encode_walk(&host, output, tv, name) }
}

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_codec_msgpack_string() -> *const List {
    unsafe { eval_msgpack_type_lists[MP_STRING] }
}
unsafe extern "C" fn reovim_codec_json_error(kind: i32, length: i32, text: *const u8) {
    unsafe {
        let fmt = if kind == 0 {
            c"E474: String \"%.*s\" contains byte that does not start any UTF-8 character"
        } else {
            c"E474: UTF-8 string contains code point which belongs to a surrogate pair: %.*s"
        };
        crate::message::semsg_fmt(
            fmt.as_ptr().cast(),
            &[
                crate::message::FormatArg::Signed(i64::from(length)),
                crate::message::FormatArg::Str(text),
            ],
        );
    }
}
/// Leading `size`, `capacity`, `items` of `kvec_withinit_t(MPConvStackVal, 8)`.
#[repr(C)]
struct ConversionStack {
    size: usize,
    capacity: usize,
    items: *const ConversionValue,
}
unsafe extern "C" fn reovim_codec_stack(
    stack: *const c_void,
    size: *mut usize,
) -> *const ConversionValue {
    unsafe {
        let stack = stack.cast::<ConversionStack>();
        *size = (*stack).size;
        (*stack).items
    }
}
unsafe extern "C" fn reovim_codec_path(kind: i32, index: i32, key: *const u8) -> *const u8 {
    use crate::message::{FormatArg, format_to_buf};
    unsafe {
        let buffer = (&raw mut IObuff).cast::<u8>();
        match kind {
            0 => format_to_buf(
                buffer,
                IOSIZE,
                c"key %s".as_ptr().cast(),
                &[FormatArg::Str(key)],
            ),
            1 => format_to_buf(
                buffer,
                IOSIZE,
                c"index %i".as_ptr().cast(),
                &[FormatArg::Signed(i64::from(index))],
            ),
            2 => format_to_buf(
                buffer,
                IOSIZE,
                c"key %s at index %i from special map".as_ptr().cast(),
                &[FormatArg::Str(key), FormatArg::Signed(i64::from(index))],
            ),
            _ => format_to_buf(
                buffer,
                IOSIZE,
                c"argument %i".as_ptr().cast(),
                &[FormatArg::Signed(i64::from(index))],
            ),
        };
        buffer
    }
}
/// The ported static callbacks, in this order, for the verify test.
#[repr(C)]
pub struct RetiredCodecCallbacks {
    msgpack_string: unsafe extern "C" fn() -> *const List,
    json_error: unsafe extern "C" fn(i32, i32, *const u8),
    stack: unsafe extern "C" fn(*const c_void, *mut usize) -> *const ConversionValue,
    path: unsafe extern "C" fn(i32, i32, *const u8) -> *const u8,
    echo_error: *mut bool,
}
// SAFETY: immutable table of function pointers and one flag address.
unsafe impl Sync for RetiredCodecCallbacks {}
#[unsafe(no_mangle)]
pub static reovim_codec_native_callbacks: RetiredCodecCallbacks = RetiredCodecCallbacks {
    msgpack_string: reovim_codec_msgpack_string,
    json_error: reovim_codec_json_error,
    stack: reovim_codec_stack,
    path: reovim_codec_path,
    echo_error: &raw mut did_echo_string_emsg,
};

// SAFETY: the table is immutable; it only names C/Rust objects and functions.
unsafe impl Sync for CodecHost {}
#[unsafe(no_mangle)]
pub static reovim_codec_host: CodecHost = CodecHost {
    echo_error: &raw mut did_echo_string_emsg,
    msgpack_string: reovim_codec_msgpack_string,
    json_error: reovim_codec_json_error,
    stack: reovim_codec_stack,
    path: reovim_codec_path,
    types: (&raw const eval_msgpack_type_lists).cast(),
};

fn evaluator() -> *const EvaluatorHost {
    &raw const reovim_evaluator_host
}

/// # Safety
/// `encode_blob_write()` contract: `data` is a live blob, `buffer` readable for `length`.
#[unsafe(export_name = "encode_blob_write")]
pub unsafe extern "C" fn retired_encode_blob_write(
    data: *mut c_void,
    buffer: *const u8,
    length: usize,
) -> i32 {
    unsafe { reovim_encode_blob_write(evaluator(), data, buffer, length) }
}
/// # Safety
/// `encode_list_write()` contract: `data` is a live list, `buffer` readable for `length`.
#[unsafe(export_name = "encode_list_write")]
pub unsafe extern "C" fn retired_encode_list_write(
    data: *mut c_void,
    buffer: *const u8,
    length: usize,
) {
    unsafe { reovim_encode_list_write(evaluator(), data, buffer, length) }
}
/// # Safety
/// `encode_vim_list_to_buf()` contract.
#[unsafe(export_name = "encode_vim_list_to_buf")]
pub unsafe extern "C" fn retired_encode_vim_list_to_buf(
    list: *const List,
    length: *mut usize,
    buffer: *mut *mut u8,
) -> bool {
    unsafe { reovim_encode_vim_list_to_buf(evaluator(), list, length, buffer) }
}
/// # Safety
/// `encode_read_from_list()` contract.
#[unsafe(export_name = "encode_read_from_list")]
pub unsafe extern "C" fn retired_encode_read_from_list(
    state: *mut ListReader,
    buffer: *mut u8,
    capacity: usize,
    read: *mut usize,
) -> i32 {
    unsafe { reovim_encode_read_from_list(evaluator(), state, buffer, capacity, read) }
}
/// # Safety
/// `encode_check_json_key()` contract: `tv` is a live value.
#[unsafe(export_name = "encode_check_json_key")]
pub unsafe extern "C" fn retired_encode_check_json_key(tv: *const Value) -> bool {
    unsafe { reovim_encode_check_json_key(evaluator(), tv) }
}
/// # Safety
/// `encode_tv2string()` contract.
#[unsafe(export_name = "encode_tv2string")]
pub unsafe extern "C" fn retired_encode_tv2string(tv: *mut Value, length: *mut usize) -> *mut u8 {
    unsafe { reovim_encode_tv2string(evaluator(), tv, length) }
}
/// # Safety
/// `encode_tv2echo()` contract.
#[unsafe(export_name = "encode_tv2echo")]
pub unsafe extern "C" fn retired_encode_tv2echo(tv: *mut Value, length: *mut usize) -> *mut u8 {
    unsafe { reovim_encode_tv2echo(evaluator(), tv, length) }
}
/// # Safety
/// `encode_tv2json()` contract.
#[unsafe(export_name = "encode_tv2json")]
pub unsafe extern "C" fn retired_encode_tv2json(tv: *mut Value, length: *mut usize) -> *mut u8 {
    unsafe { reovim_encode_tv2json(evaluator(), tv, length) }
}
/// # Safety
/// `encode_init_lrstate()` contract: `list` is a live list.
#[unsafe(export_name = "encode_init_lrstate")]
pub unsafe extern "C" fn retired_encode_init_lrstate(list: *const List) -> ListReader {
    unsafe { reovim_encode_init_lrstate(evaluator(), list) }
}
/// # Safety
/// `encode_vim_to_echo()` contract: `array` is a live growable array.
#[unsafe(export_name = "encode_vim_to_echo")]
pub unsafe extern "C" fn retired_encode_vim_to_echo(
    array: *mut GArray,
    tv: *mut Value,
    name: *const u8,
) -> i32 {
    unsafe { walk(1, false, array.cast(), tv, name) }
}
/// # Safety
/// `encode_vim_to_msgpack()` contract: `packer` is a live packer buffer.
#[unsafe(export_name = "encode_vim_to_msgpack")]
pub unsafe extern "C" fn retired_encode_vim_to_msgpack(
    packer: *mut PackerBuffer,
    tv: *mut Value,
    name: *const u8,
) -> i32 {
    unsafe { walk(3, true, packer.cast(), tv, name) }
}
