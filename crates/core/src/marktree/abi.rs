//! C entry adapters; all internal tree calls remain direct Rust calls.
use super::*;
use super::{inspection::*, iterator::*, mutation::*};
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_inspect_dotfile_node(
    b: *mut Tree,
    ga: *mut crate::garray::GArray,
    n: *mut Node,
    off: Pos,
    parent: *mut u8,
    host: *const TreeHost,
) {
    unsafe { mt_inspect_dotfile_node(b, ga, n, off, parent, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_inspect_node(
    b: *mut Tree,
    ga: *mut crate::garray::GArray,
    keys: bool,
    n: *mut Node,
    off: Pos,
    host: *const TreeHost,
) {
    unsafe { mt_inspect_node(b, ga, keys, n, off, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_dbg_id(id: u64) -> u64 {
    mt_dbg_id(id)
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_inspect(
    b: *mut Tree,
    keys: bool,
    dot: bool,
    host: *const TreeHost,
) -> crate::decoration::ApiString {
    unsafe { mt_inspect(b, keys, dot, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_recurse_nodes_compare(
    x: *mut Node,
    checked: *mut Map,
    host: *const TreeHost,
) -> bool {
    unsafe { mt_recurse_nodes_compare(x, checked, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_recurse_nodes(
    x: *mut Node,
    checked: *mut Map,
    host: *const TreeHost,
) {
    unsafe { mt_recurse_nodes(x, checked, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_check_intersections(
    b: *mut Tree,
    host: *const TreeHost,
) -> bool {
    unsafe { marktree_check_intersections(b, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_check_node(
    b: *mut Tree,
    x: *mut Node,
    last: *mut Pos,
    last_right: *mut bool,
    meta_node_ref: *const u32,
    host: *const TreeHost,
) -> usize {
    unsafe { marktree_check_node(b, x, last, last_right, meta_node_ref, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_check(b: *mut Tree, host: *const TreeHost) {
    unsafe { marktree_check(b, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_del_pair_test(
    b: *mut Tree,
    ns: u32,
    id: u32,
    host: *const TreeHost,
) {
    unsafe { marktree_del_pair_test(b, ns, id, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_mt_right_test(key: Key) -> bool {
    mt_right_test(key)
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_put_test(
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
    host: *const TreeHost,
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_fix_pos(b: *mut Tree, itr: *mut Iter) {
    unsafe { marktree_itr_fix_pos(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_get_alt(
    b: *mut Tree,
    mark: Key,
    itr: *mut Iter,
    host: *const TreeHost,
) -> Key {
    unsafe { marktree_get_alt(b, mark, itr, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_set_node(
    b: *mut Tree,
    itr: *mut Iter,
    n: *mut Node,
    i: i32,
) -> Key {
    unsafe { marktree_itr_set_node(b, itr, n, i) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_lookup(
    b: *mut Tree,
    id: u64,
    itr: *mut Iter,
    host: *const TreeHost,
) -> Key {
    unsafe { marktree_lookup(b, id, itr, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pseudo_index_for_id(
    b: *mut Tree,
    id: u64,
    sloppy: bool,
    host: *const TreeHost,
) -> u64 {
    unsafe { pseudo_index_for_id(b, id, sloppy, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pseudo_index(x: *mut Node, i: i32) -> u64 {
    unsafe { pseudo_index(x, i) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_lookup_ns(
    b: *mut Tree,
    ns: u32,
    id: u32,
    end: bool,
    itr: *mut Iter,
    host: *const TreeHost,
) -> Key {
    unsafe { marktree_lookup_ns(b, ns, id, end, itr, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_move_region(
    b: *mut Tree,
    start_row: i32,
    start_col: i32,
    extent_row: i32,
    extent_col: i32,
    new_row: i32,
    new_col: i32,
    host: *const TreeHost,
) {
    unsafe {
        marktree_move_region(
            b, start_row, start_col, extent_row, extent_col, new_row, new_col, &*host,
        )
    }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_splice(
    b: *mut Tree,
    start_line: i32,
    start_col: i32,
    old_extent_line: i32,
    old_extent_col: i32,
    new_extent_line: i32,
    new_extent_col: i32,
    host: *const TreeHost,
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_swap_keys(
    b: *mut Tree,
    itr1: *mut Iter,
    itr2: *mut Iter,
    damage: *mut Map,
    host: *const TreeHost,
) {
    unsafe { swap_keys(b, itr1, itr2, damage, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_check_damage(
    b: *mut Tree,
    damage: *mut Map,
    itr1: *mut Iter,
    itr2: *mut Iter,
    host: *const TreeHost,
) {
    unsafe { check_damage(b, damage, itr1, itr2, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_itr_eq(itr1: *mut Iter, itr2: *mut Iter) -> bool {
    unsafe { itr_eq(itr1, itr2) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_current(itr: *mut Iter) -> Key {
    unsafe { marktree_itr_current(itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_pos(itr: *mut Iter) -> Pos {
    unsafe { marktree_itr_pos(itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_node_done(itr: *mut Iter) -> bool {
    unsafe { marktree_itr_node_done(itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_prev(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_prev(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_check_filter(
    b: *mut Tree,
    itr: *mut Iter,
    stop_row: i32,
    stop_col: i32,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_check_filter(b, itr, stop_row, stop_col, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_step_out_filter(
    b: *mut Tree,
    itr: *mut Iter,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_step_out_filter(b, itr, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_next_skip(
    b: *mut Tree,
    itr: *mut Iter,
    skip: bool,
    preload: bool,
    oldbase: *mut Pos,
    meta_filter: *const u32,
) -> bool {
    unsafe { marktree_itr_next_skip(b, itr, skip, preload, oldbase, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_next(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_next(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_last(b: *mut Tree, itr: *mut Iter) -> i32 {
    unsafe { marktree_itr_last(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_first(b: *mut Tree, itr: *mut Iter) -> bool {
    unsafe { marktree_itr_first(b, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_get_ext(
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
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_itr_get(
    b: *mut Tree,
    row: i32,
    col: i32,
    itr: *mut Iter,
) -> bool {
    unsafe { marktree_itr_get(b, row, col, itr) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_restore_pair(
    b: *mut Tree,
    key: Key,
    host: *const TreeHost,
) {
    unsafe { marktree_restore_pair(b, key, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_move(
    b: *mut Tree,
    itr: *mut Iter,
    row: i32,
    col: i32,
    host: *const TreeHost,
) {
    unsafe { marktree_move(b, itr, row, col, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_free_node(
    b: *mut Tree,
    x: *mut Node,
    host: *const TreeHost,
) {
    unsafe { marktree_free_node(b, x, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_free_subtree(
    b: *mut Tree,
    x: *mut Node,
    host: *const TreeHost,
) {
    unsafe { marktree_free_subtree(b, x, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_clear(b: *mut Tree, host: *const TreeHost) {
    unsafe { marktree_clear(b, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pivot_left(
    b: *mut Tree,
    p_pos: Pos,
    p: *mut Node,
    i: i32,
    host: *const TreeHost,
) {
    unsafe { pivot_left(b, p_pos, p, i, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pivot_right(
    b: *mut Tree,
    p_pos: Pos,
    p: *mut Node,
    i: i32,
    host: *const TreeHost,
) {
    unsafe { pivot_right(b, p_pos, p, i, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_kvi_move(dest: *mut Intersection, src: *mut Intersection) {
    unsafe { kvi_move(dest, src) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_merge_node(
    b: *mut Tree,
    p: *mut Node,
    i: i32,
    host: *const TreeHost,
) -> *mut Node {
    unsafe { merge_node(b, p, i, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_bubble_up(x: *mut Node, host: *const TreeHost) {
    unsafe { bubble_up(x, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_sub(x: *mut Intersection, y: *mut Intersection) {
    unsafe { intersect_sub(x, y) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_add(
    x: *mut Intersection,
    y: *mut Intersection,
    host: *const TreeHost,
) {
    unsafe { intersect_add(x, y, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_common(
    i: *mut Intersection,
    x: *mut Intersection,
    y: *mut Intersection,
    host: *const TreeHost,
) {
    unsafe { intersect_common(i, x, y, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_mov_test(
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
    host: *const TreeHost,
) -> bool {
    unsafe { intersect_mov_test(x, nx, y, ny, win, nwin, wout, nwout, dout, ndout, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_mov(
    x: *mut Intersection,
    y: *mut Intersection,
    w: *mut Intersection,
    d: *mut Intersection,
    host: *const TreeHost,
) {
    unsafe { intersect_mov(x, y, w, d, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_merge(
    m: *mut Intersection,
    x: *mut Intersection,
    y: *mut Intersection,
    host: *const TreeHost,
) {
    unsafe { intersect_merge(m, x, y, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_revise_meta(
    b: *mut Tree,
    itr: *mut Iter,
    old_key: Key,
) {
    unsafe { marktree_revise_meta(b, itr, old_key) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_del_itr(
    b: *mut Tree,
    itr: *mut Iter,
    rev: bool,
    host: *const TreeHost,
) -> u64 {
    unsafe { marktree_del_itr(b, itr, rev, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_put_key(b: *mut Tree, k: Key, host: *const TreeHost) {
    unsafe { marktree_put_key(b, k, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_meta_has(
    meta_count: *const u32,
    meta_filter: *const u32,
) -> bool {
    unsafe { meta_has(meta_count, meta_filter) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_meta_describe_node(meta_node: *mut u32, x: *mut Node) {
    unsafe { meta_describe_node(meta_node, x) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_meta_describe_key(meta_inc: *mut u32, k: Key) {
    unsafe { meta_describe_key(meta_inc, k) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_meta_describe_key_inc(meta_inc: *mut u32, k: *mut Key) {
    unsafe { meta_describe_key_inc(meta_inc, k) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_alloc_node(
    b: *mut Tree,
    internal: bool,
    host: *const TreeHost,
) -> *mut Node {
    unsafe { marktree_alloc_node(b, internal, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_intersect_pair(
    b: *mut Tree,
    id: u64,
    itr: *mut Iter,
    end_itr: *mut Iter,
    delete: bool,
    host: *const TreeHost,
) {
    unsafe { marktree_intersect_pair(b, id, itr, end_itr, delete, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_unintersect_node(
    b: *mut Tree,
    x: *mut Node,
    id: u64,
    strict: bool,
) {
    unsafe { unintersect_node(b, x, id, strict) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersect_node(
    b: *mut Tree,
    x: *mut Node,
    id: u64,
    host: *const TreeHost,
) {
    unsafe { intersect_node(b, x, id, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_intersection_has(x: *mut Intersection, id: u64) -> bool {
    unsafe { intersection_has(x, id) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_put(
    b: *mut Tree,
    key: Key,
    end_row: i32,
    end_col: i32,
    end_right: bool,
    host: *const TreeHost,
) {
    unsafe { marktree_put(b, key, end_row, end_col, end_right, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_putp_aux(
    b: *mut Tree,
    x: *mut Node,
    k: Key,
    meta_inc: *mut u32,
    host: *const TreeHost,
) {
    unsafe { marktree_putp_aux(b, x, k, meta_inc, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_split_node(
    b: *mut Tree,
    x: *mut Node,
    i: i32,
    next: Key,
    host: *const TreeHost,
) {
    unsafe { split_node(b, x, i, next, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_id2node(
    b: *mut Tree,
    id: u64,
    host: *const TreeHost,
) -> *mut Node {
    unsafe { id2node(b, id, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_refkey(
    b: *mut Tree,
    x: *mut Node,
    i: i32,
    host: *const TreeHost,
) {
    unsafe { refkey(b, x, i, &*host) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_marktree_getp_aux(
    x: *const Node,
    k: Key,
    r#match: *mut bool,
) -> i32 {
    unsafe { marktree_getp_aux(x, k, r#match) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_key_cmp(a: Key, b: Key) -> i32 {
    key_cmp(a, b)
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_compose(base: *mut Pos, val: Pos) {
    unsafe { compose(&mut *base, val) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_unrelative(base: Pos, val: *mut Pos) {
    unsafe { unrelative(base, &mut *val) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_relative(base: Pos, val: *mut Pos) {
    unsafe { relative(base, &mut *val) }
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pos_less(a: Pos, b: Pos) -> bool {
    pos_less(a, b)
}
/// # Safety
/// Arguments obey the corresponding Native mark-tree function contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mt_pos_leq(a: Pos, b: Pos) -> bool {
    pos_leq(a, b)
}
