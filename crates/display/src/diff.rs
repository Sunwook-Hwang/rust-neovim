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
use reovim_base::diff_blocks::{
    BlockSpan, active_indices, active_mask, active_slots, apply_linematch,
    calculate_topfill_and_topline_spans, corresponding_line_in_spans, diff_copy_entry,
    find_top_diff_group, is_line_in_fold, lnum_for_win_in_spans, max_diff_length,
    next_diff_line_in_spans, plan_linematch_blocks,
};
use reovim_base::diff_store::{Block, Buffers, SLOTS, TabDiff};
use reovim_base::live_state::{DrawnExpression, current_tab};
use reovim_base::tabpage_store::read_current_diff;
use reovim_base::typed_refs::{
    BufferRef, FieldOffset, LiveBuffer, LiveWindow, LiveWindowMut, WindowTag, win,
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
/// That can change the current tab page. The caller goes on with the windows `used`, so the function
/// in 'diffexpr' cannot close them; from `:diffupdate` it can close any.
fn refreshed_tab<const N: usize>(used: [LiveWindow<'_>; N]) -> Option<TabpageId> {
    let tab = current_tab()?;
    if !tab.with_diff(|diff| diff.invalid.get()) {
        return Some(tab);
    }
    let _kept = DrawnExpression::enter_for(used);
    update::reovim_ex_diffupdate(false);
    current_tab()
}

/// Reads the diff state of the current tab page, after its blocks were computed again when
/// they were out of date.
fn refreshed_diff<R: Default>(used: LiveWindow<'_>, read: impl FnOnce(&TabDiff) -> R) -> R {
    refreshed_tab([used]).map_or_else(R::default, |tab| tab.with_diff(read))
}

fn current_slot(buffer: BufferRef) -> Option<usize> {
    current_diff(|diff| diff.slot(buffer))
}

fn reovim_diff_linematch(block: &BlockSpan, buffers: &Buffers, enabled: bool, limit: i32) -> bool {
    block.within_linematch_limit(active_mask(buffers), enabled, limit)
}

fn reovim_get_max_diff_length(block: &Block, buffers: &Buffers) -> i32 {
    max_diff_length(&block.count, active_mask(buffers))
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
        let Some(tab) = refreshed_tab([from_win, to_win.as_ref()]) else {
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
        let filler = reovim_base::diff_state::diff_flags() & 1 != 0;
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
        crate::upcalls_l5_cursor::reovim_upcall_l5c_invalidate_botline_win(to_win.as_ref());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_line_abv_curs_win(to_win.as_ref());
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(to_win.as_ref(), false);
        let mut topline = to_win.read(win::TOPLINE);
        if crate::value::window::eval_retired::has_folding(
            to_win.as_ref(),
            topline,
            Some(&mut topline),
            None,
        ) {
            to_win.write(win::TOPLINE, topline);
        }
    }
}

/// The buffers of a diff, to read their lines.
fn listed_buffers(buffers: &Buffers) -> [Option<LiveBuffer<'_>>; SLOTS] {
    // SAFETY: a buffer leaves the list before it is freed.
    buffers.map(|buffer| buffer.map(|buffer| unsafe { buffer.as_live() }))
}

/// Returns `false` when the text changed so much that a buffer has no longer all lines of the block.
fn reovim_diff_check_sanity(block: &BlockSpan, buffers: &[Option<LiveBuffer<'_>>; SLOTS]) -> bool {
    buffers.iter().enumerate().all(|(slot, buffer)| {
        let last = i64::from(block.line[slot]) + i64::from(block.count[slot]) - 1;
        buffer.is_none_or(|buffer| last <= i64::from(buffer.line_count()))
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
    diff_redraw(true);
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
        diff_redraw(true);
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
            diff_redraw(true);
        }
    }
}

pub(crate) fn reovim_diff_buf_delete(buffer: BufferRef, valid: i32) {
    for tab in TabpageId::all() {
        let Some(slot) = tab.with_diff(|diff| diff.slot(buffer)) else {
            continue;
        };
        tab.update_diff(|diff| diff.set_slot(slot, None));
        if current_tab() == Some(tab) {
            reovim_base::editor_globals::set_need_diff_redraw(true);
            if let Some(window) = curwin_live() {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(window, valid);
            }
        }
    }
}

pub(crate) fn reovim_diff_invalidate(buffer: BufferRef) {
    for tab in TabpageId::all() {
        if tab.with_diff(|diff| diff.slot(buffer)).is_none() {
            continue;
        }
        tab.update_diff(|diff| diff.invalid.set(true));
        if current_tab() == Some(tab) {
            diff_redraw(true);
        }
    }
}

pub(crate) fn reovim_diff_mode_buf(buffer: BufferRef) -> bool {
    TabpageId::all().any(|tab| tab.with_diff(|diff| diff.slot(buffer)).is_some())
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
    let target = refreshed_diff(cur_win.as_ref(), |diff| {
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
        let tab = match curwin_live() {
            Some(window) => refreshed_tab([window]),
            None => refreshed_tab([]),
        };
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
    let tab = refreshed_tab([target]);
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
        refreshed_diff(win, |diff| {
            compared(diff).is_some_and(|slot| in_fold(diff, slot))
        })
    })
}
