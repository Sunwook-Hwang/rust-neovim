//! Undo saves keep branching and duplicate-line coalescing inside Rust.
use super::*;
use reovim_base::buffer_marks::BufferMarks;
use reovim_base::window_cursor::cursor;

/// Outcome of inspecting an existing undo entry during single-line save coalescing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CoalesceAction {
    Break,
    Match,
    Continue,
}

#[inline]
fn classify_coalesce_entry(
    is_bottom_entry: bool,
    top: i32,
    bottom: i32,
    size: i32,
    line_count: i32,
    buf_count: i32,
    save_top: i32,
) -> CoalesceAction {
    let line_count_changed = if !is_bottom_entry {
        let effective_bottom = if bottom == 0 { buf_count + 1 } else { bottom };
        top + size + 1 != effective_bottom
    } else {
        line_count != buf_count
    };
    let overlaps_multi_line = size > 1 && save_top >= top && save_top + 2 <= top + size + 1;
    if line_count_changed || overlaps_multi_line {
        CoalesceAction::Break
    } else if size == 1 && top == save_top {
        CoalesceAction::Match
    } else {
        CoalesceAction::Continue
    }
}

/// Buffer and bounds follow the Native undo save contract; callbacks may reload its text.
pub extern "C-unwind" fn reovim_undo_save_common(
    b: *mut c_void,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
) -> i32 {
    let Some(mut buf) = LiveBufferMut::find(b) else {
        return 0;
    };
    save_common(&mut buf, top, bottom, new_bottom, reload)
}

/// Saves the lines between `top` and `bottom` for undo; 0 when that failed.
pub fn save_common(
    buf: &mut LiveBufferMut<'_>,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
) -> i32 {
    if reload {
        // The undo history stays, the lines go.
        file::count_all_old_sizes(buf.as_ref());
    }
    if !reload {
        if !undo_allowed(buf.as_ref()) {
            return 0;
        }
        if buf.as_ptr() == current() {
            crate::change::notify::change_warning(buf.as_ref(), 0);
        }
        if bottom > buf.as_ref().line_count() + 1 {
            let msg = b"E881: Line count changed unexpectedly";
            reovim_base::upcalls::semsg(msg);
            return 0;
        }
    }
    save_lines(buf, top, bottom, new_bottom, reload, true)
}

/// [`save_common`] when it is clear that the text may change. CTRL-C ends it if it is `interruptible`.
pub(super) fn save_lines(
    buf: &mut LiveBufferMut<'_>,
    top: i32,
    bottom: i32,
    new_bottom: i32,
    reload: bool,
    interruptible: bool,
) -> i32 {
    let size = bottom - top - 1;
    if buf.read(buf::UNDO_SYNCED) {
        if !begin_step(buf) {
            buf.write(buf::UNDO_SYNCED, false);
            return 1;
        }
    } else {
        if undo_level(buf.as_ref()) < 0 {
            return 1;
        }
        if size == 1 && reuse_entry(buf, top, bottom, new_bottom) {
            return 1;
        }
        undo_bottom(buf);
    }
    let mut entry = Entry {
        top,
        ..Entry::default()
    };
    for line in top + 1..bottom {
        if interruptible {
            super::retired::fast_breakcheck();
            if reovim_base::editor_globals::got_int() {
                return 0;
            }
        }
        memline::save_line(buf, line, bottom - line, &mut entry.lines);
    }
    if size > 1 {
        entry.lines.finish();
    }
    let is_open = set_bottom(&mut entry, buf.as_ref().line_count(), bottom, new_bottom);
    steps::with_step_mut(buf.read(buf::U_NEWHEAD), |newest| {
        newest.push_entry(entry);
        if is_open {
            newest.bottom_entry = Some(newest.entries.len() - 1);
        }
        if reload {
            newest.flags |= 4;
        }
    });
    buf.write(buf::UNDO_SYNCED, false);
    super::retired::set_undo_undoes(false);
    1
}

/// Makes a new step the newest one of `buf`, after it dropped the steps that are more than
/// 'undolevels'. False when 'undolevels' allows none.
fn begin_step(buf: &mut LiveBufferMut<'_>) -> bool {
    buf.begin_change_step();
    let level = undo_level(buf.as_ref());
    let old = steps::with_steps_mut(|steps| make_room(steps, buf, level));
    if level < 0 {
        return false;
    }
    let curwin = current_window_mut();
    let cursor = cursor();
    let cursor_column = if curwin
        .as_ref()
        .is_some_and(|w| crate::upcalls::reovim_upcall_l5i_st_virtual_active(w.as_ref()))
        && cursor.extra > 0
    {
        crate::upcalls::reovim_upcall_l5c_getviscol()
    } else {
        -1
    };
    let sequence = buf.read(buf::U_SEQ_LAST).wrapping_add(1);
    let time = super::retired::os_time().cast_signed();
    buf.write(buf::U_SEQ_LAST, sequence);
    buf.write(buf::U_SEQ_CUR, sequence);
    buf.write(buf::U_TIME_CUR, time + 1);
    let header = Header {
        next: buf.read(buf::U_NEWHEAD),
        alternate: old,
        sequence,
        cursor,
        cursor_column,
        flags: i32::from(buf.read(buf::CHANGED) != 0)
            + if buf.as_ref().has_no_lines() { 2 } else { 0 },
        marks: buf.with_marks(BufferMarks::take_named),
        visual: buf.read(buf::VISUAL_AREA),
        time,
        ..Header::default()
    };
    steps::with_steps_mut(|steps| link_newest(steps, buf, header));
    true
}

/// Drops the oldest steps of `buf` until there are at most `level`. The step that was undone last
/// begins another way on from the same text: it is returned if it is still there, and nothing is
/// undone any more.
fn make_room(steps: &mut Steps, buf: &mut LiveBufferMut<'_>, level: i64) -> Option<UndoStepId> {
    let old = buf.read(buf::U_CURHEAD);
    if old.is_some() {
        buf.write(
            buf::U_NEWHEAD,
            steps.get(old).and_then(|header| header.next),
        );
        buf.write(buf::U_CURHEAD, None);
    }
    while i64::from(buf.read(buf::U_NUMHEAD)) > level
        && let Some(oldest) = buf.read(buf::U_OLDHEAD)
    {
        let mut last = oldest;
        while let Some(alternate) = steps.get(Some(last)).and_then(|header| header.alternate) {
            last = alternate;
        }
        if Some(oldest) == old {
            // The new step could not be joined to the branch.
            steps.free_branch(buf, oldest);
        } else if last == oldest {
            steps.free_step(buf, oldest);
        } else {
            steps.free_branch(buf, last);
        }
    }
    if level < 0
        && let Some(old) = old
    {
        steps.free_branch(buf, old);
    }
    old.filter(|&old| steps.get(Some(old)).is_some())
}

/// Puts `header`, whose `next` and `alternate` are set, into the tree of `buf`.
fn link_newest(steps: &mut Steps, buf: &mut LiveBufferMut<'_>, mut header: Header) {
    let (before, old) = (header.next, header.alternate);
    let alternate_previous = steps.get(old).and_then(|old| old.alternate_previous);
    header.alternate_previous = alternate_previous;
    let id = Some(steps.insert(header));
    if let Some(header) = steps.get_mut(alternate_previous) {
        header.alternate = id;
    }
    if let Some(header) = steps.get_mut(old) {
        header.alternate_previous = id;
        if buf.read(buf::U_OLDHEAD) == old {
            buf.write(buf::U_OLDHEAD, id);
        }
    }
    if let Some(header) = steps.get_mut(before) {
        header.previous = id;
    }
    buf.write(buf::U_NEWHEAD, id);
    if buf.read(buf::U_OLDHEAD).is_none() {
        buf.write(buf::U_OLDHEAD, id);
    }
    let count = buf.read(buf::U_NUMHEAD);
    buf.write(buf::U_NUMHEAD, count + 1);
}

/// Whether the line below `top` is one that the open step saved already and that no later entry
/// moved. Its entry then goes on, as the last one.
fn reuse_entry(buf: &mut LiveBufferMut<'_>, top: i32, bottom: i32, new_bottom: i32) -> bool {
    let newest = buf.read(buf::U_NEWHEAD);
    let line_count = buf.as_ref().line_count();
    let found = with_steps(|steps| {
        let header = steps
            .get(newest)
            .filter(|header| !header.entries.is_empty())
            .ok_or(())?;
        for (at, entry) in header.entries.iter().enumerate().rev().take(10) {
            match classify_coalesce_entry(
                header.bottom_entry == Some(at),
                entry.top,
                entry.bottom,
                entry.size(),
                entry.line_count,
                line_count,
                top,
            ) {
                CoalesceAction::Break => break,
                CoalesceAction::Match => {
                    return Ok(Some((at, at + 1 == header.entries.len())));
                }
                CoalesceAction::Continue => {}
            }
        }
        Ok(None)
    });
    let (at, is_last) = match found {
        Err(()) => {
            list_corrupt();
            return false;
        }
        Ok(None) => return false,
        Ok(Some(found)) => found,
    };
    if !is_last {
        // Lines that are added or deleted from now on belong to the entry that goes on.
        undo_bottom(buf);
        buf.write(buf::UNDO_SYNCED, false);
    }
    steps::with_step_mut(newest, |header| {
        // At most the ten entries that were looked at move.
        header.entries[at..].rotate_left(1);
        let last = header.entries.len() - 1;
        if set_bottom(&mut header.entries[last], line_count, bottom, new_bottom) {
            header.bottom_entry = Some(last);
        }
    });
    true
}

/// Fills in `e`'s bottom line for a save that ended at `bottom` (or `new_bottom`, if known).
/// Returns `true` when the bottom is still unknown: `e` then has to become the newest header's
/// `bottom_entry`, so `u_getbot` can compute it from the line count recorded here.
fn set_bottom(e: &mut Entry, line_count: i32, bottom: i32, new_bottom: i32) -> bool {
    if new_bottom != 0 {
        e.bottom = new_bottom;
    } else if bottom > line_count {
        e.bottom = 0;
    } else {
        e.line_count = line_count;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_coalesce_entry_rules() {
        // Exact single-line match
        assert_eq!(
            classify_coalesce_entry(false, 5, 7, 1, 10, 10, 5),
            CoalesceAction::Match
        );
        // Different single line continues scanning
        assert_eq!(
            classify_coalesce_entry(false, 5, 7, 1, 10, 10, 8),
            CoalesceAction::Continue
        );
        // Overlapping multi-line entry breaks scan
        assert_eq!(
            classify_coalesce_entry(false, 4, 8, 3, 10, 10, 5),
            CoalesceAction::Break
        );
        // Changed line count breaks scan
        assert_eq!(
            classify_coalesce_entry(true, 5, 0, 1, 10, 11, 5),
            CoalesceAction::Break
        );
    }

    #[test]
    fn set_bottom_known_past_end_and_pending() {
        let entry = || Entry {
            top: 2,
            bottom: -1,
            line_count: -1,
            ..Entry::default()
        };
        let mut e = entry();
        assert!(!set_bottom(&mut e, 10, 4, 7));
        assert_eq!((e.bottom, e.line_count), (7, -1));
        let mut e = entry();
        assert!(!set_bottom(&mut e, 10, 11, 0));
        assert_eq!((e.bottom, e.line_count), (0, -1));
        let mut e = entry();
        assert!(set_bottom(&mut e, 10, 4, 0));
        assert_eq!((e.bottom, e.line_count), (-1, 10));
    }
}
