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
pub(super) fn grid_line_buf_char() -> *mut u32 {
    // SAFETY: `grid_line_buf_char` is a process-global `*mut u32` maintained on the main thread.
    unsafe {
        *globals_retired::grid_line_buf_char
            .get()
            .cast_const()
            .cast::<*mut u32>()
    }
}

#[inline]
pub(super) fn grid_line_buf_attr() -> *mut i32 {
    // SAFETY: `grid_line_buf_attr` is a process-global `*mut i32` maintained on the main thread.
    unsafe {
        *globals_retired::grid_line_buf_attr
            .get()
            .cast_const()
            .cast::<*mut i32>()
    }
}

#[inline]
pub(super) fn ui_client_get_redraw_handler(name: &[u8], error: Option<&mut Error>) -> UiHandler {
    let err_ptr = error.map_or(core::ptr::null_mut(), |e| e as *mut Error);
    // SAFETY: Link-time L6 ui_client downcall returning UiClientHandler with identical #[repr(C)] layout to UiHandler.
    unsafe {
        let handler = crate::upcalls_l6_ui::reovim_upcall_l6u_cl_get_redraw_handler(
            name.as_ptr(),
            name.len(),
            err_ptr,
        );
        transmute::<crate::value::abi_types::UiClientHandler, UiHandler>(handler)
    }
}

pub(super) fn parser_init(parser: &mut Parser, capacity: u32) {
    // SAFETY: `Parser` is layout-compatible with `crate::mpack::Parser`.
    unsafe { crate::mpack::parser_init((parser as *mut Parser).cast(), capacity) }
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
