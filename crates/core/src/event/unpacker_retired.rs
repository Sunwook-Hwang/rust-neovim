//! Retired `msgpack_rpc/unpacker.c` host constants and key-error formatter.
use super::unpacker::{Parser, UiHandler, Walk};
use crate::script::api_object::ApiError as Error;
use crate::startup::globals_retired;
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_is_grid_line_handler as is_grid_line_handler,
    reovim_upcall_l6u_is_redraw_handler as is_redraw_handler,
};
use core::mem::transmute;

#[inline]
pub(super) fn grid_line_buf_size() -> usize {
    reovim_base::editor_globals::grid_line_buf_size()
}

#[inline]
pub(super) unsafe fn grid_line_buf_char() -> *mut u32 {
    // SAFETY: `grid_line_buf_char` is a process-global `*mut u32` maintained on the main thread.
    unsafe {
        *globals_retired::grid_line_buf_char
            .get()
            .cast_const()
            .cast::<*mut u32>()
    }
}

#[inline]
pub(super) unsafe fn grid_line_buf_attr() -> *mut i32 {
    // SAFETY: `grid_line_buf_attr` is a process-global `*mut i32` maintained on the main thread.
    unsafe {
        *globals_retired::grid_line_buf_attr
            .get()
            .cast_const()
            .cast::<*mut i32>()
    }
}

#[inline]
pub(super) unsafe fn ui_client_get_redraw_handler(
    name: *const u8,
    size: usize,
    error: *mut Error,
) -> UiHandler {
    // SAFETY: Link-time L6 ui_client downcall returning UiClientHandler with identical layout to UiHandler.
    let handler =
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_cl_get_redraw_handler(name, size, error) };
    // SAFETY: UiClientHandler and UiHandler are both #[repr(C)] with identical fields.
    unsafe { transmute::<crate::value::abi_types::UiClientHandler, UiHandler>(handler) }
}

pub(super) unsafe fn mpack_tokbuf_init(reader: *mut super::unpacker::Reader) {
    // SAFETY: `Reader` is layout-compatible with `mpack::TokBuf`.
    unsafe { crate::mpack::tokbuf_init(reader.cast()) }
}

pub(super) unsafe fn mpack_read(
    reader: *mut super::unpacker::Reader,
    data: *mut *const u8,
    size: *mut usize,
    token: *mut super::unpacker::Token,
) -> i32 {
    // SAFETY: `Reader` and `Token` are layout-compatible with `crate::mpack` types; caller upholds pointer validity.
    unsafe { crate::mpack::read(reader.cast(), data, size, token.cast()) }
}

pub(super) unsafe fn mpack_rtoken(
    data: *mut *const u8,
    size: *mut usize,
    token: *mut super::unpacker::Token,
) -> i32 {
    // SAFETY: `Token` is layout-compatible with `crate::mpack::Token`; caller upholds pointer validity.
    unsafe { crate::mpack::rtoken(data, size, token.cast()) }
}

pub(super) unsafe fn parser_init(parser: *mut Parser, capacity: u32) {
    // SAFETY: `Parser` is layout-compatible with `crate::mpack::Parser`.
    unsafe { crate::mpack::parser_init(parser.cast(), capacity) }
}

pub(super) unsafe fn parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
    enter: Walk,
    exit: Walk,
) -> i32 {
    // SAFETY: `Parser` and `Walk` match `crate::mpack`'s ABI layout.
    unsafe {
        crate::mpack::parse(
            parser.cast(),
            data,
            size,
            transmute::<Walk, crate::mpack::Walk>(enter),
            transmute::<Walk, crate::mpack::Walk>(exit),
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

/// Typed keydict validation error kind (eliminates raw `0..5` magic integers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyTypeError {
    NotBoolean,
    NotInteger,
    NotBinary,
    NonArray,
    NonBinaryArrayItem,
}

impl KeyTypeError {
    const fn suffix(self) -> &'static [u8] {
        match self {
            Self::NotBoolean => b" key value which is not a boolean",
            Self::NotInteger => b" key value which is not an integer",
            Self::NotBinary => b" key value which is not a binary",
            Self::NonArray => b" key with non-array value",
            Self::NonBinaryArrayItem => b" array with non-binary value",
        }
    }
}

/// Pure Safe Rust formatter for unpacker key-type validation errors.
pub(super) fn format_key_error(kind: KeyTypeError, key_bytes: &[u8]) -> Vec<u8> {
    let suffix = kind.suffix();
    let mut out = Vec::with_capacity(4 + key_bytes.len() + suffix.len());
    out.extend_from_slice(b"has ");
    out.extend_from_slice(key_bytes);
    out.extend_from_slice(suffix);
    out
}

/// Allocates a caller-owned NUL-terminated keydict validation error string via `arena_push_bytes(NULL, ...)`.
///
/// # Safety
/// `key[..size]` is readable (or `key` is null / `size == 0`).
pub(super) unsafe fn key_error(kind: KeyTypeError, key: *const u8, size: usize) -> *mut u8 {
    let key_bytes = if key.is_null() || size == 0 {
        &b""[..]
    } else {
        // SAFETY: Caller guarantees `key[..size]` is readable.
        unsafe { core::slice::from_raw_parts(key, size) }
    };
    let out = format_key_error(kind, key_bytes);
    // SAFETY: Passing null arena allocates a NUL-terminated xmalloc buffer owned by caller.
    unsafe { crate::format::output::arena_push_bytes(core::ptr::null_mut(), &out).data }
}

#[cfg(test)]
mod tests {
    use super::{KeyTypeError, format_key_error};

    #[test]
    fn format_key_error_formats_all_kinds() {
        assert_eq!(
            format_key_error(KeyTypeError::NotBoolean, b"flag"),
            b"has flag key value which is not a boolean"
        );
        assert_eq!(
            format_key_error(KeyTypeError::NotInteger, b"line"),
            b"has line key value which is not an integer"
        );
        assert_eq!(
            format_key_error(KeyTypeError::NotBinary, b"name"),
            b"has name key value which is not a binary"
        );
        assert_eq!(
            format_key_error(KeyTypeError::NonArray, b"items"),
            b"has items key with non-array value"
        );
        assert_eq!(
            format_key_error(KeyTypeError::NonBinaryArrayItem, b"lines"),
            b"has lines array with non-binary value"
        );
        assert_eq!(
            format_key_error(KeyTypeError::NotBoolean, b""),
            b"has  key value which is not a boolean"
        );
    }
}
