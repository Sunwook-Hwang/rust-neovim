//! `extmark.c` is not compiled under REOVIM_RUST_CORE: its C entry points and the
//! `reovim_extmark_host` table live here and call the Rust controllers directly.
//!
//! Non-pointer Host values are the C expressions of the retired initializer, written as
//! numbers with the expression in a comment; `tests/deco_retired_extmark_provider_verify.py`
//! checks every field against the C headers.
pub use super::{
    extmark_adjust, extmark_apply_undo, extmark_clear, extmark_del_id, extmark_free_all,
    extmark_from_id, extmark_move_region, extmark_set, extmark_splice, extmark_splice_cols,
    extmark_splice_delete, extmark_splice_impl,
};
