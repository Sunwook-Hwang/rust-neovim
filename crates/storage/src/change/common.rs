//! Modified ranges, changelist ownership and window invalidation compose directly in Rust.
use super::retired::{self, glob};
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

/// Records a change of `line..end` (shifting later lines by `extra`) in `buf_ref`'s changelist
/// and invalidates every window that shows it.
pub fn change_common(buf_ref: LiveBuffer<'_>, mut line: i32, column: i32, end: i32, extra: i32) {
    // SAFETY: `buf_ref` is a live buffer; the Native tab/window chains and option globals are
    // live on the main thread across the folding/diff callbacks.
    unsafe {
        let buffer = buf_ref.as_ptr();
        let buf_ref = buf_ref.raw();
        notify::reovim_change_modified(buffer);
        for win in WindowIter::from_raw(*window::first_win()) {
            if win.read(win::BUFFER) == buffer
                && win.read(win::DIFF) != 0
                && retired::diff_internal() != 0
            {
                TabpageRef::from_raw_unchecked(*glob::CURRENT_TAB.ptr()).write(tab::DIFF_UPDATE, 1);
                retired::diff_update_line(line);
            }
        }
        if *glob::CMDMOD.ptr() & KEEP_JUMPS == 0 {
            let mut view = View {
                top_offset: i32::MAX,
                skipcol: 0,
            };
            let current = WindowRef::from_raw_unchecked(*window::current_win());
            if current.read(win::BUFFER) == buffer
                && line >= current.read(win::TOPLINE)
                && line <= current.read(win::BOTLINE)
            {
                view = View {
                    top_offset: current.read(win::CURSOR).line - current.read(win::TOPLINE),
                    skipcol: current.read(win::SKIPCOL),
                };
            }
            let last = buf_ref.field(buf::LAST_CHANGE).cast::<Mark>();
            allocation::reovim_xfree((*last).additional);
            ptr::write(
                last,
                Mark {
                    position: Position {
                        line,
                        col: column,
                        extra: 0,
                    },
                    number: buf_ref.read(buf::NUMBER),
                    timestamp: retired::undo_os_time(),
                    view,
                    additional: ptr::null_mut(),
                },
            );
            let length = buf_ref.field(buf::CHANGE_COUNT);
            let changes = buf_ref.field(buf::CHANGE_MARKS).cast::<Mark>();
            let new_change = buf_ref.field(buf::NEW_CHANGE);
            if *new_change || *length == 0 {
                let previous = if *length == 0 {
                    None
                } else {
                    Some((*changes.add(*length as usize - 1)).position)
                };
                let add = match previous {
                    None => true,
                    Some(prev) if prev.line != line => true,
                    Some(prev) => should_add_changelist_entry(
                        Some(prev),
                        line,
                        column,
                        retired::comp_textwidth(false),
                    ),
                };
                if add {
                    *new_change = false;
                    if *length == JUMP_CAPACITY {
                        *length = JUMP_CAPACITY - 1;
                        ptr::copy(changes.add(1), changes, *length as usize);
                        for tab in TabpageIter::from_raw(*glob::FIRST_TAB.ptr()) {
                            for win in tab.windows(*glob::CURRENT_TAB.ptr(), *window::first_win()) {
                                let index = win.field(win::CHANGELIST_INDEX);
                                if win.read(win::BUFFER) == buffer && *index > 0 {
                                    *index -= 1;
                                }
                            }
                        }
                    }
                    for tab in TabpageIter::from_raw(*glob::FIRST_TAB.ptr()) {
                        for win in tab.windows(*glob::CURRENT_TAB.ptr(), *window::first_win()) {
                            let index = win.field(win::CHANGELIST_INDEX);
                            if win.read(win::BUFFER) == buffer && *index == *length {
                                *index += 1;
                            }
                        }
                    }
                    *length += 1;
                }
            }
            ptr::write(changes.add(*length as usize - 1), ptr::read(last));
            let curwin = WindowRef::from_raw_unchecked(*window::current_win());
            if curwin.read(win::BUFFER) == buffer {
                curwin.write(win::CHANGELIST_INDEX, *length);
            }
        }
        if WindowRef::from_raw_unchecked(*window::current_win()).read(win::BUFFER) == buffer
            && *window::visual_active()
        {
            retired::check_visual_pos();
        }
        for tab in TabpageIter::from_raw(*glob::FIRST_TAB.ptr()) {
            for win in tab.windows(*glob::CURRENT_TAB.ptr(), *window::first_win()) {
                let win_ptr = win.as_ptr();
                if win.read(win::BUFFER) == buffer {
                    let redraw = win.field(win::REDRAW_TYPE);
                    if !*glob::REDRAW_NOT_ALLOWED.ptr() && *redraw < views::UPD_VALID {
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
                if win_ptr == *window::current_win() && extra != 0 && search_cursor_line >= line {
                    reovim_base::editor_globals::set_search_hl_has_cursor_lnum(
                        search_cursor_line + extra,
                    );
                }
            }
        }
        retired::set_must_redraw(views::UPD_VALID);
        let current = WindowRef::from_raw_unchecked(*window::current_win());
        let cursor = current.read(win::CURSOR).line;
        if *glob::LAST_CURSORMOVED_WIN.ptr() == current.as_ptr()
            && current.read(win::BUFFER) == buffer
            && line <= cursor
            && end + extra.abs() > cursor
        {
            (*glob::LAST_CURSORMOVED.ptr()).line = 0;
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
}
