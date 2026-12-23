//! Modified ranges, changelist ownership and window invalidation compose directly in Rust.
use super::retired;
use super::*;
use abi_types::{Mark, MarkView as View};

const KEEP_JUMPS: i32 = 1024;
const JUMP_CAPACITY: i32 = 100;
const NOT_VALID: i32 = 40;

fn should_add_changelist_entry(
    previous: Option<Position>,
    line: i32,
    column: i32,
    textwidth: i32,
) -> bool {
    let Some(prev) = previous else {
        return true;
    };
    if prev.line != line {
        return true;
    }
    let columns = if textwidth == 0 { 79 } else { textwidth };
    prev.col + columns < column || column + columns < prev.col
}

fn adjust_cursorline(last_cursorline: i32, line: i32, end: i32, extra: i32) -> i32 {
    if last_cursorline < line {
        last_cursorline
    } else if last_cursorline < end {
        0
    } else {
        last_cursorline + extra
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ChangelistUpdate {
    shifted: bool,
    appended: bool,
    pre_increment_len: i32,
}

fn record_changelist_mark(
    changes: &mut [Mark; JUMP_CAPACITY as usize],
    length: &mut i32,
    new_change: &mut bool,
    mark: Mark,
    textwidth: impl FnOnce() -> i32,
) -> ChangelistUpdate {
    let mut shifted = false;
    let mut appended = false;
    let mut pre_increment_len = *length;
    if *new_change || *length == 0 {
        let previous = (*length > 0).then(|| changes[*length as usize - 1].position);
        let add = match previous {
            None => true,
            Some(prev) if prev.line != mark.position.line => true,
            Some(prev) => should_add_changelist_entry(
                Some(prev),
                mark.position.line,
                mark.position.col,
                textwidth(),
            ),
        };
        if add {
            *new_change = false;
            appended = true;
            if *length == JUMP_CAPACITY {
                shifted = true;
                *length = JUMP_CAPACITY - 1;
                changes.copy_within(1..JUMP_CAPACITY as usize, 0);
            }
            pre_increment_len = *length;
            *length += 1;
        }
    }
    changes[*length as usize - 1] = mark;
    ChangelistUpdate {
        shifted,
        appended,
        pre_increment_len,
    }
}

/// Records a change of `line..end` (shifting later lines by `extra`) in `buf_ref`'s changelist
/// and invalidates every window that shows it.
pub fn change_common(buf_ref: LiveBuffer<'_>, mut line: i32, column: i32, end: i32, extra: i32) {
    // SAFETY: `buf_ref` is a live buffer; the Native tab/window chains and option globals are
    // live on the main thread across the folding/diff callbacks.
    unsafe {
        let buffer = buf_ref.as_ptr();
        notify::reovim_change_modified(buffer);
        for win in WindowIter::from_raw(reovim_base::live_state::first_window_ptr()) {
            if win.read(win::BUFFER) == buffer
                && win.read(win::DIFF) != 0
                && retired::diff_internal() != 0
            {
                TabpageRef::from_raw_unchecked(reovim_base::live_state::current_tabpage_ptr())
                    .write(tab::DIFF_UPDATE, 1);
                retired::diff_update_line(line);
            }
        }
        if reovim_base::live_state::command_modifiers() & KEEP_JUMPS == 0 {
            let mut view = View {
                top_offset: i32::MAX,
                skipcol: 0,
            };
            let current = super::curwin();
            if current.read(win::BUFFER) == buffer
                && line >= current.read(win::TOPLINE)
                && line <= current.read(win::BOTLINE)
            {
                view = View {
                    top_offset: current.read(win::CURSOR).line - current.read(win::TOPLINE),
                    skipcol: current.read(win::SKIPCOL),
                };
            }
            let last = &mut *buf_ref.field_ptr(buf::LAST_CHANGE).cast::<Mark>();
            allocation::reovim_xfree(last.additional);
            *last = Mark {
                position: Position {
                    line,
                    col: column,
                    extra: 0,
                },
                number: buf_ref.read(buf::NUMBER),
                timestamp: retired::undo_os_time(),
                view,
                additional: ptr::null_mut(),
            };
            let length = &mut *buf_ref.field_ptr(buf::CHANGE_COUNT);
            let changes = &mut *buf_ref
                .field_ptr(buf::CHANGE_MARKS)
                .cast::<[Mark; JUMP_CAPACITY as usize]>();
            let new_change = &mut *buf_ref.field_ptr(buf::NEW_CHANGE);
            let update = record_changelist_mark(changes, length, new_change, *last, || {
                retired::comp_textwidth(false)
            });
            if update.appended {
                for tab in TabpageIter::from_raw(reovim_base::live_state::first_tabpage_ptr()) {
                    for win in tab.windows(
                        reovim_base::live_state::current_tabpage_ptr(),
                        reovim_base::live_state::first_window_ptr(),
                    ) {
                        if win.read(win::BUFFER) == buffer {
                            let index = win.field(win::CHANGELIST_INDEX);
                            if update.shifted && *index > 0 {
                                *index -= 1;
                            }
                            if *index == update.pre_increment_len {
                                *index += 1;
                            }
                        }
                    }
                }
            }
            let mut curwin = super::curwin_mut();
            if curwin.read(win::BUFFER) == buffer {
                curwin.write(win::CHANGELIST_INDEX, *length);
            }
        }
        if super::curwin().read(win::BUFFER) == buffer
            && reovim_base::editor_globals::visual_active()
        {
            retired::check_visual_pos();
        }
        for tab in TabpageIter::from_raw(reovim_base::live_state::first_tabpage_ptr()) {
            for win in tab.windows(
                reovim_base::live_state::current_tabpage_ptr(),
                reovim_base::live_state::first_window_ptr(),
            ) {
                let win_ptr = win.as_ptr();
                if win.read(win::BUFFER) == buffer {
                    let redraw = win.field(win::REDRAW_TYPE);
                    if !reovim_base::editor_globals::redraw_not_allowed()
                        && *redraw < views::UPD_VALID
                    {
                        *redraw = views::UPD_VALID;
                    }
                    if extra != 0 && win.read(win::REDRAW_TOP) != 0 {
                        retired::redraw_later(win_ptr, NOT_VALID);
                    }
                    let mut last = end + extra - 1;
                    let top = win.read(win::TOPLINE);
                    let skip = win.field(win::SKIPCOL);
                    if *skip > 0
                        && (last < top
                            || (top >= line
                                && top < end
                                && retired::linetabsize_eol(win_ptr, top)
                                    <= *skip + retired::sms_marker_overlap(win_ptr, -1)))
                    {
                        *skip = 0;
                    }
                    retired::foldUpdate(win_ptr, line, last);
                    let folded = retired::fold(
                        win_ptr,
                        line,
                        &mut line,
                        ptr::null_mut(),
                        false,
                        ptr::null_mut(),
                    );
                    if win.read(win::CURSOR).line == line {
                        win.write(win::CLINE_FOLDED, folded);
                    }
                    let folded = retired::fold(
                        win_ptr,
                        last,
                        ptr::null_mut(),
                        &mut last,
                        false,
                        ptr::null_mut(),
                    );
                    if win.read(win::CURSOR).line == last {
                        win.write(win::CLINE_FOLDED, folded);
                    }
                    views::invalidate_window(win.as_live(), line, column, end, extra);
                    if retired::has_folding(win_ptr) != 0 {
                        retired::set_topline(win_ptr, win.read(win::TOPLINE));
                    }
                    if win.read(win::RELATIVENUMBER) != 0 && extra != 0 {
                        win.write(win::LAST_CURSOR_LNUM_RNU, 0);
                    }
                    let cursorline = win.field(win::LAST_CURSORLINE);
                    if win.read(win::CURSORLINE) != 0 {
                        *cursorline = adjust_cursorline(*cursorline, line, end, extra);
                    }
                }
                let search_cursor_line = reovim_base::editor_globals::search_hl_has_cursor_lnum();
                if win_ptr == reovim_base::live_state::current_window_ptr()
                    && extra != 0
                    && search_cursor_line >= line
                {
                    reovim_base::editor_globals::set_search_hl_has_cursor_lnum(
                        search_cursor_line + extra,
                    );
                }
            }
        }
        retired::set_must_redraw(views::UPD_VALID);
        let current = super::curwin();
        let cursor = current.read(win::CURSOR).line;
        if reovim_base::live_state::last_cursormoved_window_ptr() == current.as_ptr()
            && current.read(win::BUFFER) == buffer
            && line <= cursor
            && end + extra.abs() > cursor
        {
            reovim_base::editor_globals::LAST_CURSORMOVED.update(|p| p.line = 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelist_entry_decision() {
        let p = Position {
            line: 10,
            col: 5,
            extra: 0,
        };
        assert!(should_add_changelist_entry(None, 10, 5, 0));
        assert!(should_add_changelist_entry(Some(p), 11, 5, 0));
        assert!(!should_add_changelist_entry(Some(p), 10, 20, 0));
        assert!(should_add_changelist_entry(Some(p), 10, 90, 0));
        assert!(should_add_changelist_entry(Some(p), 10, 20, 10));
    }

    #[test]
    fn cursorline_adjustment() {
        assert_eq!(adjust_cursorline(3, 5, 8, 2), 3);
        assert_eq!(adjust_cursorline(6, 5, 8, 2), 0);
        assert_eq!(adjust_cursorline(8, 5, 8, 2), 10);
        assert_eq!(adjust_cursorline(10, 5, 8, -2), 8);
    }

    #[test]
    fn record_changelist_mark_shifts_at_capacity() {
        let dummy_mark = |line: i32| Mark {
            position: Position {
                line,
                col: 0,
                extra: 0,
            },
            number: 1,
            timestamp: 0,
            view: View {
                top_offset: i32::MAX,
                skipcol: 0,
            },
            additional: ptr::null_mut(),
        };
        let mut changes = [dummy_mark(0); JUMP_CAPACITY as usize];
        for (i, slot) in changes.iter_mut().enumerate() {
            slot.position.line = i as i32 + 1;
        }
        let mut length = JUMP_CAPACITY;
        let mut new_change = true;
        let update = record_changelist_mark(
            &mut changes,
            &mut length,
            &mut new_change,
            dummy_mark(999),
            || 0,
        );
        assert!(update.shifted);
        assert!(update.appended);
        assert_eq!(update.pre_increment_len, JUMP_CAPACITY - 1);
        assert_eq!(length, JUMP_CAPACITY);
        assert!(!new_change);
        assert_eq!(changes[0].position.line, 2);
        assert_eq!(changes[JUMP_CAPACITY as usize - 1].position.line, 999);
    }
}
