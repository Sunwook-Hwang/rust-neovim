//! Window-visible diff status, filler rows and cached inline ranges.
use super::{
    Block, BlockSpan, Buffers, active_slots, apply_linematch, compare::reovim_diff_equal_entry,
    current_slot, linematch_blocks, listed_buffers, refreshed_tab, reovim_diff_check_sanity,
    reovim_diff_linematch, reovim_get_max_diff_length, set_topline, update_current_diff,
};
use crate::{
    decoration::reovim_decor_conceal_line, fold, upcalls_l6_screen::reovim_upcall_l6s_redraw_later,
    value::window::reovim_buf_valid,
};
use core::{ffi::c_void, ptr};
use reovim_base::arena::TabpageId;
use reovim_base::diff_store::{OutOfDate, TabDiff};
use reovim_base::tabpage_store::read_current_diff;
use reovim_base::typed_refs::{LiveBuffer, LiveWindow};

pub extern "C" fn reovim_diff_update_line(line: i32) {
    if reovim_base::diff_state::diff_flags() & (0x8000 | 0x10000) == 0 {
        return;
    }
    let Some(cur_buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    update_current_diff(|diff| {
        if let Some(slot) = diff.slot(cur_buf.raw())
            && let Some(idx) = diff.block_from(slot, line)
        {
            diff.blocks[idx].changes = None;
        }
    });
}

fn status(block: &BlockSpan, slots: &Buffers, index: usize) -> i32 {
    let peers = || active_slots(slots).filter(|&i| i != index && block.count[i] != 0);
    if peers().any(|i| block.count[i] != block.count[index])
        || peers().any(|i| !reovim_diff_equal_entry(block, slots, index, i))
    {
        -1
    } else if active_slots(slots).any(|i| i != index && block.count[i] == 0) {
        -2
    } else {
        0
    }
}

/// The block that has `line` of buffer `slot`, or ends right above it.
#[derive(Clone, Copy)]
struct Found {
    idx: usize,
    span: BlockSpan,
    matched: bool,
    buffers: Buffers,
    above: Above,
}

/// The filler lines above a line, and the last of the blocks that end there or have it.
#[derive(Clone, Copy)]
struct Above {
    fill: i32,
    span: BlockSpan,
}

fn find_block(diff: &TabDiff, slot: usize, line: i32, filler: bool) -> Option<Found> {
    let idx = diff.block_from(slot, line)?;
    let block = &diff.blocks[idx];
    if line < block.line[slot] {
        return None;
    }
    Some(Found {
        idx,
        span: BlockSpan::from_block(block),
        matched: block.matched,
        buffers: diff.buffers,
        above: fill_above(diff, idx, slot, line, filler)?,
    })
}

/// Counts the filler lines above `line` from block `idx` on.
fn fill_above(
    diff: &TabDiff,
    mut idx: usize,
    slot: usize,
    line: i32,
    filler: bool,
) -> Option<Above> {
    let mut block = diff.blocks.get(idx)?;
    let mut fill = 0;
    while line == block.line[slot] + block.count[slot] {
        if filler {
            fill += reovim_get_max_diff_length(block, &diff.buffers) - block.count[slot];
        }
        let Some(next) = diff.blocks.get(idx + 1) else {
            break;
        };
        if line < next.line[slot] || line > next.line[slot] + next.count[slot] {
            break;
        }
        idx += 1;
        block = next;
    }
    Some(Above {
        fill,
        span: BlockSpan::from_block(block),
    })
}

/// What a query about a line of a window in diff mode answers.
#[derive(Clone, Copy, Default)]
pub(super) struct LineState {
    /// Filler lines above the line. The query that lines the block of the line up ('diffopt'
    /// "linematch") still counts them for the first part of the block only.
    pub(super) fill: i32,
    /// Filler lines above the line with its block lined up: `fill` of every later query.
    pub(super) settled_fill: i32,
    /// -1 for a changed line, -2 for an added line, else 0.
    pub(super) status: i32,
}

/// Whether `line` is in a block of buffer `slot`, or right below one.
fn at_block(diff: &TabDiff, slot: usize, line: i32) -> bool {
    diff.block_from(slot, line)
        .is_some_and(|idx| line >= diff.blocks[idx].line[slot])
}

/// Most windows take part in no diff, and this is asked for every line that is measured or drawn.
#[inline]
fn in_no_diff(win: LiveWindow<'_>) -> bool {
    win.read(reovim_state::typed_refs::win::DIFF) == 0 && !OutOfDate::anywhere()
}
/// Asks the diff that `win` takes part in, after its blocks were computed again when they were
/// out of date. `read` gets the slot of the buffer of `win`, and must not use the tab pages.
fn window_diff<R>(
    win: LiveWindow<'_>,
    mut read: impl FnMut(&TabDiff, usize) -> Option<R>,
) -> Option<(TabpageId, R)> {
    if in_no_diff(win) {
        return None;
    }
    let in_diff = win.read(reovim_state::typed_refs::win::DIFF) != 0;
    let mut ask = |diff: &TabDiff| {
        if diff.blocks.is_empty() || !in_diff {
            return None;
        }
        let slot = diff.slot(win.buffer()?.raw())?;
        read(diff, slot)
    };
    let answer = read_current_diff(|tab, diff| {
        (!diff.invalid.get()).then(|| ask(diff).map(|answer| (tab, answer)))
    });
    if let Some(answer) = answer? {
        return answer;
    }
    let tab = refreshed_tab([win])?;
    Some((tab, tab.with_diff(ask)?))
}

/// Whether asking if a line of `win` is hidden does more than answer: it can bring the folds up to
/// date, which puts what was computed from the old ones, like the bottom line, out of date, and it
/// calls the providers of concealed lines, which can set marks. A query about the diff must not
/// skip it then.
fn hidden_query_acts(win: LiveWindow<'_>) -> bool {
    use reovim_state::typed_refs::win;
    win.read(win::FOLDINVALID)
        || (win.read(win::CONCEAL) >= 2 && crate::decoration::has_active_conceal_line_provider())
}

/// Reads the state of `line` in `win`, and lines its block up when the window shows the line.
/// `LineState::status` is only computed `with_status`: it compares the text of the line.
pub(super) fn line_state(win: LiveWindow<'_>, line: i32, with_status: bool) -> LineState {
    let probe = |diff: &TabDiff, slot| {
        (hidden_query_acts(win) || at_block(diff, slot, line)).then_some(slot)
    };
    let Some((tab, slot)) = window_diff(win, probe) else {
        return LineState::default();
    };
    let lines = win.buffer().map_or(0, LiveBuffer::line_count);
    if line < 1 || i64::from(line) > i64::from(lines) + 1 {
        return LineState::default();
    }
    if crate::value::window::eval_retired::has_folding(win, line, None, None)
        || reovim_decor_conceal_line(win, line - 1, false)
    {
        return LineState::default();
    }
    let flags = reovim_base::diff_state::diff_flags();
    let filler = flags & 1 != 0;
    // The fold query can evaluate 'foldexpr', so the block is only looked up now.
    let Some(found) = tab.with_diff(|diff| find_block(diff, slot, line, filler)) else {
        return LineState::default();
    };
    let mut above = found.above;
    let mut settled_fill = above.fill;
    let slots = &found.buffers;
    if !found.matched
        && line >= win.topline()
        && line < win.botline()
        && reovim_diff_linematch(
            &found.span,
            slots,
            flags & 0x1000 != 0,
            reovim_base::diff_state::linematch_lines(),
        )
        && reovim_diff_check_sanity(&found.span, &listed_buffers(slots))
        && let Some(planned) =
            linematch_blocks(found.span, slots, flags & 0x18 != 0, flags & 4 != 0)
    {
        let (first, settled) = tab.update_diff(|diff| {
            apply_linematch(&mut diff.blocks, found.idx, &planned);
            (
                fill_above(diff, found.idx, slot, line, filler),
                find_block(diff, slot, line, filler),
            )
        });
        above = first.unwrap_or(above);
        settled_fill = settled.map_or(0, |found| found.above.fill);
    }
    LineState {
        fill: above.fill,
        settled_fill,
        status: if with_status && line < above.span.end(slot) {
            status(&above.span, slots, slot)
        } else {
            0
        },
    }
}

/// The filler lines above the lines `first..=last` of `win` together. Only the line below a block
/// has filler lines, so the lines between the blocks are not looked at.
pub(super) fn fill_between(win: LiveWindow<'_>, first: i32, last: i32) -> i32 {
    let lines_up = reovim_base::diff_state::diff_flags() & 0x1000 != 0;
    let mut total = 0;
    let mut line = first.max(1);
    while line <= last {
        // Without "linematch" no block is lined up.
        let shown = if lines_up {
            win.topline()..win.botline()
        } else {
            0..0
        };
        let next = window_diff(win, |diff, slot| {
            if hidden_query_acts(win) {
                Some(line)
            } else {
                diff.next_filler_line(slot, line, &shown)
            }
        });
        let Some((_, next)) = next else {
            break;
        };
        line = next;
        if line <= last {
            total += line_state(win, line, false).fill;
        }
        line += 1;
    }
    total
}

/// The filler lines above `line` of `win`, and how the line itself differs: 0 when it does not, -1 when it
/// changed and less when the other buffers do not have it.
pub fn reovim_diff_check_with_linestatus(win: LiveWindow<'_>, line: i32) -> (i32, i32) {
    let state = line_state(win, line, true);
    (state.fill, state.status)
}

/// The filler lines above `line` of `win`: 0 without "filler" in 'diffopt'.
#[inline]
pub fn reovim_diff_check_fill(win: LiveWindow<'_>, line: i32) -> i32 {
    if in_no_diff(win) || reovim_base::diff_state::diff_flags() & 1 == 0 {
        0
    } else {
        diff_fill(win, line)
    }
}
#[inline(never)]
fn diff_fill(win: LiveWindow<'_>, line: i32) -> i32 {
    line_state(win, line, false).fill.max(0)
}

pub(super) fn reovim_diff_fold_update(block: &BlockSpan, skip: usize) {
    for win in reovim_base::live_state::windows() {
        let slot = win
            .buffer()
            .and_then(|buffer| current_slot(buffer.raw()))
            .filter(|&slot| slot != skip);
        if let Some(slot) = slot {
            fold::reovim_fold_update(win.as_ptr(), block.line[slot], block.end(slot));
        }
    }
}

/// Has every window in diff mode of this tab page drawn again, with its filler lines above the
/// topline put right; `folds` also has its folds made again.
pub fn reovim_diff_redraw(folds: bool) {
    use reovim_state::typed_refs::{LiveWindowMut, win};
    let current = crate::value::window::host::curwin().raw();
    let mut other = None;
    let (mut max_current, mut max_other) = (false, false);
    reovim_base::editor_globals::set_need_diff_redraw(false);
    let mut redraw = |window: &mut LiveWindowMut<'_>| {
        let shown = window.as_ref();
        if shown.read(win::DIFF) == 0 || !reovim_buf_valid(shown.read(win::BUFFER).as_ptr()) {
            return;
        }
        reovim_upcall_l6s_redraw_later(shown, 35);
        let is_current = shown.raw() == current;
        if !is_current {
            other = Some(shown.raw());
        }
        if folds && fold::reovim_fold_method_diff(shown.as_ptr()) {
            fold::update_all(window);
        }
        let shown = window.as_ref();
        let fill = reovim_diff_check_fill(shown, shown.read(win::TOPLINE));
        let top = shown.read(win::TOPFILL);
        if (!is_current && top > 0) || fill > 0 {
            if top != fill {
                window.write(win::TOPFILL, fill);
            }
            if fill > top {
                max_current |= is_current;
                max_other |= !is_current;
            }
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(window.as_ref(), false);
        }
    };
    let mut next = crate::value::window::host::firstwin_live_mut();
    while let Some(mut window) = next {
        redraw(&mut window);
        next = window.into_next();
    }
    let current = crate::value::window::host::curwin();
    if let Some(other) = other.and_then(|other| LiveWindow::find(other.as_ptr()))
        && current.read(win::SCROLLBIND) != 0
    {
        if max_current {
            set_topline(other, current.to_mut());
        } else if max_other {
            set_topline(current, other.to_mut());
        }
    }
}
