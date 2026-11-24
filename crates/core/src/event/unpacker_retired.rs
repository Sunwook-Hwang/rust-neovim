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
use crate::allocation::Arena;
use crate::decoration::{ApiError as Error, ApiObject as Object, ApiString as String};
use crate::grid::controller::Host as GridHost;
use crate::startup::globals_retired;
use crate::value::decode::msgpack::{Node as DecodeNode, Parser as DecodeParser};
use core::ffi::c_void;
use core::mem::transmute;

pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::ui_client::retired::{handle_ui_client_redraw, ui_client_event_grid_line};

#[inline]
pub(super) unsafe fn grid_line_buf_size() -> usize {
    unsafe { *(&raw const globals_retired::grid_line_buf_size).cast::<usize>() }
}

#[inline]
pub(super) unsafe fn grid_line_buf_char() -> *mut u32 {
    unsafe { *(&raw const globals_retired::grid_line_buf_char).cast::<*mut u32>() }
}

#[inline]
pub(super) unsafe fn grid_line_buf_attr() -> *mut i32 {
    unsafe { *(&raw const globals_retired::grid_line_buf_attr).cast::<*mut i32>() }
}

#[inline]
pub(super) unsafe fn ui_client_get_redraw_handler(
    name: *const u8,
    size: usize,
    error: *mut Error,
) -> UiHandler {
    let handler =
        unsafe { crate::ui_client::retired::ui_client_get_redraw_handler(name, size, error) };
    unsafe { transmute::<crate::ui_client::Handler, UiHandler>(handler) }
}

unsafe extern "C" {
    pub(super) static reovim_grid_host: GridHost;
    pub(super) fn mpack_tokbuf_init(reader: *mut Reader);
    pub(super) fn mpack_read(
        reader: *mut Reader,
        data: *mut *const u8,
        size: *mut usize,
        token: *mut Token,
    ) -> i32;
    pub(super) fn mpack_rtoken(data: *mut *const u8, size: *mut usize, token: *mut Token) -> i32;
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
}

pub(super) unsafe fn parser_init(parser: *mut Parser, capacity: u32) {
    unsafe { mpack_parser_init(parser.cast(), capacity) }
}

pub(super) unsafe fn parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
    enter: Walk,
    exit: Walk,
) -> i32 {
    unsafe {
        mpack_parse(
            parser.cast(),
            data,
            size,
            transmute::<Walk, unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode)>(enter),
            transmute::<Walk, unsafe extern "C" fn(*mut DecodeParser, *mut DecodeNode)>(exit),
        )
    }
}

// `ErrorType` and `EXT_OBJECT_TYPE_*` values of api/private/defs.h.
pub(super) const K_ERROR_TYPE_NONE: i32 = -1;
pub(super) const K_ERROR_TYPE_EXCEPTION: i32 = 0;
pub(super) const K_ERROR_TYPE_VALIDATION: i32 = 1;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
pub(super) const EXT_OBJECT_TYPE_SHIFT: i32 = 8;
/// `EXT_OBJECT_TYPE_MAX` = `kObjectTypeTabpage - EXT_OBJECT_TYPE_SHIFT`.
pub(super) const EXT_OBJECT_TYPE_MAX: i32 = 10 - EXT_OBJECT_TYPE_SHIFT;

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
    grid: &raw const reovim_grid_host,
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
