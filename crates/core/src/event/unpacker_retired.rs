//! Retired `msgpack_rpc/unpacker.c` host constants and key-error formatter.
use super::unpacker::{Parser, UiHandler};
pub(super) use crate::mpack::parse;
use crate::script::api_object::ApiError as Error;
pub(super) use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_is_grid_line_handler as is_grid_line_handler,
    reovim_upcall_l6u_is_redraw_handler as is_redraw_handler,
};

#[inline]
pub(super) fn ui_client_get_redraw_handler(name: &[u8], error: Option<&mut Error>) -> UiHandler {
    let err_ptr = error.map_or(core::ptr::null_mut(), |e| e as *mut Error);
    // SAFETY: Link-time L6 ui_client downcall returning canonical `UiClientHandler`.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_cl_get_redraw_handler(
            name.as_ptr(),
            name.len(),
            err_ptr,
        )
    }
}

pub(super) fn parser_init(parser: &mut Parser, capacity: u32) {
    // SAFETY: `parser` is an exclusively borrowed canonical `mpack::Parser` with storage for
    // `MPACK_MAX_OBJECT_DEPTH + 1` nodes.
    unsafe { crate::mpack::parser_init(parser, capacity) }
}

// `ErrorType` and `EXT_OBJECT_TYPE_*` values of api/private/defs.h.
pub(super) const K_ERROR_TYPE_NONE: i32 = -1;
pub(super) const K_ERROR_TYPE_EXCEPTION: i32 = 0;
pub(super) const K_ERROR_TYPE_VALIDATION: i32 = 1;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
pub(super) const EXT_OBJECT_TYPE_SHIFT: i32 = 8;
/// `EXT_OBJECT_TYPE_MAX` = `kObjectTypeTabpage - EXT_OBJECT_TYPE_SHIFT`.
pub(super) const EXT_OBJECT_TYPE_MAX: i32 = 10 - EXT_OBJECT_TYPE_SHIFT;
