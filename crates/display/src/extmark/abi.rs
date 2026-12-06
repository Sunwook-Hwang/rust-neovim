//! Native ABI entry adapters; internal controllers call Rust directly.
pub use super::{
    extmark_adjust as reovim_em_extmark_adjust, extmark_apply_undo as reovim_em_extmark_apply_undo,
    extmark_clear as reovim_em_extmark_clear, extmark_del as reovim_em_extmark_del,
    extmark_del_id as reovim_em_extmark_del_id, extmark_free_all as reovim_em_extmark_free_all,
    extmark_from_id as reovim_em_extmark_from_id,
    extmark_move_region as reovim_em_extmark_move_region, extmark_set as reovim_em_extmark_set,
    extmark_setraw as reovim_em_extmark_setraw, extmark_splice as reovim_em_extmark_splice,
    extmark_splice_cols as reovim_em_extmark_splice_cols,
    extmark_splice_delete as reovim_em_extmark_splice_delete,
    extmark_splice_impl as reovim_em_extmark_splice_impl,
    native::extmark_get as reovim_em_extmark_get, push_mark as reovim_em_push_mark,
};
