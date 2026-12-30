//! Retired `msgpack_rpc/unpacker.c` host constants and key-error formatter.
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_cl_get_redraw_handler as ui_client_get_redraw_handler;

// `ErrorType` and `EXT_OBJECT_TYPE_*` values of api/private/defs.h.
pub(super) const K_ERROR_TYPE_EXCEPTION: i32 = 0;
pub(super) const K_ERROR_TYPE_VALIDATION: i32 = 1;
/// `EXT_OBJECT_TYPE_SHIFT` = `kObjectTypeBuffer`.
pub(super) const EXT_OBJECT_TYPE_SHIFT: i32 = 8;
/// `EXT_OBJECT_TYPE_MAX` = `kObjectTypeTabpage - EXT_OBJECT_TYPE_SHIFT`.
pub(super) const EXT_OBJECT_TYPE_MAX: i32 = 10 - EXT_OBJECT_TYPE_SHIFT;
