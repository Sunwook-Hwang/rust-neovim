//! Host-parameter entry adapters kept for Rust callers (decoration, plines). They are no longer
//! C symbols: marktree.c, their only C caller, is retired under `REOVIM_RUST_CORE` and the C names
//! are exported by `retired.rs`.
use super::iterator::*;
use super::*;
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_get_altpos(
    b: *mut Tree,
    mark: Key,
    itr: *mut Iter,
    host: *const TreeHost,
) -> Pos {
    unsafe { marktree_get_altpos(b, mark, itr, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_step_overlap(
    b: *mut Tree,
    itr: *mut Iter,
    pair: *mut Pair,
    host: *const TreeHost,
) -> bool {
    unsafe { marktree_itr_step_overlap(b, itr, pair, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_get_overlap(
    b: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get_overlap(b, row, col, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_current(itr: *mut Iter) -> Key {
    unsafe { marktree_itr_current(itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_next_filter(
    b: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_next_filter(b, itr, stop_row, stop_col, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_step_out_filter(
    b: *mut Tree,
    itr: *mut Iter,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_step_out_filter(b, itr, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_get_filter(
    b: *mut Tree,
    row: i32,
    col: i32,
    stop_row: i32,
    stop_col: i32,
    meta_filter: *const u32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get_filter(b, row, col, stop_row, stop_col, meta_filter, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_next(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_next(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
pub unsafe extern "C" fn reovim_mt_marktree_itr_get(
    b: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get(b, row, col, itr) }
}
