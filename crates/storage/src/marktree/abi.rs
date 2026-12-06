//! Host-parameter entry adapters kept for Rust callers (decoration, plines). They are no longer
//! C symbols: marktree.c, their only C caller, is retired under `REOVIM_RUST_CORE` and the C names
//! are exported by `retired.rs`.
pub use super::iterator::{
    marktree_get_altpos as reovim_mt_marktree_get_altpos,
    marktree_itr_current as reovim_mt_marktree_itr_current,
    marktree_itr_get as reovim_mt_marktree_itr_get,
    marktree_itr_get_filter as reovim_mt_marktree_itr_get_filter,
    marktree_itr_get_overlap as reovim_mt_marktree_itr_get_overlap,
    marktree_itr_next as reovim_mt_marktree_itr_next,
    marktree_itr_next_filter as reovim_mt_marktree_itr_next_filter,
    marktree_itr_step_out_filter as reovim_mt_marktree_itr_step_out_filter,
    marktree_itr_step_overlap as reovim_mt_marktree_itr_step_overlap,
};
