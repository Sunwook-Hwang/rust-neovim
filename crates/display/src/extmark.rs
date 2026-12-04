//! Extended-mark controllers retain Native buffer, decoration and undo ownership.
//! Tree operations call the Rust marktree implementation directly.
#![allow(clippy::too_many_arguments)] // Original Native entry-point contracts.
pub mod abi;
pub mod native;
use crate::{
    allocation,
    decoration::{self, DecorationHost, InlineDecoration, NativeVec},
    maps::{self, Map},
    marktree::{
        self, END, INVALID, Iter, Key, PAIRED, Pair, Pos, RIGHT, Tree, TreeHost, iterator::*,
        mutation::*,
    },
    storage::{memline, undo},
};
use core::{ffi::c_void, mem, ptr};
pub use reovim_state::extmark::{Move, NAMESPACE, SavePos, Splice, UndoData, UndoObject};
/// `sizeof(((buf_T *)0)->b_signcols.count) / sizeof(int)`
const SIGN_COUNT_LEN: usize = 9;
#[inline(always)]
fn tree_host() -> *const TreeHost {
    (&raw const crate::decoration_provider::reovim_marktree_host).cast()
}
#[inline(always)]
fn decoration_host() -> *const DecorationHost {
    (&raw const crate::decoration_provider::reovim_decoration_host).cast()
}
#[inline(always)]
fn memline_host() -> *const memline::Host {
    &raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST.0
}
#[inline(always)]
fn undo_host() -> *const undo::UndoHost {
    &raw const crate::storage::undo::retired::reovim_storage_undo_host
}
#[inline(always)]
fn current_buf() -> *mut *mut c_void {
    (&raw mut crate::decoration_provider::curbuf).cast()
}
#[inline(always)]
fn splice_pending() -> *const i32 {
    (&raw const crate::decoration_provider::curbuf_splice_pending).cast()
}
#[inline(always)]
fn updates_host() -> *const crate::storage::updates::UpdateHost {
    &raw const crate::storage::updates::reovim_storage_update_host
}
const NO_UNDO: u16 = 1 << 4;
const INVALIDATE: u16 = 1 << 5;
const DECOR_EXT: u16 = 1 << 7;
const DECOR_MASK: u16 = 0x1f80;
const EXTERNAL_MASK: u16 = DECOR_MASK | NO_UNDO | INVALIDATE | INVALID | (1 << 13);
unsafe fn field<T>(b: *mut c_void, offset: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(offset).cast() }
}
unsafe fn tree(b: *mut c_void) -> *mut Tree {
    unsafe { field(b, (*decoration_host()).buf_marktree()) }
}
unsafe fn namespaces(b: *mut c_void) -> *mut Map {
    unsafe { field(b, NAMESPACE) }
}
unsafe fn lines(b: *mut c_void) -> *mut memline::Lines {
    unsafe { field(b, crate::storage::memline::LINES_OFFSET) }
}
unsafe fn decor(key: Key) -> InlineDecoration {
    unsafe {
        InlineDecoration {
            ext: key.flags & DECOR_EXT != 0,
            data: mem::transmute::<marktree::DecorData, decoration::InlineData>(key.decor),
        }
    }
}
fn pair(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}
unsafe fn push<T>(v: *mut NativeVec<T>, value: T) {
    unsafe {
        if (*v).size == (*v).capacity {
            (*v).capacity = if (*v).capacity == 0 {
                8
            } else {
                (*v).capacity * 2
            };
            (*v).items = allocation::reovim_xrealloc(
                (*v).items.cast(),
                (*v).capacity * mem::size_of::<T>(),
                (*tree_host()).allocation(),
            )
            .cast();
        }
        (*v).items.add((*v).size).write(value);
        (*v).size += 1;
    }
}
unsafe fn undo_vector(b: *mut c_void) -> *mut NativeVec<UndoObject> {
    unsafe {
        let header = undo::reovim_undo_force_header(b, undo_host());
        if header.is_null() {
            ptr::null_mut()
        } else {
            ptr::addr_of_mut!((*header).extmarks).cast()
        }
    }
}
unsafe fn signs(b: *mut c_void, first: i32, last: i32, clear: i32) {
    unsafe {
        decoration::reovim_buf_signcols_count_range(b, first, last, 0, clear, decoration_host())
    }
}
/// # Safety
/// Buffer, optional id/error and decoration obey the Native extmark-set contract.
pub unsafe fn extmark_set(
    b: *mut c_void,
    ns_id: u32,
    idp: *mut u32,
    row: i32,
    col: i32,
    end_row: i32,
    end_col: i32,
    d: InlineDecoration,
    decor_flags: u16,
    right: bool,
    end_right: bool,
    no_undo: bool,
    invalidate: bool,
    _err: *mut c_void,
) {
    // SAFETY: the caller guarantees b is a live buffer; the namespace map and marktree calls only touch that buffer's extmark storage.
    unsafe {
        let initial = 0u32;
        let ns = maps::reovim_map_put_ref(
            namespaces(b),
            ptr::addr_of!(ns_id).cast(),
            4,
            0,
            4,
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            (*tree_host()).arrays(),
        )
        .cast::<u32>();
        let mut id = if idp.is_null() { 0 } else { *idp };
        let flags = decor_flags
            | if right { RIGHT } else { 0 }
            | if no_undo { NO_UNDO } else { 0 }
            | if invalidate { INVALIDATE } else { 0 }
            | if d.ext { DECOR_EXT } else { 0 };
        let mut revised = false;
        if id == 0 {
            *ns = (*ns).wrapping_add(1);
            id = *ns;
        } else {
            let mut itr: Iter = mem::zeroed();
            let old = marktree_lookup_ns(tree(b), ns_id, id, false, &mut itr, &*tree_host());
            if old.id != 0 {
                if old.flags & PAIRED != 0 || end_row > -1 {
                    extmark_del_id(b, ns_id, id);
                } else if old.pos == (Pos { row, col }) {
                    if old.flags & INVALID == 0 && old.flags & DECOR_MASK != 0 {
                        (*raw_key(&itr)).flags &= !EXTERNAL_MASK;
                        decoration::reovim_buf_decor_remove(
                            b,
                            row,
                            row,
                            col,
                            decor(old),
                            true,
                            decoration_host(),
                        );
                    }
                    (*raw_key(&itr)).flags |= flags;
                    (*raw_key(&itr)).decor =
                        mem::transmute::<decoration::InlineData, marktree::DecorData>(d.data);
                    marktree_revise_meta(tree(b), &itr, old);
                    revised = true;
                } else {
                    marktree_del_itr(tree(b), &mut itr, false, &*tree_host());
                    if old.flags & INVALID == 0 {
                        decoration::reovim_buf_decor_remove(
                            b,
                            old.pos.row,
                            old.pos.row,
                            old.pos.col,
                            decor(old),
                            true,
                            decoration_host(),
                        );
                    }
                }
            } else {
                *ns = (*ns).max(id);
            }
        }
        if !revised {
            let mark = Key {
                pos: Pos { row, col },
                namespace: ns_id,
                id,
                flags,
                decor: mem::transmute::<decoration::InlineData, marktree::DecorData>(d.data),
            };
            marktree_put(tree(b), mark, end_row, end_col, end_right, &*tree_host());
            crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
        }
        if decor_flags != 0 || d.ext {
            let end = if end_row > -1 { end_row } else { row };
            if d.ext {
                decoration::reovim_buf_put_decor(b, d, row, end, decoration_host());
            }
            decoration::reovim_decor_redraw(b, row, end, col, d, decoration_host());
        }
        if !idp.is_null() {
            *idp = id;
        }
    }
}
/// # Safety
/// Buffer and id refer to Native extended-mark storage.
pub unsafe fn extmark_setraw(b: *mut c_void, id: u64, row: i32, col: i32, invalid: bool) {
    unsafe {
        let mut itr: Iter = mem::zeroed();
        let key = marktree_lookup(tree(b), id, &mut itr, &*tree_host());
        let moving = key.pos != (Pos { row, col });
        if key.pos.row < 0 || (!moving && !invalid) {
            return;
        }
        if !invalid && key.flags & DECOR_MASK != 0 && key.pos.row != row {
            decoration::reovim_decor_redraw(
                b,
                key.pos.row,
                key.pos.row,
                key.pos.col,
                decor(key),
                decoration_host(),
            );
        }
        let mut altitr = ptr::read(&itr);
        let alt = marktree_get_alt(tree(b), key, &mut altitr, &*tree_host());
        let (mut row1, mut row2) = (0, 0);
        let count_signs = key.flags & INVALID == 0
            && key.flags & (1 << 9) != 0
            && *field::<bool>(b, (*decoration_host()).buf_sign_auto());
        if invalid {
            (*raw_key(&itr)).flags &= !INVALID;
            (*raw_key(&altitr)).flags &= !INVALID;
            if key.flags & END != 0 {
                marktree_revise_meta(tree(b), &altitr, alt);
            } else {
                marktree_revise_meta(tree(b), &itr, key);
            }
        } else if count_signs {
            row1 = alt.pos.row.min(key.pos.row.min(row));
            row2 = alt.pos.row.max(key.pos.row.max(row));
            signs(b, row1, row2.min((*lines(*current_buf())).count - 1), 1);
        }
        if moving {
            marktree_move(tree(b), &mut itr, row, col, &*tree_host());
        }
        if invalid {
            decoration::reovim_buf_put_decor(
                b,
                decor(key),
                row.min(alt.pos.row),
                row.max(alt.pos.row),
                decoration_host(),
            );
        } else if count_signs {
            signs(b, row1, row2.min((*lines(*current_buf())).count - 1), 0);
        }
    }
}
/// # Safety
/// Buffer owns live extended-mark storage.
pub unsafe fn extmark_del_id(b: *mut c_void, ns: u32, id: u32) -> bool {
    unsafe {
        let mut itr: Iter = mem::zeroed();
        let key = marktree_lookup_ns(tree(b), ns, id, false, &mut itr, &*tree_host());
        if key.id != 0 {
            extmark_del(b, &mut itr, key, false);
        }
        key.id > 0
    }
}
/// # Safety
/// Iterator and key select a live mark in this buffer.
pub unsafe fn extmark_del(b: *mut c_void, itr: *mut Iter, mut key: Key, restore: bool) {
    unsafe {
        debug_assert!(key.pos.row >= 0);
        let mut otherkey = key;
        let other = marktree_del_itr(tree(b), itr, false, &*tree_host());
        if other != 0 {
            otherkey = marktree_lookup(tree(b), other, itr, &*tree_host());
            debug_assert!(otherkey.pos.row >= 0);
            marktree_del_itr(tree(b), itr, false, &*tree_host());
            if restore {
                marktree_itr_get(tree(b), key.pos.row, key.pos.col, itr);
            }
        }
        if key.flags & DECOR_MASK != 0 {
            if key.flags & INVALID != 0 {
                decoration::reovim_decor_free(decor(key), decoration_host());
            } else {
                if key.flags & END != 0 {
                    mem::swap(&mut key, &mut otherkey);
                }
                decoration::reovim_buf_decor_remove(
                    b,
                    key.pos.row,
                    otherkey.pos.row,
                    key.pos.col,
                    decor(key),
                    true,
                    decoration_host(),
                );
            }
        }
        crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
    }
}
/// # Safety
/// Buffer and inclusive range satisfy the Native clear contract.
pub unsafe fn extmark_clear(
    b: *mut c_void,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
) -> bool {
    unsafe {
        let map = namespaces(b);
        if (*map).set.hash.keys == 0 {
            return false;
        }
        let all = ns == 0;
        if !all && maps::reovim_mh_get_u32(ptr::addr_of!((*map).set), ns) == u32::MAX {
            return false;
        }
        let mut any = false;
        let mut cleared_all = lrow == 0 && lcol == 0;
        let mut itr: Iter = mem::zeroed();
        if cleared_all && (all || (*map).set.hash.keys == 1) {
            marktree_itr_get(tree(b), 0, 0, &mut itr);
            let mut can_bulk_clear = true;
            let mut saw_any = false;
            loop {
                let key = marktree_itr_current(&itr);
                if key.pos.row < 0 {
                    break;
                }
                if key.pos.row > urow
                    || (key.pos.row == urow && key.pos.col > ucol)
                    || (!all && key.namespace != ns)
                    || key.flags & DECOR_MASK != 0
                {
                    can_bulk_clear = false;
                    break;
                }
                saw_any = true;
                marktree_itr_next(tree(b), &mut itr);
            }
            if can_bulk_clear {
                marktree::marktree_clear(tree(b), &*tree_host());
                maps::reovim_map_destroy(map, (*tree_host()).arrays());
                ptr::write_bytes(map, 0, 1);
                if saw_any {
                    crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
                }
                return saw_any;
            }
        }
        marktree_itr_get(tree(b), lrow, lcol, &mut itr);
        loop {
            let key = marktree_itr_current(&itr);
            if key.pos.row < 0 || key.pos.row > urow || (key.pos.row == urow && key.pos.col > ucol)
            {
                if key.pos.row >= 0 {
                    cleared_all = false;
                }
                break;
            }
            if key.namespace == ns || all {
                any = true;
                extmark_del(b, &mut itr, key, true);
            } else {
                marktree_itr_next(tree(b), &mut itr);
            }
        }
        if cleared_all {
            if all {
                maps::reovim_map_destroy(map, (*tree_host()).arrays());
                ptr::write_bytes(map, 0, 1);
            } else {
                let mut ns = ns;
                let mut removed = 0u32;
                maps::map_delete(
                    map,
                    ptr::addr_of_mut!(ns).cast(),
                    4,
                    0,
                    4,
                    ptr::addr_of_mut!(removed).cast(),
                    ptr::null_mut(),
                    (*tree_host()).arrays(),
                );
            }
        }
        if any {
            crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
        }
        any
    }
}
/// # Safety
/// Output vector is exclusively owned and mark decoration remains live.
pub unsafe fn push_mark(array: *mut NativeVec<Pair>, ns: u32, filter: i32, mark: Pair) {
    unsafe {
        if selected(mark.start, ns, filter) {
            push(array, mark);
        }
    }
}
unsafe fn selected(mark: Key, ns: u32, filter: i32) -> bool {
    unsafe {
        if ns != u32::MAX && mark.namespace != ns {
            return false;
        }
        if filter == 1 {
            return true;
        }
        mark.flags & DECOR_MASK != 0
            && decoration::reovim_decor_type_flags(decor(mark), decoration_host()) & filter as u16
                != 0
    }
}
/// # Safety
/// Buffer owns live extmarks; caller owns returned Native vector storage.
pub unsafe fn extmark_get(
    b: *mut c_void,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    amount: i64,
    filter: i32,
    overlap: bool,
    reverse: bool,
) -> NativeVec<Pair> {
    // SAFETY: the caller guarantees b is a live buffer; the iterator reads its marktree and the result vector is owned by this function.
    unsafe {
        let mut array = NativeVec {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut itr: Iter = mem::zeroed();
        let (first, last) = if reverse {
            ((urow, ucol), (lrow, lcol))
        } else {
            ((lrow, lcol), (urow, ucol))
        };
        if overlap {
            if !marktree_itr_get_overlap(tree(b), lrow, lcol, &mut itr) {
                return array;
            }
            while (array.size as i64) < amount {
                let mut mark: Pair = mem::zeroed();
                if !marktree_itr_step_overlap(tree(b), &mut itr, &mut mark, &*tree_host()) {
                    break;
                }
                push_mark(&mut array, ns, filter, mark);
            }
        } else {
            marktree_itr_get_ext(
                tree(b),
                Pos {
                    row: first.0,
                    col: first.1,
                },
                &mut itr,
                reverse,
                false,
                ptr::null_mut(),
                ptr::null(),
            );
        }
        while (array.size as i64) < amount {
            let mark = marktree_itr_current(&itr);
            let pos = (mark.pos.row, mark.pos.col);
            if mark.pos.row < 0 || (if reverse { pos < last } else { pos > last }) {
                break;
            }
            if mark.flags & END == 0 && selected(mark, ns, filter) {
                let end = marktree_get_alt(tree(b), mark, ptr::null_mut(), &*tree_host());
                push(&mut array, pair(mark, end));
            }
            if reverse {
                marktree_itr_prev(tree(b), &mut itr);
            } else {
                marktree_itr_next(tree(b), &mut itr);
            }
        }
        array
    }
}
/// # Safety
/// Buffer owns live extmarks.
pub unsafe fn extmark_from_id(b: *mut c_void, ns: u32, id: u32) -> Pair {
    unsafe {
        let mark = marktree_lookup_ns(tree(b), ns, id, false, ptr::null_mut(), &*tree_host());
        if mark.id == 0 {
            return pair(mark, mark);
        }
        debug_assert!(mark.pos.row >= 0);
        pair(
            mark,
            marktree_get_alt(tree(b), mark, ptr::null_mut(), &*tree_host()),
        )
    }
}
/// # Safety
/// Buffer exclusively owns the tree, decorations and namespace map.
pub unsafe fn extmark_free_all(b: *mut c_void) {
    unsafe {
        let mut itr: Iter = mem::zeroed();
        marktree_itr_get(tree(b), 0, 0, &mut itr);
        loop {
            let key = marktree_itr_current(&itr);
            if key.pos.row < 0 {
                break;
            }
            if key.flags & (PAIRED | END) != (PAIRED | END) {
                decoration::reovim_decor_free(decor(key), decoration_host());
            }
            marktree_itr_next(tree(b), &mut itr);
        }
        marktree::marktree_clear(tree(b), &*tree_host());
        *field::<i32>(b, (*decoration_host()).buf_sign_max()) = 0;
        ptr::write_bytes(
            field::<i32>(b, (*decoration_host()).buf_sign_count()),
            0,
            SIGN_COUNT_LEN,
        );
        let map = namespaces(b);
        maps::reovim_map_destroy(map, (*tree_host()).arrays());
        ptr::write_bytes(map, 0, 1);
    }
}
/// # Safety
/// Live buffer/range; optional undo vector is required when only_copy is true.
pub unsafe fn extmark_splice_delete(
    b: *mut c_void,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    uv: *mut NativeVec<UndoObject>,
    only_copy: bool,
    op: i32,
) {
    // SAFETY: the iterator is zero-initialized before marktree_itr_get fills it, and b is a live buffer per the caller contract.
    unsafe {
        let mut itr: Iter = mem::zeroed();
        marktree_itr_get(tree(b), lrow, lcol, &mut itr);
        loop {
            let mark = marktree_itr_current(&itr);
            if mark.pos.row < 0 || mark.pos.row > urow {
                break;
            }
            let right = mark.flags & RIGHT != 0;
            let mut copy = true;
            if mark.pos.row == lrow && mark.pos.col - i32::from(!right) < lcol {
                copy = false;
            } else if mark.pos.row == urow {
                if mark.pos.col > ucol + 1 {
                    break;
                } else if mark.pos.col + i32::from(right) > ucol {
                    copy = false;
                }
            }
            let mut invalidated = false;
            if !only_copy
                && mark.flags & INVALID == 0
                && mark.flags & INVALIDATE != 0
                && mark.flags & END == 0
            {
                let mut enditr = ptr::read(&itr);
                let end = marktree_get_altpos(tree(b), mark, &mut enditr, &*tree_host());
                let paired = mark.flags & PAIRED != 0;
                if (!paired && mark.pos.row < urow)
                    || (paired
                        && (mark.pos.row > lrow || (mark.pos.row == lrow && mark.pos.col >= lcol))
                        && (end.row < urow || (end.row == urow && end.col <= ucol)))
                {
                    if mark.flags & NO_UNDO != 0 {
                        extmark_del(b, &mut itr, mark, true);
                        continue;
                    }
                    copy = true;
                    invalidated = true;
                    (*raw_key(&itr)).flags |= INVALID;
                    (*raw_key(&enditr)).flags |= INVALID;
                    marktree::note_invalidated_mark();
                    marktree_revise_meta(tree(b), &itr, mark);
                    decoration::reovim_buf_decor_remove(
                        b,
                        mark.pos.row,
                        end.row,
                        mark.pos.col,
                        decor(mark),
                        false,
                        decoration_host(),
                    );
                }
            }
            if copy && (only_copy || (!uv.is_null() && op == 1 && mark.flags & NO_UNDO == 0)) {
                push(
                    uv,
                    UndoObject {
                        kind: 3,
                        data: UndoData {
                            savepos: SavePos {
                                mark: marktree::lookup_key(mark),
                                old_row: mark.pos.row,
                                old_col: mark.pos.col,
                                invalidated,
                            },
                        },
                    },
                );
            }
            marktree_itr_next(tree(b), &mut itr);
        }
    }
}
/// # Safety
/// Object belongs to the current Native buffer's undo header.
pub unsafe fn extmark_apply_undo(info: UndoObject, undoing: bool) {
    unsafe {
        match info.kind {
            0 => {
                let s = info.data.splice;
                let (old_row, old_col, old_byte, new_row, new_col, new_byte) = if undoing {
                    (
                        s.new_row, s.new_col, s.new_byte, s.old_row, s.old_col, s.old_byte,
                    )
                } else {
                    (
                        s.old_row, s.old_col, s.old_byte, s.new_row, s.new_col, s.new_byte,
                    )
                };
                extmark_splice_impl(
                    *current_buf(),
                    s.start_row,
                    s.start_col,
                    s.start_byte,
                    old_row,
                    old_col,
                    old_byte,
                    new_row,
                    new_col,
                    new_byte,
                    2,
                );
            }
            3 => {
                let p = info.data.savepos;
                if undoing && p.old_row >= 0 {
                    extmark_setraw(*current_buf(), p.mark, p.old_row, p.old_col, p.invalidated);
                }
            }
            1 => {
                let m = info.data.movement;
                let (start_row, start_col, start_byte, new_row, new_col, new_byte) = if undoing {
                    (
                        m.new_row,
                        m.new_col,
                        m.new_byte,
                        m.start_row,
                        m.start_col,
                        m.start_byte,
                    )
                } else {
                    (
                        m.start_row,
                        m.start_col,
                        m.start_byte,
                        m.new_row,
                        m.new_col,
                        m.new_byte,
                    )
                };
                extmark_move_region(
                    *current_buf(),
                    start_row,
                    start_col,
                    start_byte,
                    m.extent_row,
                    m.extent_col,
                    m.extent_byte,
                    new_row,
                    new_col,
                    new_byte,
                    2,
                );
            }
            _ => {}
        }
    }
}
/// # Safety
/// Buffer and line-edit coordinates obey the Native adjust contract.
pub unsafe fn extmark_adjust(
    b: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    after: i32,
    op: i32,
) {
    unsafe {
        if *splice_pending() != 0 {
            return;
        }
        let start = memline::reovim_ml_find_offset(b, line1, ptr::null_mut(), true, memline_host())
            as isize;
        let (old_row, old_byte, new_row) = if amount == i32::MAX {
            let old = line2 - line1 + 1;
            (
                old,
                *field::<usize>(b, crate::storage::memline::DELETED_BYTES2) as isize,
                after + old,
            )
        } else {
            debug_assert!(line2 == i32::MAX);
            (0, 0, amount)
        };
        let new_byte = if new_row > 0 {
            memline::reovim_ml_find_offset(
                b,
                line1 + new_row,
                ptr::null_mut(),
                true,
                memline_host(),
            ) as isize
                - start
        } else {
            0
        };
        extmark_splice_impl(
            b,
            line1 - 1,
            0,
            start,
            old_row,
            0,
            old_byte,
            new_row,
            0,
            new_byte,
            op,
        );
    }
}
/// # Safety
/// Buffer and byte extents obey the Native splice contract.
pub unsafe fn extmark_splice(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    op: i32,
) {
    // SAFETY: b is a live loaded buffer per the caller contract, so memline offset lookup and the splice fields it reads are valid.
    unsafe {
        let mut offset =
            memline::reovim_ml_find_offset(b, row + 1, ptr::null_mut(), true, memline_host());
        if offset < 0 && (*lines(b)).chunks.is_null() {
            offset = 0;
        }
        extmark_splice_impl(
            b,
            row,
            col,
            (offset + col) as isize,
            old_row,
            old_col,
            old_byte,
            new_row,
            new_col,
            new_byte,
            op,
        );
    }
}
/// # Safety
/// Buffer's text state already reflects the splice; callbacks obey Native lifetimes.
pub unsafe fn extmark_splice_impl(
    b: *mut c_void,
    row: i32,
    col: i32,
    byte: isize,
    old_row: i32,
    old_col: i32,
    old_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    op: i32,
) {
    // SAFETY: b is a live buffer per the caller contract; DELETED_BYTES2 is a usize field at that offset in its native struct.
    unsafe {
        *field::<usize>(b, crate::storage::memline::DELETED_BYTES2) = 0;
        crate::storage::updates::reovim_update_splice(
            b,
            row,
            col,
            byte,
            old_row,
            old_col,
            old_byte,
            new_row,
            new_col,
            new_byte,
            updates_host(),
        );
        let t = tree(b);
        let has_marks = !t.is_null() && (*t).key_count != 0;
        if has_marks {
            if old_row > 0 || old_col > 0 {
                let end_row = row + old_row;
                let end_col = if old_row != 0 { 0 } else { col } + old_col;
                let uv = undo_vector(b);
                extmark_splice_delete(b, row, col, end_row, end_col, uv, false, op);
            }
            if old_row > 0 || new_row > 0 {
                let previous = field::<i32>(b, crate::storage::memline::PREVIOUS_LINES);
                let count = if *previous > 0 {
                    *previous
                } else {
                    (*lines(b)).count
                };
                signs(b, row, (count - 1).min(row + old_row), 1);
                *previous = 0;
            }
            marktree_splice(
                t,
                row,
                col,
                old_row,
                old_col,
                new_row,
                new_col,
                &*tree_host(),
            );
            if old_row > 0 || new_row > 0 {
                signs(b, row, ((*lines(b)).count - 1).min(row + new_row), 0);
            }
        } else if old_row > 0 || new_row > 0 {
            *field::<i32>(b, crate::storage::memline::PREVIOUS_LINES) = 0;
        }
        if op != 1 {
            return;
        }
        let uv = undo_vector(b);
        if uv.is_null() {
            return;
        }
        let mut merged = false;
        if old_row == 0 && new_row == 0 && (*uv).size != 0 {
            let item = &mut *(*uv).items.add((*uv).size - 1);
            if item.kind == 0 {
                let s = &mut item.data.splice;
                if s.start_row == row && s.old_row == 0 && s.new_row == 0 {
                    if old_col == 0 && col >= s.start_col && col <= s.start_col + s.new_col {
                        s.new_col += new_col;
                        s.new_byte += new_byte;
                        merged = true;
                    } else if new_col == 0 && col == s.start_col + s.new_col {
                        s.old_col += old_col;
                        s.old_byte += old_byte;
                        merged = true;
                    } else if new_col == 0 && col + old_col == s.start_col {
                        s.start_col = col;
                        s.start_byte = byte;
                        s.old_col += old_col;
                        s.old_byte += old_byte;
                        merged = true;
                    }
                }
            }
        }
        if !merged {
            push(
                uv,
                UndoObject {
                    kind: 0,
                    data: UndoData {
                        splice: Splice {
                            start_row: row,
                            start_col: col,
                            old_row,
                            old_col,
                            new_row,
                            new_col,
                            start_byte: byte,
                            old_byte,
                            new_byte,
                        },
                    },
                },
            );
        }
    }
}
/// # Safety
/// Buffer and columns obey the Native column-splice contract.
pub unsafe fn extmark_splice_cols(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_col: i32,
    new_col: i32,
    op: i32,
) {
    unsafe {
        extmark_splice(
            b,
            row,
            col,
            0,
            old_col,
            old_col as isize,
            0,
            new_col,
            new_col as isize,
            op,
        )
    }
}
/// # Safety
/// Buffer, moved range and callback lifetimes obey the Native move contract.
pub unsafe fn extmark_move_region(
    b: *mut c_void,
    row: i32,
    col: i32,
    byte: isize,
    extent_row: i32,
    extent_col: i32,
    extent_byte: isize,
    new_row: i32,
    new_col: i32,
    new_byte: isize,
    op: i32,
) {
    // SAFETY: b is a live buffer per the caller contract; DELETED_BYTES2 is a usize field at that offset in its native struct.
    unsafe {
        *field::<usize>(b, crate::storage::memline::DELETED_BYTES2) = 0;
        crate::storage::updates::reovim_update_splice(
            b,
            row,
            col,
            byte,
            extent_row,
            extent_col,
            extent_byte,
            0,
            0,
            0,
            updates_host(),
        );
        let row1 = row.min(new_row);
        let row2 = row.max(new_row) + extent_row;
        signs(b, row1, row2, 1);
        marktree_move_region(
            tree(b),
            row,
            col,
            extent_row,
            extent_col,
            new_row,
            new_col,
            &*tree_host(),
        );
        signs(b, row1, row2, 0);
        crate::storage::updates::reovim_update_splice(
            b,
            new_row,
            new_col,
            new_byte,
            0,
            0,
            0,
            extent_row,
            extent_col,
            extent_byte,
            updates_host(),
        );
        if op == 1 {
            let uv = undo_vector(b);
            if uv.is_null() {
                return;
            }
            push(
                uv,
                UndoObject {
                    kind: 1,
                    data: UndoData {
                        movement: Move {
                            start_row: row,
                            start_col: col,
                            extent_row,
                            extent_col,
                            new_row,
                            new_col,
                            start_byte: byte,
                            extent_byte,
                            new_byte,
                        },
                    },
                },
            );
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn extmark_struct_invariants() {
        assert_eq!(offset_of!(Splice, start_row), 0);
        assert!(size_of::<Splice>() >= 6 * size_of::<i32>() + 3 * size_of::<isize>());
        assert_eq!(offset_of!(Move, start_row), 0);
        assert!(size_of::<Move>() >= 6 * size_of::<i32>() + 3 * size_of::<isize>());
        assert_eq!(offset_of!(SavePos, mark), 0);
        assert!(size_of::<UndoData>() >= size_of::<Splice>());
        assert!(size_of::<UndoData>() >= size_of::<Move>());
        assert!(size_of::<UndoData>() >= size_of::<SavePos>());
        assert_eq!(offset_of!(UndoObject, kind), 0);
        assert!(offset_of!(UndoObject, data) >= size_of::<i32>());
        assert_eq!(align_of::<UndoObject>(), align_of::<UndoData>());
        assert_eq!(size_of::<NativeVec<UndoObject>>(), 3 * size_of::<usize>());
        assert_eq!(size_of::<NativeVec<Pair>>(), 3 * size_of::<usize>());
    }
}
