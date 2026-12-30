//! Extended marks: they are set, moved with the text and deleted here, with their decorations and undo.
#![allow(clippy::too_many_arguments)] // Original Native entry-point contracts.
use crate::{
    decoration::{self, InlineDecoration, SignRecount},
    decoration_lifecycle::decor_state_invalidate,
    marktree::{
        self, END, INVALID, Iter, Key, PAIRED, Pair, Pos, RIGHT, Tree, invalid_key, iterator::*,
        mutation::*,
    },
    storage::{
        large_file::Replacements,
        memline, undo,
        updates::{OldBytes, send_splice},
    },
};
use core::{mem, ops::RangeInclusive};
use reovim_base::buffer_store::Extmarks;
use reovim_base::deleted_text::DeletedText;
use reovim_base::typed_refs::buf;
use reovim_state::typed_refs::{BufferTag, Field, LiveBuffer, LiveBufferMut, buf as buf_fields};
pub use reovim_storage::undo::extmark::{Extent, Move, SavePos, Splice, UndoObject};
/// `sizeof(((buf_T *)0)->b_signcols.count) / sizeof(int)`
const SIGN_COUNT_LEN: usize = 9;
const NO_UNDO: u16 = 1 << 4;
const INVALIDATE: u16 = 1 << 5;
const DECOR_EXT: u16 = 1 << 7;
const DECOR_MASK: u16 = 0x1f80;
const EXTERNAL_MASK: u16 = DECOR_MASK | NO_UNDO | INVALIDATE | INVALID | (1 << 13);
#[inline]
fn buf_sign_max_offset() -> Field<BufferTag, i32> {
    buf::SIGN_MAX
}
#[inline]
fn buf_sign_count_offset() -> Field<BufferTag, [i32; SIGN_COUNT_LEN]> {
    buf::SIGN_COUNT
}
#[inline]
fn buf_sign_auto_offset() -> Field<BufferTag, bool> {
    buf::SIGN_AUTO
}
/// Runs `access` on the mark tree of `buf`; it must not call anything that looks at the marks.
#[inline]
fn with_tree<R>(buf: &mut LiveBufferMut<'_>, access: impl FnOnce(&mut Tree) -> R) -> R {
    buf.with_extmarks_mut(|marks| access(&mut marks.tree))
}
/// Whether marks of namespace `ns` were set in `buf` since the namespace was cleared there.
pub fn has_namespace(buf: LiveBuffer<'_>, ns: u32) -> bool {
    buf.with_extmarks(|marks| marks.namespaces.contains_key(&ns))
}
fn pair(start: Key, end: Key) -> Pair {
    Pair {
        start,
        end: end.pos,
        end_right: end.flags & RIGHT != 0,
    }
}
/// Moves marks with `splice` while the signs on the changed rows leave the sign-width histogram
/// (`before`) and come back at their new rows (`after`).
fn move_signs(
    buf: &mut LiveBufferMut<'_>,
    before: RangeInclusive<i32>,
    after: RangeInclusive<i32>,
    splice: impl FnOnce(&mut Tree),
) {
    let (first, last) = before.into_inner();
    decoration::buf_signcols_count_range(buf, first, last, SignRecount::Leave);
    with_tree(buf, splice);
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

/// What [`extmark_set`] puts into a buffer.
pub struct NewMark {
    /// Row and column, from 0.
    pub start: (i32, i32),
    pub end: Option<(i32, i32)>,
    pub decor: InlineDecoration,
    pub decor_flags: u16,
    pub right: bool,
    pub end_right: bool,
    pub no_undo: bool,
    pub invalidate: bool,
}
/// Sets mark `id` of namespace `ns_id`, or a new one when `id` is 0. Returns the id of the mark.
pub fn extmark_set(buf: &mut LiveBufferMut<'_>, ns_id: u32, mut id: u32, mark: &NewMark) -> u32 {
    let (row, col) = mark.start;
    let d = mark.decor;
    let flags = build_extmark_flags(
        mark.decor_flags,
        mark.right,
        mark.no_undo,
        mark.invalidate,
        d.is_ext(),
    );
    let mut revised = false;
    let mut itr = Iter::default();
    let old = buf.with_extmarks_mut(|marks| {
        let highest = marks.namespaces.entry(ns_id).or_insert(0);
        if id == 0 {
            *highest = highest.wrapping_add(1);
            id = *highest;
            return invalid_key();
        }
        let old = lookup_ns(&marks.tree, ns_id, id, false, Some(&mut itr));
        if old.id == 0 {
            *highest = id.max(*highest);
        }
        old
    });
    if old.id != 0 {
        let valid = old.flags & INVALID == 0;
        if old.flags & PAIRED != 0 || mark.end.is_some() {
            extmark_del_id(buf, ns_id, id);
        } else if old.pos == (Pos { row, col }) {
            if valid && old.flags & DECOR_MASK != 0 {
                with_tree(buf, |tree| {
                    change_flags(tree, &itr, |flags| flags & !EXTERNAL_MASK);
                });
                decoration::buf_decor_remove(buf, row, row, col, old.decor, true);
            }
            with_tree(buf, |tree| {
                change_flags(tree, &itr, |old| old | flags);
                set_decor(tree, &itr, d);
                marktree_revise_meta(tree, &itr, &old);
            });
            revised = true;
        } else {
            with_tree(buf, |tree| marktree_del_itr(tree, &mut itr));
            if valid {
                let Pos { row, col } = old.pos;
                decoration::buf_decor_remove(buf, row, row, col, old.decor, true);
            }
        }
    }
    if !revised {
        let key = Key {
            pos: Pos { row, col },
            namespace: ns_id,
            id,
            flags,
            decor: d,
        };
        let (end_row, end_col) = mark.end.unwrap_or((-1, -1));
        with_tree(buf, |tree| {
            marktree_put(tree, key, end_row, end_col, mark.end_right);
        });
        decor_state_invalidate(buf.as_ref());
    }
    if mark.decor_flags != 0 || d.is_ext() {
        let end = mark.end.map_or(row, |(end_row, _)| end_row);
        if d.is_ext() {
            decoration::buf_put_decor(buf, d, row, end);
        }
        decoration::decor_redraw(buf.as_ref(), row, end, col, d);
    }
    id
}
fn extmark_setraw(buf: &mut LiveBufferMut<'_>, id: u64, row: i32, col: i32, invalid: bool) {
    let mut itr = Iter::default();
    let key = with_tree(buf, |tree| marktree_lookup(tree, id, Some(&mut itr)));
    let moving = key.pos != (Pos { row, col });
    if key.pos.row < 0 || (!moving && !invalid) {
        return;
    }
    if !invalid && key.flags & DECOR_MASK != 0 && key.pos.row != row {
        let Pos { row, col } = key.pos;
        decoration::decor_redraw(buf.as_ref(), row, row, col, key.decor);
    }
    let count_signs =
        !invalid && key.flags & (1 << 9) != 0 && buf.as_ref().read(buf_sign_auto_offset());
    if !invalid && !count_signs {
        with_tree(buf, |tree| marktree_move(tree, &mut itr, row, col));
        return;
    }
    let mut altitr = itr;
    let alt = with_tree(buf, |tree| marktree_get_alt(tree, &key, Some(&mut altitr)));
    if invalid {
        with_tree(buf, |tree| {
            change_flags(tree, &itr, |flags| flags & !INVALID);
            change_flags(tree, &altitr, |flags| flags & !INVALID);
            if key.flags & END != 0 {
                marktree_revise_meta(tree, &altitr, &alt);
            } else {
                marktree_revise_meta(tree, &itr, &key);
            }
        });
    }
    let move_mark = |tree: &mut Tree| {
        if moving {
            marktree_move(tree, &mut itr, row, col);
        }
    };
    if count_signs {
        let last_line = buf.as_ref().line_count() - 1;
        let first = alt.pos.row.min(key.pos.row.min(row));
        let last = alt.pos.row.max(key.pos.row.max(row)).min(last_line);
        move_signs(buf, first..=last, first..=last, move_mark);
    } else {
        with_tree(buf, move_mark);
    }
    if invalid {
        let (first, last) = (row.min(alt.pos.row), row.max(alt.pos.row));
        decoration::buf_put_decor(buf, key.decor, first, last);
    }
}
/// Deletes mark `id` of namespace `ns` with its decoration; false when there is none.
pub fn extmark_del_id(buf: &mut LiveBufferMut<'_>, ns: u32, id: u32) -> bool {
    let mut itr = Iter::default();
    let gone = with_tree(buf, |tree| {
        let key = lookup_ns(tree, ns, id, false, Some(&mut itr));
        (key.id != 0).then(|| (key, take_mark(tree, &mut itr, &key, false)))
    });
    let Some((key, other)) = gone else {
        return false;
    };
    mark_is_gone(buf, key, other);
    true
}
/// Deletes the mark `key`, at which `itr` stands in the tree of `buf`.
fn extmark_del(buf: &mut LiveBufferMut<'_>, itr: &mut Iter, key: Key, restore: bool) {
    let other = with_tree(buf, |tree| take_mark(tree, itr, &key, restore));
    mark_is_gone(buf, key, other);
}
/// Takes the mark `key`, at which `itr` stands, out of `tree`: its other end, or itself without one.
/// With `restore` `itr` is then at the first mark from the position of `key` on.
fn take_mark(tree: &mut Tree, itr: &mut Iter, key: &Key, restore: bool) -> Key {
    debug_assert!(key.pos.row >= 0);
    let other = if let Some(other) = del_pair_in_leaf(tree, itr) {
        other
    } else {
        let id = marktree_del_itr(tree, itr);
        if id == 0 {
            return *key;
        }
        let other = marktree_lookup(tree, id, Some(itr));
        debug_assert!(other.pos.row >= 0);
        marktree_del_itr(tree, itr);
        other
    };
    if restore {
        itr_get(tree, key.pos.row, key.pos.col, itr);
    }
    other
}
/// Frees the decoration of the deleted mark `key`, whose other end was `otherkey`.
fn mark_is_gone(buf: &mut LiveBufferMut<'_>, mut key: Key, mut otherkey: Key) {
    if key.flags & DECOR_MASK != 0 {
        if key.flags & INVALID != 0 {
            decoration::decor_free(key.decor);
        } else {
            if key.flags & END != 0 {
                mem::swap(&mut key, &mut otherkey);
            }
            let Pos { row, col } = key.pos;
            decoration::buf_decor_remove(buf, row, otherkey.pos.row, col, key.decor, true);
        }
    }
    decor_state_invalidate(buf.as_ref());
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

/// Deletes the marks of namespace `ns`, or of all when it is 0, from `(lrow, lcol)` up to and with
/// `(urow, ucol)`. Returns whether there was one.
pub fn extmark_clear(
    buf: &mut LiveBufferMut<'_>,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
) -> bool {
    let all = ns == 0;
    let only_namespace = buf.as_ref().with_extmarks(|marks| {
        (all && !marks.namespaces.is_empty() || marks.namespaces.contains_key(&ns))
            .then_some(marks.namespaces.len() == 1)
    });
    let Some(only_namespace) = only_namespace else {
        return false;
    };
    let mut any = false;
    let mut cleared_all = lrow == 0 && lcol == 0;
    let mut itr = Iter::default();
    if cleared_all && (all || only_namespace) {
        // Whether there was a mark, if none stands in the way of dropping all of them at once.
        let saw_any = buf.with_extmarks_mut(|marks| {
            let mut saw_any = false;
            itr_get(&marks.tree, 0, 0, &mut itr);
            loop {
                let key = itr_current(&marks.tree, &itr);
                if key.pos.row < 0 {
                    break;
                }
                if !can_bulk_clear_key(MarkKeyMeta::from_key(&key), ns, all, urow, ucol) {
                    return None;
                }
                saw_any = true;
                itr_next(&marks.tree, &mut itr);
            }
            *marks = Extmarks::default();
            Some(saw_any)
        });
        if let Some(saw_any) = saw_any {
            if saw_any {
                decor_state_invalidate(buf.as_ref());
            }
            return saw_any;
        }
    }
    with_tree(buf, |tree| itr_get(tree, lrow, lcol, &mut itr));
    loop {
        // The next mark to delete, or the first one behind the text.
        let key = with_tree(buf, |tree| {
            loop {
                let key = itr_current(tree, &itr);
                if all
                    || key.namespace == ns
                    || key.pos.row < 0
                    || pos_past_upper(key.pos.row, key.pos.col, urow, ucol)
                {
                    break key;
                }
                itr_next(tree, &mut itr);
            }
        });
        if key.pos.row < 0 || pos_past_upper(key.pos.row, key.pos.col, urow, ucol) {
            if key.pos.row >= 0 {
                cleared_all = false;
            }
            break;
        }
        any = true;
        extmark_del(buf, &mut itr, key, true);
    }
    if cleared_all {
        buf.with_extmarks_mut(|marks| {
            if all {
                marks.namespaces.clear();
            } else {
                marks.namespaces.remove(&ns);
            }
        });
    }
    if any {
        decor_state_invalidate(buf.as_ref());
    }
    any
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

fn selected(mark: &Key, ns: u32, filter: i32) -> bool {
    mark_matches_filter(mark.namespace, mark.flags, ns, filter, || {
        decoration::decor_type_flags(mark.decor)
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

/// The marks between two positions, at most `amount` of them, from the last one when `reverse` is set.
/// Without `ends` each has its start as its end.
pub fn extmark_get(
    buf: LiveBuffer<'_>,
    ns: u32,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    amount: i64,
    filter: i32,
    overlap: bool,
    reverse: bool,
    ends: bool,
) -> Vec<Pair> {
    buf.with_extmarks(|marks| {
        marks_between(
            &marks.tree,
            ns,
            extmark_get_bounds(lrow, lcol, urow, ucol, reverse),
            amount,
            filter,
            overlap,
            reverse,
            ends,
        )
    })
}
fn marks_between(
    tree: &Tree,
    ns: u32,
    (first, last): ((i32, i32), (i32, i32)),
    amount: i64,
    filter: i32,
    overlap: bool,
    reverse: bool,
    ends: bool,
) -> Vec<Pair> {
    let mut found = Vec::new();
    let mut itr = Iter::default();
    if overlap {
        let (row, col) = if reverse { last } else { first };
        if !itr_get_overlap(tree, row, col, &mut itr) {
            return found;
        }
        while (found.len() as i64) < amount {
            let mut mark = Pair::default();
            if !itr_step_overlap(tree, &mut itr, &mut mark) {
                break;
            }
            if selected(&mark.start, ns, filter) {
                found.push(mark);
            }
        }
    } else {
        let first = Pos {
            row: first.0,
            col: first.1,
        };
        marktree_itr_get_ext(tree, first, &mut itr, reverse, false, None, None);
    }
    while (found.len() as i64) < amount {
        let Some((key, pos)) = itr_key(tree, &itr) else {
            break;
        };
        if extmark_past_bound((pos.row, pos.col), last, reverse) {
            break;
        }
        if key.flags & END == 0 && selected(key, ns, filter) {
            let mark = Key { pos, ..*key };
            let end = ends.then(|| itr_alt(tree, &itr)).flatten();
            found.push(pair(mark, end.unwrap_or(mark)));
        }
        if reverse {
            marktree_itr_prev(tree, &mut itr);
        } else {
            itr_next(tree, &mut itr);
        }
    }
    found
}
/// Mark `id` of namespace `ns`; its row is -1 when there is none. Without `ends` its end is its start.
pub fn extmark_from_id(buf: LiveBuffer<'_>, ns: u32, id: u32, ends: bool) -> Pair {
    buf.with_extmarks(|marks| {
        let mark = lookup_ns(&marks.tree, ns, id, false, None);
        if mark.id == 0 || !ends {
            return pair(mark, mark);
        }
        debug_assert!(mark.pos.row >= 0);
        pair(mark, marktree_get_alt(&marks.tree, &mark, None))
    })
}
/// Drops all marks of `buf` with their decorations and its namespaces.
pub fn extmark_free_all(buf: &mut LiveBufferMut<'_>) {
    // Out of the buffer first: a decoration that goes looks at nothing in it.
    let Extmarks { tree, .. } = buf.with_extmarks_mut(core::mem::take);
    let mut itr = Iter::default();
    itr_get(&tree, 0, 0, &mut itr);
    loop {
        let key = itr_current(&tree, &itr);
        if key.pos.row < 0 {
            break;
        }
        if key.flags & (PAIRED | END) != (PAIRED | END) {
            decoration::decor_free(key.decor);
        }
        itr_next(&tree, &mut itr);
    }
    buf.write(buf_sign_max_offset(), 0);
    buf.write(buf_sign_count_offset(), [0; SIGN_COUNT_LEN]);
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

/// Handles the marks in text that goes away. Those that lose their place are added to `kept`.
pub fn extmark_splice_delete(
    buf: &mut LiveBufferMut<'_>,
    lrow: i32,
    lcol: i32,
    urow: i32,
    ucol: i32,
    kept: &mut Vec<UndoObject>,
    only_copy: bool,
    op: i32,
) {
    let record = only_copy || op == 1;
    let mut itr = Iter::default();
    with_tree(buf, |tree| itr_get(tree, lrow, lcol, &mut itr));
    loop {
        // Goes on to the next mark that is lost with its text, which the buffer has to hear of.
        let lost = with_tree(buf, |tree| {
            while let Some((mark, pos)) = itr_key(tree, &itr) {
                let (flags, right) = (mark.flags, mark.flags & RIGHT != 0);
                let copy = match classify_splice_delete_mark(
                    pos.row, pos.col, right, lrow, lcol, urow, ucol,
                ) {
                    SpliceDeleteAction::Stop => return None,
                    SpliceDeleteAction::SkipCopy => false,
                    SpliceDeleteAction::Copy => true,
                };
                let mut keep = |invalidated| {
                    if record && (only_copy || flags & NO_UNDO == 0) {
                        kept.push(UndoObject::SavePos(SavePos {
                            mark: marktree::lookup_key(mark),
                            old_row: pos.row,
                            old_col: pos.col,
                            invalidated,
                        }));
                    }
                };
                if !only_copy && flags & (INVALID | INVALIDATE | END) == INVALIDATE {
                    let mark = itr_current(tree, &itr);
                    let paired = flags & PAIRED != 0;
                    let mut enditr = itr;
                    let end = if paired {
                        marktree_get_altpos(tree, &mark, Some(&mut enditr))
                    } else {
                        pos
                    };
                    if should_invalidate_on_splice_delete(
                        pos.row, pos.col, end.row, end.col, paired, lrow, lcol, urow, ucol,
                    ) {
                        if flags & NO_UNDO == 0 {
                            keep(true);
                            marktree::note_invalidated_mark();
                            change_flags(tree, &itr, |flags| flags | INVALID);
                            change_flags(tree, &enditr, |flags| flags | INVALID);
                            marktree_revise_meta(tree, &itr, &mark);
                        }
                        return Some((mark, end));
                    }
                }
                if copy {
                    keep(false);
                }
                itr_next(tree, &mut itr);
            }
            None
        });
        let Some((mark, end)) = lost else {
            return;
        };
        if mark.flags & NO_UNDO != 0 {
            extmark_del(buf, &mut itr, mark, true);
        } else {
            let Pos { row, col } = mark.pos;
            decoration::buf_decor_remove(buf, row, end.row, col, mark.decor, false);
            with_tree(buf, |tree| itr_next(tree, &mut itr));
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
pub fn extmark_apply_undo(info: &UndoObject, undoing: bool) {
    // A mark is put back only when the text is.
    if !undoing && matches!(info, UndoObject::SavePos(_)) {
        return;
    }
    let mut buf = reovim_base::live_state::current_buffer_mut().expect("a current buffer");
    let buf = &mut buf;
    let apply_splice = |buf: &mut LiveBufferMut<'_>, s: Splice| {
        let (old_row, old_col, old_byte, new_row, new_col, new_byte) =
            resolve_undo_splice(s, undoing);
        let splice = Splice {
            start_row: s.start_row,
            start_col: s.start_col,
            old_row,
            old_col,
            new_row,
            new_col,
            start_byte: s.start_byte,
            old_byte,
            new_byte,
        };
        extmark_splice_impl(buf, splice, OldBytes::Known, 2);
    };
    match *info {
        UndoObject::Splice(s) => apply_splice(buf, s),
        // Nobody listens, or its size would have been counted.
        UndoObject::LineSplice(s) => apply_splice(buf, s.counted(0)),
        UndoObject::SavePos(p) => {
            if p.old_row >= 0 {
                extmark_setraw(buf, p.mark, p.old_row, p.old_col, p.invalidated);
            }
        }
        UndoObject::Move(m) => {
            let (start_row, start_col, start_byte, new_row, new_col, new_byte) =
                resolve_undo_move(m, undoing);
            let moved = Move {
                start_row,
                start_col,
                start_byte,
                new_row,
                new_col,
                new_byte,
                ..m
            };
            extmark_move_region(buf, moved, 2);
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

/// Tells marks and listeners that lines `line1` to `line2` moved by `amount`, or went away when it is
/// `i32::MAX`, and that the lines below them moved by `after`.
pub fn extmark_adjust(
    buf: &mut LiveBufferMut<'_>,
    line1: i32,
    line2: i32,
    amount: i32,
    after: i32,
    op: i32,
) {
    if reovim_base::editor_globals::curbuf_splice_pending() != 0 {
        return;
    }
    let start = memline::find_line_or_offset(buf.as_ref(), line1, None, true) as isize;
    let rows = compute_adjust_rows(line1, line2, amount, after);
    let (old_byte, uncounted) = if rows.uses_deleted_bytes {
        memline::deleted_bytes(buf.as_ref(), DeletedText::Extmarks)
    } else {
        (0, Replacements::default())
    };
    let new_byte = if rows.new_row > 0 {
        memline::find_line_or_offset(buf.as_ref(), line1 + rows.new_row, None, true) as isize
            - start
    } else {
        0
    };
    let splice = Splice {
        start_row: line1 - 1,
        start_col: 0,
        old_row: rows.old_row,
        old_col: 0,
        new_row: rows.new_row,
        new_col: 0,
        start_byte: start,
        old_byte: old_byte as isize,
        new_byte,
    };
    let old_bytes = if rows.uses_deleted_bytes {
        OldBytes::Counted
    } else {
        OldBytes::Known
    };
    extmark_splice_impl(buf, splice, old_bytes, op);
    if op == 1 && !uncounted.is_empty() {
        undo::note_extmarks(buf, |records| {
            if let Some(splice) = records.last_mut() {
                splice.leave_open(uncounted);
            }
        });
    }
}
/// Tells marks and listeners that `old` text at `row` and `col` became `new`.
pub fn extmark_splice(
    buf: &mut LiveBufferMut<'_>,
    row: i32,
    col: i32,
    old: Extent,
    new: Extent,
    op: i32,
) {
    let offset = memline::ml_line_start(buf, row + 1);
    let splice = Splice {
        start_row: row,
        start_col: col,
        old_row: old.rows,
        old_col: old.cols,
        new_row: new.rows,
        new_col: new.cols,
        start_byte: (offset + col) as isize,
        old_byte: old.bytes,
        new_byte: new.bytes,
    };
    extmark_splice_impl(buf, splice, OldBytes::Known, op);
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

fn extmark_splice_impl(buf: &mut LiveBufferMut<'_>, splice: Splice, old_bytes: OldBytes, op: i32) {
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
    send_splice(buf, &splice, old_bytes);
    let deletes = old_row > 0 || old_col > 0;
    // Deleted text takes an undo header, and with it an undo number, marks or not (#600).
    if deletes {
        undo::note_extmarks(buf, |_| ());
    }
    let mut kept = Vec::new();
    if buf.as_ref().has_extmarks() {
        if deletes {
            let end_row = row + old_row;
            let end_col = if old_row != 0 { 0 } else { col } + old_col;
            extmark_splice_delete(buf, row, col, end_row, end_col, &mut kept, false, op);
        }
        let do_splice = |tree: &mut Tree| {
            marktree_splice(tree, row, col, old_row, old_col, new_row, new_col);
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
            with_tree(buf, do_splice);
        }
    } else if old_row > 0 || new_row > 0 {
        buf.write(buf_fields::PREV_LINE_COUNT, 0);
    }
    if op != 1 {
        return;
    }
    undo::note_extmarks(buf, |records| {
        records.append(&mut kept);
        let is_merged = old_row == 0
            && new_row == 0
            && if let Some(UndoObject::Splice(last)) = records.last_mut() {
                try_merge_single_line_splice(
                    last, row, col, byte, old_col, old_byte, new_col, new_byte,
                )
            } else {
                false
            };
        if !is_merged {
            records.push(UndoObject::Splice(splice));
        }
    });
}
/// [`extmark_splice`] in one line: `old_col` bytes became `new_col` bytes.
pub fn extmark_splice_cols(
    buf: &mut LiveBufferMut<'_>,
    row: i32,
    col: i32,
    old_col: i32,
    new_col: i32,
    op: i32,
) {
    let (old, new) = (Extent::in_line(old_col), Extent::in_line(new_col));
    extmark_splice(buf, row, col, old, new, op);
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
    if buf.as_ref().updates_active() || buf.as_ref().has_extmarks() {
        splices.for_each(|splice| extmark_splice_impl(&mut buf, splice, OldBytes::Known, 1));
        return;
    }
    buf.update(buf_fields::DELETED, |deleted| {
        deleted.restart(DeletedText::Extmarks)
    });
    // A splice that takes a byte and gives a byte never merges with the one before.
    undo::note_extmarks(&mut buf, |records| {
        records.extend(splices.map(UndoObject::Splice));
    });
}
/// Tells marks and listeners that text moved from one place of `buf` to another.
pub fn extmark_move_region(buf: &mut LiveBufferMut<'_>, moved: Move, op: i32) {
    let Move {
        start_row: row,
        start_col: col,
        extent_row,
        extent_col,
        new_row,
        new_col,
        start_byte,
        extent_byte,
        new_byte,
    } = moved;
    buf.update(buf_fields::DELETED, |deleted| {
        deleted.restart(DeletedText::Extmarks)
    });
    let taken = Splice {
        start_row: row,
        start_col: col,
        old_row: extent_row,
        old_col: extent_col,
        new_row: 0,
        new_col: 0,
        start_byte,
        old_byte: extent_byte,
        new_byte: 0,
    };
    send_splice(buf, &taken, OldBytes::Known);
    let row1 = row.min(new_row);
    let row2 = row.max(new_row) + extent_row;
    move_signs(buf, row1..=row2, row1..=row2, |tree| {
        marktree_move_region(tree, row, col, extent_row, extent_col, new_row, new_col);
    });
    let put = Splice {
        start_row: new_row,
        start_col: new_col,
        old_row: 0,
        old_col: 0,
        new_row: extent_row,
        new_col: extent_col,
        start_byte: new_byte,
        old_byte: 0,
        new_byte: extent_byte,
    };
    send_splice(buf, &put, OldBytes::Known);
    if op == 1 {
        undo::note_extmarks(buf, |records| records.push(UndoObject::Move(moved)));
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
