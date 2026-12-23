//! Project line alignment onto the editor's linked diff blocks.
mod anchors;
mod commands;
pub(crate) mod compare;
mod edit;
pub use reovim_storage::diff_engine as engine;
mod files;
mod functions;
pub(crate) mod hunk;
mod inline;
mod options;
mod patch;
pub mod retired;
mod status;
mod tokens;
mod transfer;
mod update;
pub(crate) mod windows;

pub use edit::reovim_diff_mark_adjust;
pub use status::reovim_diff_redraw;

use crate::allocation::xfree;
use crate::linematch::{File, linematch_nbuffers};
use crate::value::window::host::{curbuf_live, curwin_live, curwin_live_mut, firstwin_live};
use core::{ffi::c_void, ops::Range, ptr};
use reovim_base::arena::TabpageId;
use reovim_base::diff_store::{Block, Buffers, SLOTS, TabDiff};
use reovim_base::live_state::current_tab;
use reovim_base::tabpage_store::read_current_diff;
use reovim_base::typed_refs::{
    BufferRef, FieldOffset, LiveTabpage, LiveWindow, LiveWindowMut, WindowTag, win,
};

/// Reads the diff state of the current tab page.
fn current_diff<R: Default>(read: impl FnOnce(&TabDiff) -> R) -> R {
    read_current_diff(|_, diff| read(diff)).unwrap_or_default()
}

/// Changes the diff state of the current tab page.
fn update_current_diff<R: Default>(change: impl FnOnce(&mut TabDiff) -> R) -> R {
    current_tab().map_or_else(R::default, |tab| tab.update_diff(change))
}

/// The current tab page, after its blocks were computed again when they were out of date.
/// That can change the current tab page.
fn refreshed_tab() -> Option<TabpageId> {
    let tab = current_tab()?;
    if !tab.with_diff(|diff| diff.invalid.get()) {
        return Some(tab);
    }
    update::reovim_ex_diffupdate(false);
    current_tab()
}

/// Reads the diff state of the current tab page, after its blocks were computed again when
/// they were out of date.
fn refreshed_diff<R: Default>(read: impl FnOnce(&TabDiff) -> R) -> R {
    refreshed_tab().map_or_else(R::default, |tab| tab.with_diff(read))
}

fn current_slot(buffer: BufferRef) -> Option<usize> {
    current_diff(|diff| diff.slot(buffer))
}

/// Safe, copyable snapshot of a `Block`'s line/count geometry across all diff buffer slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlockSpan {
    line: [i32; SLOTS],
    count: [i32; SLOTS],
}

impl BlockSpan {
    #[inline]
    fn from_block(block: &Block) -> Self {
        Self {
            line: block.line,
            count: block.count,
        }
    }

    fn end(&self, slot: usize) -> i32 {
        self.line[slot] + self.count[slot]
    }

    fn write_to(&self, block: &mut Block) {
        block.line = self.line;
        block.count = self.count;
    }

    fn within_linematch_limit(&self, active_mask: u8, enabled: bool, limit: i32) -> bool {
        enabled
            && active_indices(active_mask)
                .try_fold(0i64, |total, i| {
                    let count = self.count[i];
                    (count >= 0).then_some(total + i64::from(count))
                })
                .is_some_and(|total| total <= i64::from(limit))
    }

    fn copy_entry_from(
        prev: Option<&BlockSpan>,
        dst_block: &mut BlockSpan,
        src: usize,
        dst: usize,
    ) {
        let offset = prev.map_or(0, |p| {
            (p.line[src] + p.count[src]) - (p.line[dst] + p.count[dst])
        });
        dst_block.line[dst] = dst_block.line[src] - offset;
        dst_block.count[dst] = dst_block.count[src];
    }
}

/// Number of lines of the buffer that has the most.
#[inline]
fn max_diff_length(count: &[i32; SLOTS], active_mask: u8) -> i32 {
    active_indices(active_mask).fold(0, |max, i| max.max(count[i]))
}

#[inline]
fn active_mask(buffers: &Buffers) -> u8 {
    let mut mask = 0u8;
    for (i, b) in buffers.iter().enumerate() {
        if b.is_some() {
            mask |= 1u8 << i;
        }
    }
    mask
}

#[inline]
fn active_indices(mask: u8) -> impl Iterator<Item = usize> {
    (0..SLOTS).filter(move |&i| (mask & (1u8 << i)) != 0)
}

fn active_slots(buffers: &Buffers) -> impl Iterator<Item = usize> + '_ {
    (0..SLOTS).filter(|&i| buffers[i].is_some())
}

fn diff_copy_entry(prev: Option<&Block>, block: &mut Block, src: usize, dst: usize) {
    let prev_span = prev.map(BlockSpan::from_block);
    let mut span = BlockSpan::from_block(block);
    BlockSpan::copy_entry_from(prev_span.as_ref(), &mut span, src, dst);
    block.line[dst] = span.line[dst];
    block.count[dst] = span.count[dst];
}

fn reovim_diff_linematch(block: &BlockSpan, buffers: &Buffers, enabled: bool, limit: i32) -> bool {
    block.within_linematch_limit(active_mask(buffers), enabled, limit)
}

fn reovim_get_max_diff_length(block: &Block, buffers: &Buffers) -> i32 {
    max_diff_length(&block.count, active_mask(buffers))
}

/// Partition a diff block according to linematch `decisions` into one or more `BlockSpan`s.
fn plan_linematch_blocks(initial: BlockSpan, active_mask: u8, decisions: &[i32]) -> Vec<BlockSpan> {
    let mut lines = initial.line;
    let mut first = initial;
    for slot in active_indices(active_mask) {
        first.count[slot] = 0;
    }
    let mut out = vec![first];
    for (i, &decision) in decisions.iter().enumerate() {
        if i > 0 && decision != decisions[i - 1] {
            let mut next = BlockSpan {
                line: [0; SLOTS],
                count: [0; SLOTS],
            };
            for slot in active_indices(active_mask) {
                next.line[slot] = lines[slot];
            }
            out.push(next);
        }
        let current = out.last_mut().expect("non-empty linematch plan");
        for (bit, slot) in active_indices(active_mask).enumerate() {
            if decision & (1 << bit) != 0 {
                current.count[slot] += 1;
                lines[slot] += 1;
            }
        }
    }
    out
}

/// RAII guard owning temporary `File` buffers allocated by `reovim_diff_write_buffer`.
struct OwnedDiffFiles {
    files: [File; SLOTS],
    used: usize,
}

impl OwnedDiffFiles {
    fn new() -> Self {
        Self {
            files: [File {
                data: ptr::null_mut(),
                size: 0,
            }; SLOTS],
            used: 0,
        }
    }
}

impl Drop for OwnedDiffFiles {
    fn drop(&mut self) {
        // SAFETY: Every `File::data` in `files[..used]` was allocated by `reovim_diff_write_buffer` or is null.
        unsafe {
            for file in &self.files[..self.used] {
                xfree(file.data.cast());
            }
        }
    }
}

/// Line up the lines of a block. Returns the blocks to use instead of it, none to keep it as it
/// is, or `None` when the text could not be read.
fn linematch_blocks(
    initial: BlockSpan,
    buffers: &Buffers,
    white: bool,
    ignore_case: bool,
) -> Option<Vec<BlockSpan>> {
    let mut owned = OwnedDiffFiles::new();
    let mut lengths = [0; SLOTS];
    let decisions = {
        for (slot, buffer) in buffers.iter().enumerate() {
            let Some(buffer) = buffer else {
                continue;
            };
            let count = initial.count[slot];
            if count > 0 {
                let start = initial.line[slot];
                // SAFETY: a buffer leaves the list before it is freed, and the block is in it.
                let written = unsafe {
                    engine::reovim_diff_write_buffer(
                        buffer.as_ptr(),
                        &mut owned.files[owned.used],
                        start,
                        start + (count - 1),
                        ignore_case,
                    )
                };
                if !written {
                    return None;
                }
            }
            lengths[owned.used] = count;
            owned.used += 1;
        }
        // SAFETY: `files[..used]` were filled above or are empty, with their line counts.
        unsafe { linematch_nbuffers(&owned.files[..owned.used], &lengths[..owned.used], white) }
    };
    if decisions.is_empty() && lengths[..owned.used].iter().any(|&n| n > 0) {
        return Some(Vec::new());
    }
    Some(plan_linematch_blocks(
        initial,
        active_mask(buffers),
        &decisions,
    ))
}

/// Put the `planned` parts in the place of block `idx`.
fn apply_linematch(blocks: &mut Vec<Block>, idx: usize, planned: &[BlockSpan]) {
    let Some(block) = blocks.get_mut(idx) else {
        return;
    };
    block.matched = true;
    let Some((first, rest)) = planned.split_first() else {
        return;
    };
    first.write_to(block);
    let rest = rest.iter().map(|span| Block {
        line: span.line,
        count: span.count,
        matched: true,
        changes: None,
    });
    blocks.splice(idx + 1..idx + 1, rest);
}

/// Return the slice range of the adjacent diff-block group containing `line`.
fn find_top_diff_group(spans: &[Block], slot: usize, line: i32) -> Option<Range<usize>> {
    let mut start = 0usize;
    let mut found = false;
    for (idx, block) in spans.iter().enumerate() {
        let end = block.line[slot] + block.count[slot];
        found |= (block.line[slot]..=end).contains(&line);
        let next_idx = idx + 1;
        let adjacent = spans
            .get(next_idx)
            .is_some_and(|next| next.line[slot] == end);
        if !adjacent {
            if found {
                return Some(start..next_idx);
            }
            start = next_idx;
        }
    }
    None
}

/// Pure Safe Rust calculation of `(topline, topfill)` in destination window `dst` matching
/// `(line, fill)` in source window `src`.
fn calculate_topfill_and_topline_spans(
    spans: &[Block],
    active_mask: u8,
    src: usize,
    dst: usize,
    line: i32,
    fill: i32,
    filler: bool,
) -> (i32, i32) {
    let Some(group) = find_top_diff_group(spans, src, line) else {
        return (1, 0);
    };
    // Distance in screen rows from the start of the group in the source window.
    let mut passed = 0;
    for (offset, block) in spans[group.start..].iter().enumerate() {
        if block.line[src] + block.count[src] > line {
            if group.start + offset != group.end {
                passed += line - block.line[src];
            }
            break;
        }
        passed += max_diff_length(&block.count, active_mask);
    }
    passed = (passed - fill).max(0);

    let mut target = spans[group.start].line[dst];
    let mut left = passed;
    for block in &spans[group.clone()] {
        if left <= 0 {
            break;
        }
        target += left.min(block.count[dst]);
        left -= left.min(max_diff_length(&block.count, active_mask));
    }
    if !filler {
        return (target, 0);
    }
    let mut rows = 0;
    for block in &spans[group.start..] {
        if block.line[dst] + block.count[dst] > target {
            rows += (target - block.line[dst]).max(0);
            break;
        }
        rows += max_diff_length(&block.count, active_mask);
    }
    (target, rows - passed)
}

/// Compute target line for `[c` / `]c` motion across `spans`.
fn next_diff_line_in_spans(
    spans: &[Block],
    slot: usize,
    mut line: i32,
    dir: i32,
    count: i32,
) -> i32 {
    let Some(first) = spans.first() else {
        return line;
    };
    for _ in 0..count {
        let next = match dir {
            1 => spans.iter().find(|b| b.line[slot] > line),
            -1 if line > first.line[slot] => spans
                .iter()
                .enumerate()
                .find(|(idx, _)| spans.get(idx + 1).is_none_or(|n| n.line[slot] >= line))
                .map(|(_, b)| b),
            _ => None,
        };
        let Some(block) = next else {
            break;
        };
        line = block.line[slot];
    }
    line
}

/// Map `line` from `src` buffer slot to its corresponding line in `dst` buffer slot.
fn corresponding_line_in_spans(
    spans: &[Block],
    src: usize,
    dst: usize,
    line: i32,
    cursor: i32,
) -> i32 {
    let mut offset = 0;
    for b in spans {
        if line < b.line[src] {
            break;
        }
        if line < b.line[src] + b.count[src] {
            return b.line[dst] + (line - b.line[src]).min(b.count[dst]);
        }
        // Keep the target cursor in an insertion when switching windows repeatedly.
        if line == b.line[src]
            && b.count[src] == 0
            && (b.line[dst]..b.line[dst] + b.count[dst]).contains(&cursor)
        {
            return cursor;
        }
        offset = (b.line[src] + b.count[src]) - (b.line[dst] + b.count[dst]);
    }
    line - offset
}

/// Map `line` from `src` to `dst` using the first diff block ending at or after `line`.
fn lnum_for_win_in_spans(spans: &[Block], src: usize, dst: usize, line: i32) -> Option<i32> {
    let b = spans.iter().find(|b| line <= b.line[src] + b.count[src])?;
    Some((line + (b.line[dst] - b.line[src])).min(b.line[dst] + b.count[dst]))
}

/// Return `true` when `line` in `slot` lies outside `context` lines of every diff block.
fn is_line_in_fold(spans: &[Block], slot: usize, line: i32, context: i64) -> bool {
    for b in spans {
        let start = i64::from(b.line[slot]);
        if start - context > i64::from(line) {
            break;
        }
        if start + i64::from(b.count[slot]) + context > i64::from(line) {
            return false;
        }
    }
    true
}

fn reovim_diff_set_topline(from: *mut c_void, to: *mut c_void) {
    // SAFETY: Caller passes live window pointers `from` and `to`.
    unsafe {
        let (Some(from_win), Some(mut to_win)) =
            (LiveWindow::from_raw(from), LiveWindowMut::from_raw(to))
        else {
            return;
        };
        let Some(from_buf) = from_win.buffer() else {
            return;
        };
        let Some(src) = current_slot(from_buf.raw()) else {
            return;
        };
        let Some(tab) = refreshed_tab() else {
            return;
        };
        let line = from_win.read(win::TOPLINE);
        let fill = from_win.read(win::TOPFILL);
        let (to_buf, last) = {
            let Some(to_buf) = to_win.as_ref().buffer() else {
                return;
            };
            (to_buf.raw(), to_buf.line_count())
        };
        to_win.write(win::TOPFILL, 0);
        let filler = retired::diff_flags() & 1 != 0;
        let target = tab.with_diff(|diff| {
            let blocks = &diff.blocks;
            let block = blocks.iter().find(|b| line <= b.line[src] + b.count[src])?;
            Some(diff.slot(to_buf).map(|dst| {
                if line < block.line[src] {
                    return (line + (block.line[dst] - block.line[src]), 0);
                }
                let mask = active_mask(&diff.buffers);
                calculate_topfill_and_topline_spans(blocks, mask, src, dst, line, fill, filler)
            }))
        });
        let mut new_topline = match target {
            Some(None) => return,
            Some(Some((topline, topfill))) => {
                to_win.write(win::TOPFILL, topfill);
                topline
            }
            None => {
                let from_lines = from_win.buffer().map_or(0, |b| b.line_count());
                last - (from_lines - line)
            }
        };
        let botfill = new_topline > last;
        to_win.write(win::BOTFILL, botfill);
        if botfill {
            new_topline = last;
        }
        if new_topline < 1 {
            new_topline = 1;
            to_win.write(win::TOPFILL, 0);
        }
        to_win.write(win::TOPLINE, new_topline);
        let to_line_ptr = to_win.field_ptr(win::TOPLINE);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(to);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs_win(to);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(to, false);
        let current_to_line = to_win.as_ref().read(win::TOPLINE);
        crate::value::window::eval_retired::reovim_window_folding(
            to,
            current_to_line,
            to_line_ptr,
            ptr::null_mut(),
        );
    }
}

/// Returns `false` when the text changed so much that a buffer has no longer all lines of the block.
fn reovim_diff_check_sanity(block: &BlockSpan, buffers: &Buffers) -> bool {
    buffers.iter().enumerate().all(|(slot, buffer)| {
        let last = i64::from(block.line[slot]) + i64::from(block.count[slot]) - 1;
        // SAFETY: a buffer leaves the list before it is freed.
        buffer.is_none_or(|buffer| last <= i64::from(unsafe { buffer.as_live() }.line_count()))
    })
}

use status::reovim_diff_redraw as diff_redraw;

pub(crate) fn reovim_diff_buf_add(buffer: BufferRef) -> bool {
    let Some(tab) = current_tab() else {
        return false;
    };
    if tab.with_diff(|diff| diff.slot(buffer)).is_some() {
        return true;
    }
    let Some(slot) = tab.with_diff(TabDiff::free_slot) else {
        return false;
    };
    tab.update_diff(|diff| diff.set_slot(slot, Some(buffer)));
    // SAFETY: Redraw runs on the main thread after updating the live current tabpage.
    unsafe { diff_redraw(true) };
    true
}

fn reovim_diff_buf_adjust(win: LiveWindow<'_>) -> bool {
    let Some(buffer) = win.buffer().map(|buffer| buffer.raw()) else {
        return false;
    };
    if win.read(win::DIFF) != 0 {
        return reovim_diff_buf_add(buffer);
    }
    let mut other = firstwin_live();
    while let Some(ow) = other {
        if ow.buffer().is_some_and(|b| b.raw() == buffer) && ow.read(win::DIFF) != 0 {
            return true;
        }
        other = ow.next();
    }
    if let Some(tab) = current_tab()
        && let Some(slot) = tab.with_diff(|diff| diff.slot(buffer))
    {
        tab.update_diff(|diff| diff.set_slot(slot, None));
        // SAFETY: Redraw runs on the main thread after updating the live current tabpage.
        unsafe { diff_redraw(true) };
    }
    true
}

fn reovim_diff_buf_clear() {
    for slot in 0..SLOTS {
        let removed = update_current_diff(|diff| {
            let used = diff.buffers[slot].is_some();
            if used {
                diff.set_slot(slot, None);
            }
            used
        });
        if removed {
            // SAFETY: Redraw runs on the main thread after updating the live current tabpage.
            unsafe { diff_redraw(true) };
        }
    }
}

pub(crate) fn reovim_diff_buf_delete(buffer: BufferRef, valid: i32) {
    for tab in LiveTabpage::all().map(LiveTabpage::id) {
        let Some(slot) = tab.with_diff(|diff| diff.slot(buffer)) else {
            continue;
        };
        tab.update_diff(|diff| diff.set_slot(slot, None));
        if current_tab() == Some(tab) {
            reovim_base::editor_globals::set_need_diff_redraw(true);
            let cur_win = curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
            // SAFETY: `cur_win` is the live current window for `redraw_later`.
            unsafe {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(cur_win, valid);
            }
        }
    }
}

pub(crate) fn reovim_diff_invalidate(buffer: BufferRef) {
    for tab in LiveTabpage::all().map(LiveTabpage::id) {
        if tab.with_diff(|diff| diff.slot(buffer)).is_none() {
            continue;
        }
        tab.update_diff(|diff| diff.invalid.set(true));
        if current_tab() == Some(tab) {
            // SAFETY: Redraw runs on the main thread after invalidating the live current tabpage.
            unsafe { diff_redraw(true) };
        }
    }
}

pub(crate) fn reovim_diff_mode_buf(buffer: BufferRef) -> bool {
    LiveTabpage::all().any(|tab| tab.id().with_diff(|diff| diff.slot(buffer)).is_some())
}

fn reovim_diff_move_to(dir: i32, count: i32) -> bool {
    use crate::value::mbyte::Position;
    let Some(mut cur_win) = curwin_live_mut() else {
        return false;
    };
    let Some(cur_buf) = curbuf_live() else {
        return false;
    };
    let cursor_off =
        FieldOffset::<WindowTag, Position>::new(crate::value::window::host::win_cursor());
    let mut cursor = cur_win.read(cursor_off);
    let cur_line = cursor.line;
    let Some(slot) = current_slot(cur_buf.raw()) else {
        return false;
    };
    if current_diff(|diff| diff.blocks.is_empty()) {
        return false;
    }
    let target = refreshed_diff(|diff| {
        (!diff.blocks.is_empty())
            .then(|| next_diff_line_in_spans(&diff.blocks, slot, cur_line, dir, count))
    });
    let Some(line) = target.map(|line| line.min(cur_buf.line_count())) else {
        return false;
    };
    if line == cur_line {
        return false;
    }
    crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
    cursor.line = line;
    cursor.col = 0;
    cur_win.write(cursor_off, cursor);
    true
}

fn reovim_diff_get_corresponding_line(source: BufferRef, line: i32) -> i32 {
    let Some(cur_buf) = curbuf_live() else {
        return line;
    };
    let max_line = cur_buf.line_count();
    let slots = current_diff(|diff| {
        let slots = diff.slot(source).zip(diff.slot(cur_buf.raw()));
        slots.filter(|_| !diff.blocks.is_empty())
    });
    let mapped = slots.map_or(line, |(src, dst)| {
        let tab = refreshed_tab();
        let cursor_off = FieldOffset::<WindowTag, crate::value::mbyte::Position>::new(
            crate::value::window::host::win_cursor(),
        );
        let cursor = curwin_live().map_or(0, |w| w.read(cursor_off).line);
        tab.map_or(line, |tab| {
            tab.with_diff(|diff| corresponding_line_in_spans(&diff.blocks, src, dst, line, cursor))
        })
    });
    mapped.min(max_line)
}

fn reovim_diff_lnum_win(line: i32, target: LiveWindow<'_>) -> i32 {
    let Some(cur_buf) = curbuf_live() else {
        return 0;
    };
    let Some(src) = current_slot(cur_buf.raw()) else {
        return 0;
    };
    let tab = refreshed_tab();
    let Some(dest_buf) = target.buffer() else {
        return 0;
    };
    // Whether a block matches comes first: only without one does the buffer not need a slot.
    let mapped = tab.and_then(|tab| {
        tab.with_diff(|diff| {
            diff.slot(dest_buf.raw()).map_or_else(
                || {
                    let matches = |b: &Block| line <= b.line[src] + b.count[src];
                    diff.blocks.iter().any(matches).then_some(0)
                },
                |dst| lnum_for_win_in_spans(&diff.blocks, src, dst, line),
            )
        })
    });
    mapped.unwrap_or_else(|| dest_buf.line_count() - (cur_buf.line_count() - line))
}

fn reovim_diff_infold(win: LiveWindow<'_>, line: i32, context: i32) -> bool {
    if win.read(win::DIFF) == 0 {
        return false;
    }
    let Some(buffer) = win.buffer().map(|buffer| buffer.raw()) else {
        return false;
    };
    let compared = |diff: &TabDiff| {
        let others = diff.buffers.iter().flatten().any(|&used| used != buffer);
        diff.slot(buffer).filter(|_| others)
    };
    let in_fold = |diff: &TabDiff, slot| {
        // The blocks before this one end too far above the line.
        let near = line.saturating_sub(context).saturating_add(1);
        let from = diff.block_from(slot, near).unwrap_or(diff.blocks.len());
        is_line_in_fold(&diff.blocks[from..], slot, line, i64::from(context))
    };
    let answer = current_diff(|diff| match compared(diff) {
        None => Some(false),
        Some(slot) => (!diff.invalid.get()).then(|| in_fold(diff, slot)),
    });
    answer.unwrap_or_else(|| {
        refreshed_diff(|diff| compared(diff).is_some_and(|slot| in_fold(diff, slot)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(l0: i32, c0: i32, l1: i32, c1: i32) -> Block {
        let mut s = Block::default();
        s.line[0] = l0;
        s.count[0] = c0;
        s.line[1] = l1;
        s.count[1] = c1;
        s
    }

    #[test]
    fn block_span_copy_entry_and_linematch_limit() {
        let prev = BlockSpan::from_block(&block(2, 3, 2, 1)); // end src=5, end dst=3 -> offset=2
        let mut cur = BlockSpan::from_block(&block(10, 4, 0, 0));
        BlockSpan::copy_entry_from(Some(&prev), &mut cur, 0, 1);
        assert_eq!(cur.line[1], 8);
        assert_eq!(cur.count[1], 4);

        let mask = 0b11u8;
        assert_eq!(max_diff_length(&prev.count, mask), 3);
        assert!(prev.within_linematch_limit(mask, true, 4));
        assert!(!prev.within_linematch_limit(mask, true, 3));
        assert!(!prev.within_linematch_limit(mask, false, 100));
    }

    #[test]
    fn plan_linematch_blocks_splits_on_decision_transitions() {
        let initial = BlockSpan::from_block(&block(5, 3, 10, 2));
        // Decisions: both(3), src-only(1), src-only(1), both(3)
        let planned = plan_linematch_blocks(initial, 0b11, &[3, 1, 1, 3]);
        assert_eq!(planned.len(), 3);
        assert_eq!(
            (
                planned[0].line[0],
                planned[0].count[0],
                planned[0].line[1],
                planned[0].count[1]
            ),
            (5, 1, 10, 1)
        );
        assert_eq!(
            (
                planned[1].line[0],
                planned[1].count[0],
                planned[1].line[1],
                planned[1].count[1]
            ),
            (6, 2, 11, 0)
        );
        assert_eq!(
            (
                planned[2].line[0],
                planned[2].count[0],
                planned[2].line[1],
                planned[2].count[1]
            ),
            (8, 1, 11, 1)
        );
    }

    #[test]
    fn linematch_parts_take_the_place_of_their_block() {
        let mut blocks = vec![block(5, 3, 10, 2), block(20, 1, 20, 1)];
        let part = |line, count| BlockSpan::from_block(&block(line, count, line, count));
        apply_linematch(&mut blocks, 0, &[part(5, 1), part(6, 2)]);
        let lines: Vec<_> = blocks.iter().map(|b| (b.line[0], b.matched)).collect();
        assert_eq!(lines, [(5, true), (6, true), (20, false)]);

        // Nothing to line up: the block stays and is not tried again.
        apply_linematch(&mut blocks, 2, &[]);
        assert_eq!((blocks[2].count[1], blocks[2].matched), (1, true));
        apply_linematch(&mut blocks, 7, &[part(1, 1)]);
        assert_eq!(blocks.len(), 3);
    }

    #[test]
    fn top_diff_group_and_topfill_calculation() {
        // Two adjacent blocks in slot 0: [5..7) and [7..10), then a separate block [20..22).
        let spans = [block(5, 2, 5, 4), block(7, 3, 9, 1), block(20, 2, 20, 2)];
        assert_eq!(find_top_diff_group(&spans, 0, 6), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 10), Some(0..2));
        assert_eq!(find_top_diff_group(&spans, 0, 15), None);
        assert_eq!(find_top_diff_group(&spans, 0, 21), Some(2..3));

        // Line 7 in slot 0 is 4 screen rows into the group (max(2,4)=4).
        // In slot 1, block 0 has 4 lines (5..9), so target is line 9 with 0 filler.
        let (target, fill) = calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 7, 0, true);
        assert_eq!((target, fill), (9, 0));
        // With filler disabled, fill is always 0.
        let (target_nf, fill_nf) =
            calculate_topfill_and_topline_spans(&spans, 0b11, 0, 1, 6, 0, false);
        assert_eq!((target_nf, fill_nf), (6, 0));
    }

    #[test]
    fn diff_navigation_mapping_and_fold_context() {
        let spans = [block(5, 2, 5, 4), block(15, 0, 17, 3)];
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 1), 5);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 1, 1, 2), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 20, -1, 1), 15);
        assert_eq!(next_diff_line_in_spans(&spans, 0, 15, -1, 1), 5);

        // Inside block 0: line 6 -> 5 + min(1, 4) = 6.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 6, 1), 6);
        // After block 0, before block 1: offset = (5+2)-(5+4) = -2 -> line 10 -> 12.
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 10, 1), 12);
        // Insertion at line 15 keeps target cursor if inside [17..20).
        assert_eq!(corresponding_line_in_spans(&spans, 0, 1, 15, 18), 18);

        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 6), Some(6));
        assert_eq!(lnum_for_win_in_spans(&spans, 0, 1, 30), None);

        // Fold context = 2 around block 0 [5..7): lines 3..8 not in fold, line 2 and line 9 in fold.
        assert!(is_line_in_fold(&spans, 0, 2, 2));
        assert!(!is_line_in_fold(&spans, 0, 3, 2));
        assert!(!is_line_in_fold(&spans, 0, 8, 2));
        assert!(is_line_in_fold(&spans, 0, 9, 2));
    }
}
