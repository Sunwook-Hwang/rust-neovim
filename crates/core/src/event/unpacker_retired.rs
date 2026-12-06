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
pub(super) unsafe fn grid_line_buf_size() -> usize {
    // SAFETY: `grid_line_buf_size` is a process-global `usize` maintained on the main thread.
    unsafe {
        *globals_retired::grid_line_buf_size
            .get()
            .cast_const()
            .cast::<usize>()
    }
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

/// Pure Safe Rust formatter for unpacker key-type validation errors.
pub(super) fn format_key_error(kind: i32, key_bytes: &[u8]) -> Vec<u8> {
    assert!((0..5).contains(&kind));
    let suffix: &[u8] = match kind {
        0 => b" key value which is not a boolean",
        1 => b" key value which is not an integer",
        2 => b" key value which is not a binary",
        3 => b" key with non-array value",
        _ => b" array with non-binary value",
    };
    let mut out = Vec::with_capacity(4 + key_bytes.len() + suffix.len());
    out.extend_from_slice(b"has ");
    out.extend_from_slice(key_bytes);
    out.extend_from_slice(suffix);
    out
}

/// `static char *reovim_unpacker_key_error(int kind, const char *key, size_t size)`:
/// `arena_printf(NULL, formats[kind], (int)size, key).data` (an xmalloc'd string).
///
/// # Safety
/// `key[..size]` is readable; `kind` is in `0..5`.
pub unsafe extern "C" fn reovim_unpacker_key_error(
    kind: i32,
    key: *const u8,
    size: usize,
) -> *mut u8 {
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
    use super::format_key_error;

    #[test]
    fn format_key_error_formats_all_kinds() {
        assert_eq!(
            format_key_error(0, b"flag"),
            b"has flag key value which is not a boolean"
        );
        assert_eq!(
            format_key_error(1, b"line"),
            b"has line key value which is not an integer"
        );
        assert_eq!(
            format_key_error(2, b"name"),
            b"has name key value which is not a binary"
        );
        assert_eq!(
            format_key_error(3, b"items"),
            b"has items key with non-array value"
        );
        assert_eq!(
            format_key_error(4, b"lines"),
            b"has lines array with non-binary value"
        );
        assert_eq!(
            format_key_error(0, b""),
            b"has  key value which is not a boolean"
        );
    }
}
