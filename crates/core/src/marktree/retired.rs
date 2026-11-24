//! Rust definitions of what `src/nvim/marktree.c` still exported under `REOVIM_RUST_CORE`.
//!
//! The C file is retired from the Rust-core build: the `reovim_marktree_host` table (still read by
//! decoration.c and extmark.c) and the 41 non-static C entry points live here, each calling the
//! Rust implementation directly. The `meta_map` global is not carried over: no ON-build code
//! referenced it (the Rust tree uses `META_FLAGS`).
use super::*;
use super::{inspection::*, iterator::*, mutation::*};

pub struct SyncTreeWrap(pub TreeHost);
unsafe impl Sync for SyncTreeWrap {}

/// `{ .allocation=&reovim_allocation_host, .arrays=&reovim_array_host }`
#[unsafe(export_name = "reovim_marktree_host")]
pub static REOVIM_MARKTREE_HOST: SyncTreeWrap = SyncTreeWrap(TreeHost {
    allocation: &raw const reovim_allocation_host,
    arrays: &raw const reovim_array_host,
});

#[inline]
fn host() -> &'static TreeHost {
    &REOVIM_MARKTREE_HOST.0
}

/// # Safety
/// Arguments obey the C `marktree_put` contract.
#[unsafe(export_name = "marktree_put")]
pub unsafe extern "C" fn c_marktree_put(
    b: *mut Tree,
    key: Key,
    end_row: i32,
    end_col: i32,
    end_right: bool,
) {
    unsafe { marktree_put(b, key, end_row, end_col, end_right, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_intersect_pair` contract.
#[unsafe(export_name = "marktree_intersect_pair")]
pub unsafe extern "C" fn c_marktree_intersect_pair(
    b: *mut Tree,
    id: u64,
    itr: *mut Iter,
    end_itr: *mut Iter,
    delete: bool,
) {
    unsafe { marktree_intersect_pair(b, id, itr, end_itr, delete, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_put_key` contract.
#[unsafe(export_name = "marktree_put_key")]
pub unsafe extern "C" fn c_marktree_put_key(b: *mut Tree, k: Key) {
    unsafe { marktree_put_key(b, k, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_del_itr` contract.
#[unsafe(export_name = "marktree_del_itr")]
pub unsafe extern "C" fn c_marktree_del_itr(b: *mut Tree, itr: *mut Iter, rev: bool) -> u64 {
    unsafe { marktree_del_itr(b, itr, rev, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_revise_meta` contract.
#[unsafe(export_name = "marktree_revise_meta")]
pub unsafe extern "C" fn c_marktree_revise_meta(b: *mut Tree, itr: *mut Iter, old_key: Key) {
    unsafe { marktree_revise_meta(b, itr, old_key) }
}
/// # Safety
/// Arguments obey the C `intersect_mov_test` contract.
#[unsafe(export_name = "intersect_mov_test")]
pub unsafe extern "C" fn c_intersect_mov_test(
    x: *const u64,
    nx: usize,
    y: *const u64,
    ny: usize,
    win: *const u64,
    nwin: usize,
    wout: *mut u64,
    nwout: *mut usize,
    dout: *mut u64,
    ndout: *mut usize,
) -> bool {
    unsafe { intersect_mov_test(x, nx, y, ny, win, nwin, wout, nwout, dout, ndout, host()) }
}
/// # Safety
/// Arguments obey the C `kvi_move` contract.
#[unsafe(export_name = "kvi_move")]
pub unsafe extern "C" fn c_kvi_move(dest: *mut Intersection, src: *mut Intersection) {
    unsafe { kvi_move(dest, src) }
}
/// # Safety
/// Arguments obey the C `marktree_clear` contract.
#[unsafe(export_name = "marktree_clear")]
pub unsafe extern "C" fn c_marktree_clear(b: *mut Tree) {
    unsafe { marktree_clear(b, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_free_subtree` contract.
#[unsafe(export_name = "marktree_free_subtree")]
pub unsafe extern "C" fn c_marktree_free_subtree(b: *mut Tree, x: *mut Node) {
    unsafe { marktree_free_subtree(b, x, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_move` contract.
#[unsafe(export_name = "marktree_move")]
pub unsafe extern "C" fn c_marktree_move(b: *mut Tree, itr: *mut Iter, row: i32, col: i32) {
    unsafe { marktree_move(b, itr, row, col, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_restore_pair` contract.
#[unsafe(export_name = "marktree_restore_pair")]
pub unsafe extern "C" fn c_marktree_restore_pair(b: *mut Tree, key: Key) {
    unsafe { marktree_restore_pair(b, key, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_get` contract.
#[unsafe(export_name = "marktree_itr_get")]
pub unsafe extern "C" fn c_marktree_itr_get(
    b: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get(b, row, col, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_get_ext` contract.
#[unsafe(export_name = "marktree_itr_get_ext")]
pub unsafe extern "C" fn c_marktree_itr_get_ext(
    b: *mut Tree,
    p: Pos,
    itr: *mut Iter,
    last: bool,
    gravity: bool,
    oldbase: *mut Pos,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_get_ext(b, p, itr, last, gravity, oldbase, meta_filter) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_first` contract.
#[unsafe(export_name = "marktree_itr_first")]
pub unsafe extern "C" fn c_marktree_itr_first(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_first(b, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_last` contract.
#[unsafe(export_name = "marktree_itr_last")]
pub unsafe extern "C" fn c_marktree_itr_last(b: *mut Tree, itr: *mut Iter) -> i32 {
    unsafe { marktree_itr_last(b, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_next` contract.
#[unsafe(export_name = "marktree_itr_next")]
pub unsafe extern "C" fn c_marktree_itr_next(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_next(b, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_get_filter` contract.
#[unsafe(export_name = "marktree_itr_get_filter")]
pub unsafe extern "C" fn c_marktree_itr_get_filter(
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
/// Arguments obey the C `marktree_itr_step_out_filter` contract.
#[unsafe(export_name = "marktree_itr_step_out_filter")]
pub unsafe extern "C" fn c_marktree_itr_step_out_filter(
    b: *mut Tree,
    itr: *mut Iter,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_step_out_filter(b, itr, meta_filter) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_next_filter` contract.
#[unsafe(export_name = "marktree_itr_next_filter")]
pub unsafe extern "C" fn c_marktree_itr_next_filter(
    b: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_next_filter(b, itr, stop_row, stop_col, meta_filter) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_prev` contract.
#[unsafe(export_name = "marktree_itr_prev")]
pub unsafe extern "C" fn c_marktree_itr_prev(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_prev(b, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_node_done` contract.
#[unsafe(export_name = "marktree_itr_node_done")]
pub unsafe extern "C" fn c_marktree_itr_node_done(itr: *mut Iter) -> bool {
    unsafe { marktree_itr_node_done(itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_pos` contract.
#[unsafe(export_name = "marktree_itr_pos")]
pub unsafe extern "C" fn c_marktree_itr_pos(itr: *mut Iter) -> Pos {
    unsafe { marktree_itr_pos(itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_current` contract.
#[unsafe(export_name = "marktree_itr_current")]
pub unsafe extern "C" fn c_marktree_itr_current(itr: *mut Iter) -> Key {
    unsafe { marktree_itr_current(itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_get_overlap` contract.
#[unsafe(export_name = "marktree_itr_get_overlap")]
pub unsafe extern "C" fn c_marktree_itr_get_overlap(
    b: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get_overlap(b, row, col, itr) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_step_overlap` contract.
#[unsafe(export_name = "marktree_itr_step_overlap")]
pub unsafe extern "C" fn c_marktree_itr_step_overlap(
    b: *mut Tree,
    itr: *mut Iter,
    pair: *mut Pair,
) -> bool {
    unsafe { marktree_itr_step_overlap(b, itr, pair, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_splice` contract.
#[unsafe(export_name = "marktree_splice")]
pub unsafe extern "C" fn c_marktree_splice(
    b: *mut Tree,
    start_line: i32,
    start_col: i32,
    old_extent_line: i32,
    old_extent_col: i32,
    new_extent_line: i32,
    new_extent_col: i32,
) -> bool {
    unsafe {
        marktree_splice(
            b,
            start_line,
            start_col,
            old_extent_line,
            old_extent_col,
            new_extent_line,
            new_extent_col,
            host(),
        )
    }
}
/// # Safety
/// Arguments obey the C `marktree_move_region` contract.
#[unsafe(export_name = "marktree_move_region")]
pub unsafe extern "C" fn c_marktree_move_region(
    b: *mut Tree,
    start_row: i32,
    start_col: i32,
    extent_row: i32,
    extent_col: i32,
    new_row: i32,
    new_col: i32,
) {
    unsafe {
        marktree_move_region(
            b,
            start_row,
            start_col,
            extent_row,
            extent_col,
            new_row,
            new_col,
            host(),
        )
    }
}
/// # Safety
/// Arguments obey the C `marktree_lookup_ns` contract.
#[unsafe(export_name = "marktree_lookup_ns")]
pub unsafe extern "C" fn c_marktree_lookup_ns(
    b: *mut Tree,
    ns: u32,
    id: u32,
    end: bool,
    itr: *mut Iter,
) -> Key {
    unsafe { marktree_lookup_ns(b, ns, id, end, itr, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_lookup` contract.
#[unsafe(export_name = "marktree_lookup")]
pub unsafe extern "C" fn c_marktree_lookup(b: *mut Tree, id: u64, itr: *mut Iter) -> Key {
    unsafe { marktree_lookup(b, id, itr, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_itr_set_node` contract.
#[unsafe(export_name = "marktree_itr_set_node")]
pub unsafe extern "C" fn c_marktree_itr_set_node(
    b: *mut Tree,
    itr: *mut Iter,
    n: *mut Node,
    i: i32,
) -> Key {
    unsafe { marktree_itr_set_node(b, itr, n, i) }
}
/// # Safety
/// Arguments obey the C `marktree_get_altpos` contract.
#[unsafe(export_name = "marktree_get_altpos")]
pub unsafe extern "C" fn c_marktree_get_altpos(b: *mut Tree, mark: Key, itr: *mut Iter) -> Pos {
    unsafe { marktree_get_altpos(b, mark, itr, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_get_alt` contract.
#[unsafe(export_name = "marktree_get_alt")]
pub unsafe extern "C" fn c_marktree_get_alt(b: *mut Tree, mark: Key, itr: *mut Iter) -> Key {
    unsafe { marktree_get_alt(b, mark, itr, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_put_test` contract.
#[unsafe(export_name = "marktree_put_test")]
pub unsafe extern "C" fn c_marktree_put_test(
    b: *mut Tree,
    ns: u32,
    id: u32,
    row: i32,
    col: i32,
    right_gravity: bool,
    end_row: i32,
    end_col: i32,
    end_right: bool,
    meta_inline: bool,
) {
    unsafe {
        marktree_put_test(
            b,
            ns,
            id,
            row,
            col,
            right_gravity,
            end_row,
            end_col,
            end_right,
            meta_inline,
            host(),
        )
    }
}
/// # Safety
/// Arguments obey the C `mt_right_test` contract.
#[unsafe(export_name = "mt_right_test")]
pub unsafe extern "C" fn c_mt_right_test(key: Key) -> bool {
    mt_right_test(key)
}
/// # Safety
/// Arguments obey the C `marktree_del_pair_test` contract.
#[unsafe(export_name = "marktree_del_pair_test")]
pub unsafe extern "C" fn c_marktree_del_pair_test(b: *mut Tree, ns: u32, id: u32) {
    unsafe { marktree_del_pair_test(b, ns, id, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_check` contract.
#[unsafe(export_name = "marktree_check")]
pub unsafe extern "C" fn c_marktree_check(b: *mut Tree) {
    unsafe { marktree_check(b, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_check_node` contract.
#[unsafe(export_name = "marktree_check_node")]
pub unsafe extern "C" fn c_marktree_check_node(
    b: *mut Tree,
    x: *mut Node,
    last: *mut Pos,
    last_right: *mut bool,
    meta_node_ref: *const u32,
) -> usize {
    unsafe { marktree_check_node(b, x, last, last_right, meta_node_ref, host()) }
}
/// # Safety
/// Arguments obey the C `marktree_check_intersections` contract.
#[unsafe(export_name = "marktree_check_intersections")]
pub unsafe extern "C" fn c_marktree_check_intersections(b: *mut Tree) -> bool {
    unsafe { marktree_check_intersections(b, host()) }
}
/// # Safety
/// Arguments obey the C `mt_recurse_nodes` contract.
#[unsafe(export_name = "mt_recurse_nodes")]
pub unsafe extern "C" fn c_mt_recurse_nodes(x: *mut Node, checked: *mut Map) {
    unsafe { mt_recurse_nodes(x, checked, host()) }
}
/// # Safety
/// Arguments obey the C `mt_recurse_nodes_compare` contract.
#[unsafe(export_name = "mt_recurse_nodes_compare")]
pub unsafe extern "C" fn c_mt_recurse_nodes_compare(x: *mut Node, checked: *mut Map) -> bool {
    unsafe { mt_recurse_nodes_compare(x, checked, host()) }
}
/// # Safety
/// Arguments obey the C `mt_inspect` contract.
#[unsafe(export_name = "mt_inspect")]
pub unsafe extern "C" fn c_mt_inspect(
    b: *mut Tree,
    keys: bool,
    dot: bool,
) -> crate::decoration::ApiString {
    unsafe { mt_inspect(b, keys, dot, host()) }
}
