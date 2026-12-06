//! `extmark.c` is not compiled under REOVIM_RUST_CORE: its C entry points and the
//! `reovim_extmark_host` table live here and call the Rust controllers directly.
//!
//! Non-pointer Host values are the C expressions of the retired initializer, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
use super::*;

pub use super::{
    extmark_adjust, extmark_apply_undo, extmark_clear, extmark_del, extmark_del_id,
    extmark_free_all, extmark_from_id, extmark_move_region, extmark_set, extmark_splice,
    extmark_splice_cols, extmark_splice_delete, extmark_splice_impl,
};

/// # Safety
/// Same contract as the retired `extmark.c` entry point.
pub unsafe extern "C" fn extmark_get(
    buf: *mut c_void,
    ns_id: u32,
    l_row: i32,
    l_col: i32,
    u_row: i32,
    u_col: i32,
    amount: i64,
    type_filter: i32,
    overlap: bool,
) -> NativeVec<Pair> {
    // SAFETY: Caller passes a valid buffer pointer and extmark query bounds.
    unsafe {
        super::extmark_get(
            buf,
            ns_id,
            l_row,
            l_col,
            u_row,
            u_col,
            amount,
            type_filter,
            overlap,
            false,
        )
    }
}
