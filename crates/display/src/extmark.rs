//! Extended-mark controllers retain Native buffer, decoration and undo ownership.
//! Tree operations call the Rust marktree implementation directly.
#![allow(clippy::too_many_arguments)] // Original Native entry-point contracts.
pub mod abi;
pub mod native;
use crate::{
    allocation,
    decoration::{self, InlineDecoration, NativeVec, SignRecount},
    maps::{self, Map},
    marktree::{
        self, END, INVALID, Iter, Key, PAIRED, Pair, Pos, RIGHT, Tree, iterator::*, mutation::*,
    },
    storage::{large_file::Replacements, memline, undo},
};
/// `offsetof(buf_T, b_extmark_ns)`
pub const NAMESPACE: usize = 12600;
use core::{ffi::c_void, mem, ops::RangeInclusive, ptr};
use reovim_base::deleted_text::DeletedText;
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, buf as buf_fields,
};
pub use reovim_storage::undo::extmark::{Move, SavePos, Splice, UndoObject};
/// `sizeof(((buf_T *)0)->b_signcols.count) / sizeof(int)`
const SIGN_COUNT_LEN: usize = 9;
#[inline(always)]
fn current_buf() -> *mut *mut c_void {
    crate::decoration_provider::curbuf.get().cast()
}
const NO_UNDO: u16 = 1 << 4;
const INVALIDATE: u16 = 1 << 5;
const DECOR_EXT: u16 = 1 << 7;
const DECOR_MASK: u16 = 0x1f80;
const EXTERNAL_MASK: u16 = DECOR_MASK | NO_UNDO | INVALIDATE | INVALID | (1 << 13);
const BUF_NAMESPACES: FieldOffset<BufferTag, Map> = FieldOffset::new(NAMESPACE);
const BUF_LINES: FieldOffset<BufferTag, memline::Lines> =
    FieldOffset::new(crate::storage::memline::LINES_OFFSET);
#[inline]
fn buf_marktree_offset() -> FieldOffset<BufferTag, Tree> {
    FieldOffset::new(decoration::Decorations.buf_marktree())
}
#[inline]
fn buf_mark_count_offset() -> FieldOffset<BufferTag, usize> {
    FieldOffset::new(decoration::Decorations.buf_marktree() + mem::offset_of!(Tree, key_count))
}
#[inline]
fn buf_sign_max_offset() -> FieldOffset<BufferTag, i32> {
    FieldOffset::new(decoration::Decorations.buf_sign_max())
}
#[inline]
fn buf_sign_count_offset() -> FieldOffset<BufferTag, [i32; SIGN_COUNT_LEN]> {
    FieldOffset::new(decoration::Decorations.buf_sign_count())
}
#[inline]
fn buf_sign_auto_offset() -> FieldOffset<BufferTag, bool> {
    FieldOffset::new(decoration::Decorations.buf_sign_auto())
}
fn tree(buf: LiveBuffer<'_>) -> *mut Tree {
    buf.field_ptr(buf_marktree_offset())
}
fn has_marks(buf: LiveBuffer<'_>) -> bool {
    buf.read(buf_mark_count_offset()) != 0
}
fn namespaces(buf: LiveBuffer<'_>) -> *mut Map {
    buf.field_ptr(BUF_NAMESPACES)
}
fn lines(buf: LiveBuffer<'_>) -> *mut memline::Lines {
    buf.field_ptr(BUF_LINES)
}
/// The decoration of marktree `key`: the one bridge from storage's `DecorData` to `InlineData`.
pub fn decor(key: Key) -> InlineDecoration {
    // SAFETY: `marktree::DecorData` and `decoration::InlineData` have identical repr(C) layout.
    let data = unsafe { mem::transmute::<marktree::DecorData, decoration::InlineData>(key.decor) };
    InlineDecoration {
        ext: key.flags & DECOR_EXT != 0,
        data,
    }
}
fn pair(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}
fn push<T>(v: &mut NativeVec<T>, value: T) {
    // SAFETY: `v` is an exclusively borrowed `NativeVec<T>` backed by `xrealloc`.
    unsafe {
        if v.size == v.capacity {
            v.capacity = if v.capacity == 0 { 8 } else { v.capacity * 2 };
            v.items = allocation::reovim_xrealloc(v.items.cast(), v.capacity * mem::size_of::<T>())
                .cast();
        }
        v.items.add(v.size).write(value);
        v.size += 1;
    }
}
/// Where changes of the marks are noted for the undo of the current change, if there is one.
fn undo_objects(buf: LiveBuffer<'_>) -> Option<&mut Vec<UndoObject>> {
    // SAFETY: `LiveBuffer` guarantees `buf` is a live `buf_T` that owns the undo header.
    let header = unsafe { undo::reovim_undo_force_header(buf.as_ptr()).as_mut() };
    header.map(|header| &mut header.extmarks)
}
/// Moves marks with `splice` while the signs on the changed rows leave the sign-width histogram
/// (`before`) and come back at their new rows (`after`).
fn move_signs(
    buf: &mut LiveBufferMut<'_>,
    before: RangeInclusive<i32>,
    after: RangeInclusive<i32>,
    splice: impl FnOnce(),
) {
    let (first, last) = before.into_inner();
    decoration::buf_signcols_count_range(buf, first, last, SignRecount::Leave);
    splice();
    let (first, last) = after.into_inner();
    decoration::buf_signcols_count_range(buf, first, last, SignRecount::Enter);
}
fn build_extmark_flags(
    decor_flags: u16,
    right: bool,
    no_undo: bool,
    invalidate: bool,
    ext: bool,
) -> u16 {
    decor_flags
        | if right { RIGHT } else { 0 }
        | if no_undo { NO_UNDO } else { 0 }
        | if invalidate { INVALIDATE } else { 0 }
        | if ext { DECOR_EXT } else { 0 }
}

/// # Safety
/// Buffer, optional id/error and decoration obey the Native extmark-set contract.
pub unsafe extern "C" fn extmark_set(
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
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let initial = 0u32;
        let ns = maps::reovim_map_put_ref(
            namespaces(buf),
            ptr::addr_of!(ns_id).cast(),
            4,
            0,
            4,
            ptr::addr_of!(initial).cast(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
        .cast::<u32>();
        let mut id = if idp.is_null() { 0 } else { *idp };
        let flags = build_extmark_flags(decor_flags, right, no_undo, invalidate, d.ext);
        let mut revised = false;
        if id == 0 {
            *ns = (*ns).wrapping_add(1);
            id = *ns;
        } else {
            let mut itr = Iter::default();
            let old = marktree_lookup_ns(tree(buf), ns_id, id, false, &mut itr);
            if old.id != 0 {
                if old.flags & PAIRED != 0 || end_row > -1 {
                    extmark_del_id(b, ns_id, id);
                } else if old.pos == (Pos { row, col }) {
                    if old.flags & INVALID == 0 && old.flags & DECOR_MASK != 0 {
                        (*raw_key(&itr)).flags &= !EXTERNAL_MASK;
                        decoration::reovim_buf_decor_remove(b, row, row, col, decor(old), true);
                    }
                    (*raw_key(&itr)).flags |= flags;
                    (*raw_key(&itr)).decor =
                        mem::transmute::<decoration::InlineData, marktree::DecorData>(d.data);
                    marktree_revise_meta(&mut *tree(buf), &itr, old);
                    revised = true;
                } else {
                    marktree_del_itr(&mut *tree(buf), &mut itr, false);
                    if old.flags & INVALID == 0 {
                        decoration::reovim_buf_decor_remove(
                            b,
                            old.pos.row,
                            old.pos.row,
                            old.pos.col,
                            decor(old),
                            true,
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
            marktree_put(&mut *tree(buf), mark, end_row, end_col, end_right);
            crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
        }
        if decor_flags != 0 || d.ext {
            let end = if end_row > -1 { end_row } else { row };
            if d.ext {
                decoration::reovim_buf_put_decor(b, d, row, end);
            }
            decoration::reovim_decor_redraw(b, row, end, col, d);
        }
        if !idp.is_null() {
            *idp = id;
        }
    }
}
fn extmark_setraw(mut buf: LiveBufferMut<'_>, id: u64, row: i32, col: i32, invalid: bool) {
    let b = buf.as_ptr();
    let t = tree(buf.as_ref());
    let mut itr = Iter::default();
    // SAFETY: `LiveBufferMut` guarantees `buf` owns a live marktree `t`, and `id` comes from
    // this buffer's undo metadata.
    unsafe {
        let key = marktree_lookup(&mut *t, id, Some(&mut itr));
        let moving = key.pos != (Pos { row, col });
        if key.pos.row < 0 || (!moving && !invalid) {
            return;
        }
        if !invalid && key.flags & DECOR_MASK != 0 && key.pos.row != row {
            decoration::reovim_decor_redraw(b, key.pos.row, key.pos.row, key.pos.col, decor(key));
        }
        let mut altitr = itr;
        let alt = marktree_get_alt(&mut *t, key, Some(&mut altitr));
        let count_signs =
            !invalid && key.flags & (1 << 9) != 0 && buf.as_ref().read(buf_sign_auto_offset());
        if invalid {
            (*raw_key(&itr)).flags &= !INVALID;
            (*raw_key(&altitr)).flags &= !INVALID;
            if key.flags & END != 0 {
                marktree_revise_meta(&mut *t, &altitr, alt);
            } else {
                marktree_revise_meta(&mut *t, &itr, key);
            }
        }
        let mut move_mark = || {
            if moving {
                marktree_move(&mut *t, &mut itr, row, col);
            }
        };
        if count_signs {
            let last_line = buf.as_ref().line_count() - 1;
            let first = alt.pos.row.min(key.pos.row.min(row));
            let last = alt.pos.row.max(key.pos.row.max(row)).min(last_line);
            move_signs(&mut buf, first..=last, first..=last, move_mark);
        } else {
            move_mark();
        }
        if invalid {
            decoration::reovim_buf_put_decor(
                b,
                decor(key),
                row.min(alt.pos.row),
                row.max(alt.pos.row),
            );
        }
    }
}
/// # Safety
/// Buffer owns live extended-mark storage.
pub unsafe extern "C" fn extmark_del_id(b: *mut c_void, ns: u32, id: u32) -> bool {
    // SAFETY: Caller passes a live buffer `b` with initialized marktree storage.
    unsafe {
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let mut itr = Iter::default();
        let key = marktree_lookup_ns(tree(buf), ns, id, false, &mut itr);
        if key.id != 0 {
            extmark_del(buf, &mut itr, key, false);
        }
        key.id > 0
    }
}
/// # Safety
/// `itr` is positioned at the live mark `key` in the marktree of `buf`.
unsafe fn extmark_del(buf: LiveBuffer<'_>, itr: &mut Iter, mut key: Key, restore: bool) {
    debug_assert!(key.pos.row >= 0);
    let b = buf.as_ptr();
    let t = tree(buf);
    // SAFETY: `LiveBuffer` guarantees `buf` owns a live marktree `t`, and the caller positioned
    // `itr` at `key` within `t`.
    unsafe {
        let mut otherkey = key;
        let other = marktree_del_itr(&mut *t, itr, false);
        if other != 0 {
            otherkey = marktree_lookup(&mut *t, other, Some(&mut *itr));
            debug_assert!(otherkey.pos.row >= 0);
            marktree_del_itr(&mut *t, itr, false);
            if restore {
                marktree_itr_get(t, key.pos.row, key.pos.col, itr);
            }
        }
        if key.flags & DECOR_MASK != 0 {
            if key.flags & INVALID != 0 {
                decoration::reovim_decor_free(decor(key));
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
                );
            }
        }
        crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
    }
}
fn pos_past_upper(row: i32, col: i32, urow: i32, ucol: i32) -> bool {
    row > urow || (row == urow && col > ucol)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MarkKeyMeta {
    row: i32,
    col: i32,
    namespace: u32,
    flags: u16,
}

impl MarkKeyMeta {
    const fn from_key(key: &Key) -> Self {
        Self {
            row: key.pos.row,
            col: key.pos.col,
            namespace: key.namespace,
            flags: key.flags,
        }
    }
}

fn can_bulk_clear_key(key: MarkKeyMeta, ns: u32, all_ns: bool, urow: i32, ucol: i32) -> bool {
    !pos_past_upper(key.row, key.col, urow, ucol)
        && (all_ns || key.namespace == ns)
        && key.flags & DECOR_MASK == 0
}

/// # Safety
/// Buffer and inclusive range satisfy the Native clear contract.
pub unsafe extern "C" fn extmark_clear(
    b: *mut c_void,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
) -> bool {
    // SAFETY: Caller supplies a live buffer pointer with initialized namespaces and marktree.
    unsafe {
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let map = namespaces(buf);
        if (*map).set.hash.keys == 0 {
            return false;
        }
        let all = ns == 0;
        if !all && maps::reovim_mh_get_u32(ptr::addr_of!((*map).set), ns) == u32::MAX {
            return false;
        }
        let mut any = false;
        let mut cleared_all = lrow == 0 && lcol == 0;
        let mut itr = Iter::default();
        if cleared_all && (all || (*map).set.hash.keys == 1) {
            marktree_itr_get(tree(buf), 0, 0, &mut itr);
            let mut can_bulk_clear = true;
            let mut saw_any = false;
            loop {
                let key = marktree_itr_current(&itr);
                if key.pos.row < 0 {
                    break;
                }
                if !can_bulk_clear_key(MarkKeyMeta::from_key(&key), ns, all, urow, ucol) {
                    can_bulk_clear = false;
                    break;
                }
                saw_any = true;
                marktree_itr_next(tree(buf), &mut itr);
            }
            if can_bulk_clear {
                marktree::marktree_clear(&mut *tree(buf));
                maps::reovim_map_destroy(map);
                ptr::write_bytes(map, 0, 1);
                if saw_any {
                    crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
                }
                return saw_any;
            }
        }
        marktree_itr_get(tree(buf), lrow, lcol, &mut itr);
        loop {
            let key = marktree_itr_current(&itr);
            if key.pos.row < 0 || pos_past_upper(key.pos.row, key.pos.col, urow, ucol) {
                if key.pos.row >= 0 {
                    cleared_all = false;
                }
                break;
            }
            if key.namespace == ns || all {
                any = true;
                extmark_del(buf, &mut itr, key, true);
            } else {
                marktree_itr_next(tree(buf), &mut itr);
            }
        }
        if cleared_all {
            if all {
                maps::reovim_map_destroy(map);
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
                );
            }
        }
        if any {
            crate::decoration_lifecycle::reovim_decor_state_invalidate(b);
        }
        any
    }
}
fn push_mark_if_selected(array: &mut NativeVec<Pair>, ns: u32, filter: i32, mark: Pair) {
    if selected(mark.start, ns, filter) {
        push(array, mark);
    }
}
fn mark_matches_filter(
    mark_ns: u32,
    mark_flags: u16,
    ns: u32,
    filter: i32,
    decor_type_flags: impl FnOnce() -> u16,
) -> bool {
    if ns != u32::MAX && mark_ns != ns {
        return false;
    }
    if filter == 1 {
        return true;
    }
    mark_flags & DECOR_MASK != 0 && decor_type_flags() & filter as u16 != 0
}

fn selected(mark: Key, ns: u32, filter: i32) -> bool {
    mark_matches_filter(mark.namespace, mark.flags, ns, filter, || {
        // SAFETY: `mark` carries a valid decoration payload when `DECOR_MASK` bits are set.
        unsafe { decoration::reovim_decor_type_flags(decor(mark)) }
    })
}

fn extmark_get_bounds(
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    reverse: bool,
) -> ((i32, i32), (i32, i32)) {
    if reverse {
        ((urow, ucol), (lrow, lcol))
    } else {
        ((lrow, lcol), (urow, ucol))
    }
}

fn extmark_past_bound(pos: (i32, i32), last: (i32, i32), reverse: bool) -> bool {
    pos.0 < 0 || if reverse { pos < last } else { pos > last }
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
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let mut array = NativeVec {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut itr = Iter::default();
        let (first, last) = extmark_get_bounds(lrow, lcol, urow, ucol, reverse);
        if overlap {
            if !marktree_itr_get_overlap(tree(buf), lrow, lcol, &mut itr) {
                return array;
            }
            while (array.size as i64) < amount {
                let mut mark = Pair::default();
                if !marktree_itr_step_overlap(tree(buf), &mut itr, &mut mark) {
                    break;
                }
                push_mark_if_selected(&mut array, ns, filter, mark);
            }
        } else {
            marktree_itr_get_ext(
                &mut *tree(buf),
                Pos {
                    row: first.0,
                    col: first.1,
                },
                &mut itr,
                reverse,
                false,
                None,
                None,
            );
        }
        while (array.size as i64) < amount {
            let mark = marktree_itr_current(&itr);
            let pos = (mark.pos.row, mark.pos.col);
            if extmark_past_bound(pos, last, reverse) {
                break;
            }
            if mark.flags & END == 0 && selected(mark, ns, filter) {
                let end = marktree_get_alt(&mut *tree(buf), mark, None);
                push(&mut array, pair(mark, end));
            }
            if reverse {
                marktree_itr_prev(&mut itr);
            } else {
                marktree_itr_next(tree(buf), &mut itr);
            }
        }
        array
    }
}
/// # Safety
/// Buffer owns live extmarks.
pub unsafe extern "C" fn extmark_from_id(b: *mut c_void, ns: u32, id: u32) -> Pair {
    // SAFETY: Caller passes a live buffer `b` with initialized marktree storage.
    unsafe {
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let mark = marktree_lookup_ns(tree(buf), ns, id, false, ptr::null_mut());
        if mark.id == 0 {
            return pair(mark, mark);
        }
        debug_assert!(mark.pos.row >= 0);
        pair(mark, marktree_get_alt(&mut *tree(buf), mark, None))
    }
}
/// # Safety
/// Buffer exclusively owns the tree, decorations and namespace map.
pub unsafe extern "C" fn extmark_free_all(b: *mut c_void) {
    // SAFETY: Caller has exclusive teardown ownership of buffer `b` and its marktree/namespaces.
    unsafe {
        let mut buf = LiveBufferMut::from_raw(b).expect("non-null buffer");
        let t = tree(buf.as_ref());
        let mut itr = Iter::default();
        marktree_itr_get(t, 0, 0, &mut itr);
        loop {
            let key = marktree_itr_current(&itr);
            if key.pos.row < 0 {
                break;
            }
            if key.flags & (PAIRED | END) != (PAIRED | END) {
                decoration::reovim_decor_free(decor(key));
            }
            marktree_itr_next(t, &mut itr);
        }
        marktree::marktree_clear(&mut *t);
        buf.write(buf_sign_max_offset(), 0);
        buf.write(buf_sign_count_offset(), [0; SIGN_COUNT_LEN]);
        let map = namespaces(buf.as_ref());
        maps::reovim_map_destroy(map);
        ptr::write_bytes(map, 0, 1);
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpliceDeleteAction {
    SkipCopy,
    Copy,
    Stop,
}

fn classify_splice_delete_mark(
    row: i32,
    col: i32,
    right: bool,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
) -> SpliceDeleteAction {
    if row < 0 || row > urow {
        return SpliceDeleteAction::Stop;
    }
    if row == lrow && col - i32::from(!right) < lcol {
        return SpliceDeleteAction::SkipCopy;
    }
    if row == urow {
        if col > ucol + 1 {
            return SpliceDeleteAction::Stop;
        }
        if col + i32::from(right) > ucol {
            return SpliceDeleteAction::SkipCopy;
        }
    }
    SpliceDeleteAction::Copy
}

fn should_invalidate_on_splice_delete(
    mark_row: i32,
    mark_col: i32,
    end_row: i32,
    end_col: i32,
    paired: bool,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
) -> bool {
    if !paired {
        mark_row < urow
    } else {
        (mark_row > lrow || (mark_row == lrow && mark_col >= lcol))
            && (end_row < urow || (end_row == urow && end_col <= ucol))
    }
}

/// # Safety
/// Live buffer/range. The marks that lose their place are added to `kept`.
pub unsafe extern "C" fn extmark_splice_delete(
    b: *mut c_void,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    mut kept: Option<&mut Vec<UndoObject>>,
    only_copy: bool,
    op: i32,
) {
    // SAFETY: the iterator is default-initialized before marktree_itr_get fills it, and b is a live buffer per the caller contract.
    unsafe {
        let buf = LiveBuffer::from_raw(b).expect("non-null buffer");
        let mut itr = Iter::default();
        marktree_itr_get(tree(buf), lrow, lcol, &mut itr);
        loop {
            let mark = marktree_itr_current(&itr);
            let right = mark.flags & RIGHT != 0;
            let mut copy = match classify_splice_delete_mark(
                mark.pos.row,
                mark.pos.col,
                right,
                lrow,
                lcol,
                urow,
                ucol,
            ) {
                SpliceDeleteAction::Stop => break,
                SpliceDeleteAction::SkipCopy => false,
                SpliceDeleteAction::Copy => true,
            };
            let mut invalidated = false;
            if !only_copy
                && mark.flags & INVALID == 0
                && mark.flags & INVALIDATE != 0
                && mark.flags & END == 0
            {
                let mut enditr = itr;
                let end = marktree_get_altpos(&mut *tree(buf), mark, Some(&mut enditr));
                let paired = mark.flags & PAIRED != 0;
                if should_invalidate_on_splice_delete(
                    mark.pos.row,
                    mark.pos.col,
                    end.row,
                    end.col,
                    paired,
                    lrow,
                    lcol,
                    urow,
                    ucol,
                ) {
                    if mark.flags & NO_UNDO != 0 {
                        extmark_del(buf, &mut itr, mark, true);
                        continue;
                    }
                    copy = true;
                    invalidated = true;
                    (*raw_key(&itr)).flags |= INVALID;
                    (*raw_key(&enditr)).flags |= INVALID;
                    marktree::note_invalidated_mark();
                    marktree_revise_meta(&mut *tree(buf), &itr, mark);
                    decoration::reovim_buf_decor_remove(
                        b,
                        mark.pos.row,
                        end.row,
                        mark.pos.col,
                        decor(mark),
                        false,
                    );
                }
            }
            if copy
                && (only_copy || (op == 1 && mark.flags & NO_UNDO == 0))
                && let Some(kept) = &mut kept
            {
                kept.push(UndoObject::SavePos(SavePos {
                    mark: marktree::lookup_key(mark),
                    old_row: mark.pos.row,
                    old_col: mark.pos.col,
                    invalidated,
                }));
            }
            marktree_itr_next(tree(buf), &mut itr);
        }
    }
}
fn resolve_undo_splice(s: Splice, undoing: bool) -> (i32, i32, isize, i32, i32, isize) {
    if undoing {
        (
            s.new_row, s.new_col, s.new_byte, s.old_row, s.old_col, s.old_byte,
        )
    } else {
        (
            s.old_row, s.old_col, s.old_byte, s.new_row, s.new_col, s.new_byte,
        )
    }
}

fn resolve_undo_move(m: Move, undoing: bool) -> (i32, i32, isize, i32, i32, isize) {
    if undoing {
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
    }
}

/// Applies an extmark undo or redo record to the current buffer.
pub extern "C" fn extmark_apply_undo(info: UndoObject, undoing: bool) {
    // SAFETY: `curbuf` is a live buffer on the main editor thread and `info` is a tagged undo
    // record containing only integer coordinates and mark IDs.
    unsafe {
        let apply_splice = |s: Splice| {
            let (old_row, old_col, old_byte, new_row, new_col, new_byte) =
                resolve_undo_splice(s, undoing);
            let mut buf = LiveBufferMut::from_raw(*current_buf()).expect("non-null buffer");
            extmark_splice_impl(
                &mut buf,
                Splice {
                    start_row: s.start_row,
                    start_col: s.start_col,
                    old_row,
                    old_col,
                    new_row,
                    new_col,
                    start_byte: s.start_byte,
                    old_byte,
                    new_byte,
                },
                2,
            );
        };
        match info {
            UndoObject::Splice(s) => apply_splice(s),
            // Nobody listens, or its size would have been counted.
            UndoObject::LineSplice(s) => apply_splice(s.counted(0)),
            UndoObject::SavePos(p) => {
                if undoing && p.old_row >= 0 {
                    let buf = LiveBufferMut::from_raw(*current_buf()).expect("non-null buffer");
                    extmark_setraw(buf, p.mark, p.old_row, p.old_col, p.invalidated);
                }
            }
            UndoObject::Move(m) => {
                let (start_row, start_col, start_byte, new_row, new_col, new_byte) =
                    resolve_undo_move(m, undoing);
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
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AdjustRows {
    old_row: i32,
    new_row: i32,
    uses_deleted_bytes: bool,
}

fn compute_adjust_rows(line1: i32, line2: i32, amount: i32, after: i32) -> AdjustRows {
    if amount == i32::MAX {
        let old = line2 - line1 + 1;
        AdjustRows {
            old_row: old,
            new_row: after + old,
            uses_deleted_bytes: true,
        }
    } else {
        debug_assert!(line2 == i32::MAX);
        AdjustRows {
            old_row: 0,
            new_row: amount,
            uses_deleted_bytes: false,
        }
    }
}

/// # Safety
/// Buffer and line-edit coordinates obey the Native adjust contract.
pub unsafe extern "C" fn extmark_adjust(
    b: *mut c_void,
    line1: i32,
    line2: i32,
    amount: i32,
    after: i32,
    op: i32,
) {
    // SAFETY: Caller provides a live buffer `b` and valid 1-based line adjustment coordinates.
    unsafe {
        if reovim_base::editor_globals::curbuf_splice_pending() != 0 {
            return;
        }
        let mut buf = LiveBufferMut::from_raw(b).expect("non-null buffer");
        let start = memline::reovim_ml_find_offset(b, line1, ptr::null_mut(), true) as isize;
        let rows = compute_adjust_rows(line1, line2, amount, after);
        let (old_byte, uncounted) = if rows.uses_deleted_bytes {
            memline::deleted_bytes(buf.as_ref(), DeletedText::Extmarks)
        } else {
            (0, Replacements::default())
        };
        let new_byte = if rows.new_row > 0 {
            memline::reovim_ml_find_offset(b, line1 + rows.new_row, ptr::null_mut(), true) as isize
                - start
        } else {
            0
        };
        extmark_splice_impl(
            &mut buf,
            Splice {
                start_row: line1 - 1,
                start_col: 0,
                old_row: rows.old_row,
                old_col: 0,
                new_row: rows.new_row,
                new_col: 0,
                start_byte: start,
                old_byte: old_byte as isize,
                new_byte,
            },
            op,
        );
        if op == 1
            && !uncounted.is_empty()
            && let Some(splice) = undo_objects(buf.as_ref()).and_then(|objects| objects.last_mut())
        {
            splice.leave_open(uncounted);
        }
    }
}
/// # Safety
/// Buffer and byte extents obey the Native splice contract.
pub unsafe extern "C" fn extmark_splice(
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
        let mut buf = LiveBufferMut::from_raw(b).expect("non-null buffer");
        let offset = memline::ml_line_start(&mut buf, row + 1);
        extmark_splice_impl(
            &mut buf,
            Splice {
                start_row: row,
                start_col: col,
                old_row,
                old_col,
                new_row,
                new_col,
                start_byte: (offset + col) as isize,
                old_byte,
                new_byte,
            },
            op,
        );
    }
}
fn try_merge_single_line_splice(
    s: &mut Splice,
    row: i32,
    col: i32,
    byte: isize,
    old_col: i32,
    old_byte: isize,
    new_col: i32,
    new_byte: isize,
) -> bool {
    if s.start_row != row || s.old_row != 0 || s.new_row != 0 {
        return false;
    }
    if old_col == 0 && col >= s.start_col && col <= s.start_col + s.new_col {
        s.new_col += new_col;
        s.new_byte += new_byte;
        true
    } else if new_col == 0 && col == s.start_col + s.new_col {
        s.old_col += old_col;
        s.old_byte += old_byte;
        true
    } else if new_col == 0 && col + old_col == s.start_col {
        s.start_col = col;
        s.start_byte = byte;
        s.old_col += old_col;
        s.old_byte += old_byte;
        true
    } else {
        false
    }
}

fn extmark_splice_impl(buf: &mut LiveBufferMut<'_>, splice: Splice, op: i32) {
    let b = buf.as_ptr();
    let Splice {
        start_row: row,
        start_col: col,
        old_row,
        old_col,
        new_row,
        new_col,
        start_byte: byte,
        old_byte,
        new_byte,
    } = splice;
    buf.update(buf_fields::DELETED, |deleted| {
        deleted.restart(DeletedText::Extmarks)
    });
    // SAFETY: `LiveBufferMut` guarantees `buf` is a live buffer with initialized marktree storage.
    unsafe {
        crate::storage::updates::reovim_update_splice(
            b, row, col, byte, old_row, old_col, old_byte, new_row, new_col, new_byte,
        );
        let t = tree(buf.as_ref());
        let has_marks = has_marks(buf.as_ref());
        let deletes = old_row > 0 || old_col > 0;
        // Deleted text takes an undo header, and with it an undo number, marks or not (#600).
        let kept = if deletes {
            undo_objects(buf.as_ref())
        } else {
            None
        };
        if has_marks {
            if deletes {
                let end_row = row + old_row;
                let end_col = if old_row != 0 { 0 } else { col } + old_col;
                extmark_splice_delete(b, row, col, end_row, end_col, kept, false, op);
            }
            let do_splice = || {
                marktree_splice(&mut *t, row, col, old_row, old_col, new_row, new_col);
            };
            if old_row > 0 || new_row > 0 {
                let count = buf.as_ref().line_count();
                let previous = match buf.as_ref().read(buf_fields::PREV_LINE_COUNT) {
                    previous if previous > 0 => previous,
                    _ => count,
                };
                buf.write(buf_fields::PREV_LINE_COUNT, 0);
                let before = row..=(previous - 1).min(row + old_row);
                let after = row..=(count - 1).min(row + new_row);
                move_signs(buf, before, after, do_splice);
            } else {
                do_splice();
            }
        } else if old_row > 0 || new_row > 0 {
            buf.write(buf_fields::PREV_LINE_COUNT, 0);
        }
    }
    if op != 1 {
        return;
    }
    let Some(objects) = undo_objects(buf.as_ref()) else {
        return;
    };
    if old_row == 0
        && new_row == 0
        && let Some(UndoObject::Splice(last)) = objects.last_mut()
        && try_merge_single_line_splice(last, row, col, byte, old_col, old_byte, new_col, new_byte)
    {
        return;
    }
    objects.push(UndoObject::Splice(splice));
}
/// # Safety
/// Buffer and columns obey the Native column-splice contract.
pub unsafe extern "C" fn extmark_splice_cols(
    b: *mut c_void,
    row: i32,
    col: i32,
    old_col: i32,
    new_col: i32,
    op: i32,
) {
    // SAFETY: Caller passes a live buffer and valid single-line column splice bounds.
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
/// Each of the `count` bytes from `col` on in line `row` of the current buffer was replaced by one
/// byte, from left to right. Marks, listeners and the undo records get what one
/// [`extmark_splice_cols`] per byte gives them; the start of the line is looked up once.
pub fn extmark_replace_bytes(row: i32, col: i32, count: i32) {
    let Some(mut buf) = reovim_base::live_state::current_buffer_mut() else {
        return;
    };
    if count <= 0 {
        return;
    }
    let start = memline::ml_line_start(&mut buf, row + 1);
    let splices = (col..col.saturating_add(count)).map(|col| Splice {
        start_row: row,
        start_col: col,
        old_row: 0,
        old_col: 1,
        new_row: 0,
        new_col: 1,
        start_byte: (start + col) as isize,
        old_byte: 1,
        new_byte: 1,
    });
    if buf.as_ref().updates_active() || has_marks(buf.as_ref()) {
        splices.for_each(|splice| extmark_splice_impl(&mut buf, splice, 1));
        return;
    }
    buf.update(buf_fields::DELETED, |deleted| {
        deleted.restart(DeletedText::Extmarks)
    });
    // A splice that takes a byte and gives a byte never merges with the one before.
    if let Some(objects) = undo_objects(buf.as_ref()) {
        objects.extend(splices.map(UndoObject::Splice));
    }
}
/// # Safety
/// Buffer, moved range and callback lifetimes obey the Native move contract.
pub unsafe extern "C" fn extmark_move_region(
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
    // SAFETY: b is a live buffer per the caller contract.
    unsafe {
        let mut buf = LiveBufferMut::from_raw(b).expect("non-null buffer");
        buf.update(buf_fields::DELETED, |deleted| {
            deleted.restart(DeletedText::Extmarks)
        });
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
        );
        let row1 = row.min(new_row);
        let row2 = row.max(new_row) + extent_row;
        let t = tree(buf.as_ref());
        move_signs(&mut buf, row1..=row2, row1..=row2, || {
            marktree_move_region(&mut *t, row, col, extent_row, extent_col, new_row, new_col);
        });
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
        );
        if op == 1
            && let Some(objects) = undo_objects(buf.as_ref())
        {
            objects.push(UndoObject::Move(Move {
                start_row: row,
                start_col: col,
                extent_row,
                extent_col,
                new_row,
                new_col,
                start_byte: byte,
                extent_byte,
                new_byte,
            }));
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
        assert_eq!(size_of::<NativeVec<Pair>>(), 3 * size_of::<usize>());
    }

    #[test]
    fn pos_past_upper_and_bulk_clear_key_respect_bounds_and_decor_flags() {
        let plain_key = MarkKeyMeta {
            row: 3,
            col: 4,
            namespace: 2,
            flags: 0,
        };
        assert!(!pos_past_upper(3, 4, 3, 4));
        assert!(pos_past_upper(3, 5, 3, 4));
        assert!(pos_past_upper(4, 0, 3, 4));

        assert!(can_bulk_clear_key(plain_key, 2, false, 3, 4));
        assert!(!can_bulk_clear_key(plain_key, 3, false, 3, 4));
        assert!(can_bulk_clear_key(plain_key, 3, true, 3, 4));
        assert!(!can_bulk_clear_key(plain_key, 2, false, 3, 3));

        let decor_key = MarkKeyMeta {
            flags: DECOR_EXT,
            ..plain_key
        };
        assert!(!can_bulk_clear_key(decor_key, 2, true, 10, 10));
    }

    #[test]
    fn mark_matches_filter_and_bounds_work_in_both_directions() {
        assert!(mark_matches_filter(5, 0, u32::MAX, 1, || 0));
        assert!(!mark_matches_filter(5, 0, 4, 1, || 0));
        assert!(!mark_matches_filter(5, 0, 5, 2, || 2));
        assert!(mark_matches_filter(5, DECOR_EXT, 5, 2, || 2 | 4));
        assert!(!mark_matches_filter(5, DECOR_EXT, 5, 2, || 4));

        assert_eq!(extmark_get_bounds(1, 2, 5, 6, false), ((1, 2), (5, 6)));
        assert_eq!(extmark_get_bounds(1, 2, 5, 6, true), ((5, 6), (1, 2)));
        assert!(extmark_past_bound((-1, 0), (5, 6), false));
        assert!(extmark_past_bound((5, 7), (5, 6), false));
        assert!(!extmark_past_bound((5, 6), (5, 6), false));
        assert!(extmark_past_bound((1, 1), (1, 2), true));
        assert!(!extmark_past_bound((1, 2), (1, 2), true));
    }

    #[test]
    fn compute_adjust_rows_handles_delete_and_insert_cases() {
        assert_eq!(
            compute_adjust_rows(3, 5, i32::MAX, -2),
            AdjustRows {
                old_row: 3,
                new_row: 1,
                uses_deleted_bytes: true,
            }
        );
        assert_eq!(
            compute_adjust_rows(4, i32::MAX, 2, 0),
            AdjustRows {
                old_row: 0,
                new_row: 2,
                uses_deleted_bytes: false,
            }
        );
    }

    #[test]
    fn build_extmark_flags_sets_requested_bits() {
        assert_eq!(build_extmark_flags(0, false, false, false, false), 0);
        assert_eq!(
            build_extmark_flags(0x0200, true, true, true, true),
            0x0200 | RIGHT | NO_UNDO | INVALIDATE | DECOR_EXT
        );
    }

    #[test]
    fn splice_delete_classification_and_invalidation_match_gravity_and_bounds() {
        assert_eq!(
            classify_splice_delete_mark(-1, 0, false, 1, 2, 3, 4),
            SpliceDeleteAction::Stop
        );
        assert_eq!(
            classify_splice_delete_mark(4, 0, false, 1, 2, 3, 4),
            SpliceDeleteAction::Stop
        );
        assert_eq!(
            classify_splice_delete_mark(1, 2, false, 1, 2, 3, 4),
            SpliceDeleteAction::SkipCopy
        );
        assert_eq!(
            classify_splice_delete_mark(1, 2, true, 1, 2, 3, 4),
            SpliceDeleteAction::Copy
        );
        assert_eq!(
            classify_splice_delete_mark(3, 6, false, 1, 2, 3, 4),
            SpliceDeleteAction::Stop
        );
        assert_eq!(
            classify_splice_delete_mark(3, 4, true, 1, 2, 3, 4),
            SpliceDeleteAction::SkipCopy
        );
        assert_eq!(
            classify_splice_delete_mark(3, 4, false, 1, 2, 3, 4),
            SpliceDeleteAction::Copy
        );

        assert!(should_invalidate_on_splice_delete(
            1, 0, 1, 0, false, 1, 0, 2, 0
        ));
        assert!(!should_invalidate_on_splice_delete(
            2, 0, 2, 0, false, 1, 0, 2, 0
        ));
        assert!(should_invalidate_on_splice_delete(
            1, 2, 3, 4, true, 1, 2, 3, 4
        ));
        assert!(!should_invalidate_on_splice_delete(
            1, 1, 3, 4, true, 1, 2, 3, 4
        ));
        assert!(!should_invalidate_on_splice_delete(
            1, 2, 3, 5, true, 1, 2, 3, 4
        ));
    }

    #[test]
    fn try_merge_single_line_splice_handles_insert_forward_and_backward_delete() {
        let mut s = Splice {
            start_row: 2,
            start_col: 5,
            old_row: 0,
            old_col: 0,
            new_row: 0,
            new_col: 3,
            start_byte: 25,
            old_byte: 0,
            new_byte: 3,
        };
        assert!(try_merge_single_line_splice(&mut s, 2, 8, 28, 0, 0, 2, 2));
        assert_eq!((s.new_col, s.new_byte), (5, 5));

        assert!(try_merge_single_line_splice(&mut s, 2, 10, 30, 1, 1, 0, 0));
        assert_eq!((s.old_col, s.old_byte), (1, 1));

        assert!(try_merge_single_line_splice(&mut s, 2, 3, 23, 2, 2, 0, 0));
        assert_eq!(
            (s.start_col, s.start_byte, s.old_col, s.old_byte),
            (3, 23, 3, 3)
        );

        assert!(!try_merge_single_line_splice(&mut s, 4, 3, 43, 0, 0, 1, 1));
    }

    #[test]
    fn resolve_undo_splice_and_move_flip_direction_on_undo() {
        let s = Splice {
            start_row: 1,
            start_col: 2,
            old_row: 3,
            old_col: 4,
            new_row: 5,
            new_col: 6,
            start_byte: 10,
            old_byte: 30,
            new_byte: 50,
        };
        assert_eq!(resolve_undo_splice(s, false), (3, 4, 30, 5, 6, 50));
        assert_eq!(resolve_undo_splice(s, true), (5, 6, 50, 3, 4, 30));

        let m = Move {
            start_row: 1,
            start_col: 2,
            extent_row: 0,
            extent_col: 3,
            new_row: 4,
            new_col: 5,
            start_byte: 10,
            extent_byte: 3,
            new_byte: 40,
        };
        assert_eq!(resolve_undo_move(m, false), (1, 2, 10, 4, 5, 40));
        assert_eq!(resolve_undo_move(m, true), (4, 5, 40, 1, 2, 10));
    }
}
