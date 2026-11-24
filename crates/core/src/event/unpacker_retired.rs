//! Retired `msgpack_rpc/unpacker.c` (REOVIM_RUST_CORE): its exported C entry points, the
//! `reovim_unpacker_host` table and the `static` key-error callback that table named now
//! live here. Every entry point calls the Rust unpacker kernel with the table directly;
//! every scalar of the table is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/evalrpc_retired_msgpack_verify.py`).
use super::unpacker::{
    Bytes, Hash, Host, Parser, Reader, Token, UiHandler, Unpacker, Walk, reovim_unpack,
    reovim_unpack_array, reovim_unpack_integer, reovim_unpack_keydict, reovim_unpack_skip,
    reovim_unpack_string, reovim_unpack_uint_or_sint, reovim_unpacker_advance,
    reovim_unpacker_init, reovim_unpacker_parse_header, reovim_unpacker_parse_redraw,
    reovim_unpacker_push_additional_data, reovim_unpacker_teardown,
};
use crate::allocation::{AllocationHost, Arena};
use crate::decoration::{
    ApiArray as Array, ApiError as Error, ApiObject as Object, ApiString as String,
};
use crate::grid::controller::Host as GridHost;
use crate::value::decode::msgpack::{Node as DecodeNode, Parser as DecodeParser};
use core::ffi::c_void;
use core::mem::transmute;

unsafe extern "C" {
    static reovim_allocation_host: AllocationHost;
    static reovim_grid_host: GridHost;
    static grid_line_buf_size: usize;
    static mut grid_line_buf_char: *mut u32;
    static mut grid_line_buf_attr: *mut i32;

    fn mpack_tokbuf_init(reader: *mut Reader);
    fn mpack_read(
        reader: *mut Reader,
        data: *mut *const u8,
        size: *mut usize,
        token: *mut Token,
    ) -> i32;
    fn mpack_rtoken(data: *mut *const u8, size: *mut usize, token: *mut Token) -> i32;
    // Declared exactly as `value::decode::msgpack` does; the table field uses this
    // module's identical `mpack_parser_t` mirror (transmuted below).
    fn mpack_parser_init(parser: *mut DecodeParser, capacity: u32);
    fn mpack_parse(
        parser: *mut DecodeParser,
        data: *mut *const u8,
        size: *mut usize,
        enter: unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode),
        exit: unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode),
    ) -> i32;
    fn ui_client_get_redraw_handler(name: *const u8, size: usize, error: *mut Error) -> UiHandler;
    fn handle_ui_client_redraw(
        channel: u64,
        args: Array,
        arena: *mut Arena,
        error: *mut Error,
    ) -> Object;
    fn ui_client_event_grid_line(args: Array);
}

// `ErrorType` and `EXT_OBJECT_TYPE_*` values of api/private/defs.h.
const K_ERROR_TYPE_NONE: i32 = -1;
const K_ERROR_TYPE_EXCEPTION: i32 = 0;
const K_ERROR_TYPE_VALIDATION: i32 = 1;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
const EXT_OBJECT_TYPE_SHIFT: i32 = 8;
/// `EXT_OBJECT_TYPE_MAX` = `kObjectTypeTabpage - EXT_OBJECT_TYPE_SHIFT`.
const EXT_OBJECT_TYPE_MAX: i32 = 10 - EXT_OBJECT_TYPE_SHIFT;

/// `static char *reovim_unpacker_key_error(int kind, const char *key, size_t size)`:
/// `arena_printf(NULL, formats[kind], (int)size, key).data` (an xmalloc'd string).
///
/// # Safety
/// `key[..size]` is readable; `kind` is in `0..5`.
#[unsafe(export_name = "reovim_unpacker_key_error")]
pub unsafe extern "C" fn reovim_unpacker_key_error(
    kind: i32,
    key: *const u8,
    size: usize,
) -> *mut u8 {
    assert!((0..5).contains(&kind));
    let key_bytes = if key.is_null() || size == 0 {
        &b""[..]
    } else {
        unsafe { core::slice::from_raw_parts(key, size) }
    };
    let suffix = match kind {
        0 => b" key value which is not a boolean".as_slice(),
        1 => b" key value which is not an integer".as_slice(),
        2 => b" key value which is not a binary".as_slice(),
        3 => b" key with non-array value".as_slice(),
        _ => b" array with non-binary value".as_slice(),
    };
    let mut out = Vec::with_capacity(4 + key_bytes.len() + suffix.len());
    out.extend_from_slice(b"has ");
    out.extend_from_slice(key_bytes);
    out.extend_from_slice(suffix);
    unsafe { crate::format::output::arena_push_bytes(core::ptr::null_mut(), &out).data }
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}

/// `reovim_unpacker_host` of the retired `unpacker.c`.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_unpacker_host: Host = Host {
    allocation: &raw const reovim_allocation_host,
    grid: &raw const reovim_grid_host,
    // SAFETY: both parser types mirror the same C `mpack_parser_t`/`mpack_node_t`.
    parser_init: unsafe {
        transmute::<
            unsafe extern "C" fn(*mut DecodeParser, u32),
            unsafe extern "C" fn(*mut Parser, u32),
        >(mpack_parser_init)
    },
    reader_init: mpack_tokbuf_init,
    read: mpack_read,
    token: mpack_rtoken,
    parse: unsafe {
        transmute::<
            unsafe extern "C" fn(
                *mut DecodeParser,
                *mut *const u8,
                *mut usize,
                unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode),
                unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode),
            ) -> i32,
            unsafe extern "C" fn(*mut Parser, *mut *const u8, *mut usize, Walk, Walk) -> i32,
        >(mpack_parse)
    },
    handler: crate::api::dispatch::reovim_api_dispatch_native,
    ui_handler: ui_client_get_redraw_handler,
    // SAFETY: the Rust callback the C table named, with the field's C ABI.
    error: unsafe {
        transmute::<
            unsafe extern "C-unwind" fn(*mut Error, i32, *const u8),
            unsafe extern "C" fn(*mut Error, i32, *const u8),
        >(crate::api::incoming::reovim_api_indirect_reovim_unpacker_error)
    },
    key_error: reovim_unpacker_key_error,
    redraw: handle_ui_client_redraw,
    grid_line: ui_client_event_grid_line,
    line_size: &raw const grid_line_buf_size,
    line_chars: &raw mut grid_line_buf_char,
    line_attrs: &raw mut grid_line_buf_attr,
    exception: K_ERROR_TYPE_EXCEPTION,
    validation: K_ERROR_TYPE_VALIDATION,
    error_none: K_ERROR_TYPE_NONE,
    ext_shift: EXT_OBJECT_TYPE_SHIFT,
    ext_max: EXT_OBJECT_TYPE_MAX,
};

fn host() -> *const Host {
    &raw const reovim_unpacker_host
}

/// # Safety
/// Same contract as the C `unpack`.
#[unsafe(export_name = "unpack")]
pub unsafe extern "C" fn unpack(
    data: *const u8,
    size: usize,
    arena: *mut Arena,
    error: *mut Error,
) -> Object {
    unsafe { reovim_unpack(data, size, arena, error, host()) }
}

/// # Safety
/// `p` points to writable `Unpacker` storage.
#[unsafe(export_name = "unpacker_init")]
pub unsafe extern "C" fn unpacker_init(p: *mut Unpacker) {
    unsafe { reovim_unpacker_init(p, host()) }
}

/// # Safety
/// `p` was initialized by `unpacker_init`.
#[unsafe(export_name = "unpacker_teardown")]
pub unsafe extern "C" fn unpacker_teardown(p: *mut Unpacker) {
    unsafe { reovim_unpacker_teardown(p, host()) }
}

/// # Safety
/// `p` was initialized by `unpacker_init`.
#[unsafe(export_name = "unpacker_parse_header")]
pub unsafe extern "C" fn unpacker_parse_header(p: *mut Unpacker) -> bool {
    unsafe { reovim_unpacker_parse_header(p, host()) }
}

/// # Safety
/// `p` was initialized by `unpacker_init`.
#[unsafe(export_name = "unpacker_advance")]
pub unsafe extern "C" fn unpacker_advance(p: *mut Unpacker) -> bool {
    unsafe { reovim_unpacker_advance(p, host()) }
}

/// # Safety
/// `p` was initialized by `unpacker_init`.
#[unsafe(export_name = "unpacker_parse_redraw")]
pub unsafe extern "C" fn unpacker_parse_redraw(p: *mut Unpacker) -> bool {
    unsafe { reovim_unpacker_parse_redraw(p, host()) }
}

/// # Safety
/// `*data[..*size]` is readable.
#[unsafe(export_name = "unpack_string")]
pub unsafe extern "C" fn unpack_string(data: *mut *const u8, size: *mut usize) -> String {
    unsafe { reovim_unpack_string(data, size, host()) }
}

/// # Safety
/// `*data[..*size]` is readable.
#[unsafe(export_name = "unpack_array")]
pub unsafe extern "C" fn unpack_array(data: *mut *const u8, size: *mut usize) -> isize {
    unsafe { reovim_unpack_array(data, size, host()) }
}

/// # Safety
/// `*data[..*size]` is readable, `result` is writable.
#[unsafe(export_name = "unpack_integer")]
pub unsafe extern "C" fn unpack_integer(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut i64,
) -> bool {
    unsafe { reovim_unpack_integer(data, size, result, host()) }
}

/// # Safety
/// `result` is writable.
#[unsafe(export_name = "unpack_uint_or_sint")]
pub unsafe extern "C" fn unpack_uint_or_sint(token: Token, result: *mut i64) -> bool {
    unsafe { reovim_unpack_uint_or_sint(token, result, host()) }
}

/// # Safety
/// `*data[..*size]` is readable.
#[unsafe(export_name = "unpack_skip")]
pub unsafe extern "C" fn unpack_skip(data: *mut *const u8, size: *mut usize) -> i32 {
    unsafe { reovim_unpack_skip(data, size, host()) }
}

/// # Safety
/// `ad` is a live `AdditionalDataBuilder`, `data[..size]` is readable.
#[unsafe(export_name = "push_additional_data")]
pub unsafe extern "C" fn push_additional_data(ad: *mut Bytes, data: *const u8, size: usize) {
    unsafe { reovim_unpacker_push_additional_data(ad, data, size, host()) }
}

/// # Safety
/// Same contract as the C `unpack_keydict`.
#[unsafe(export_name = "unpack_keydict")]
pub unsafe extern "C" fn unpack_keydict(
    value: *mut c_void,
    hash: Hash,
    ad: *mut Bytes,
    data: *mut *const u8,
    size: *mut usize,
    error: *mut *mut u8,
) -> bool {
    unsafe { reovim_unpack_keydict(value, hash, ad, data, size, error, host()) }
}
