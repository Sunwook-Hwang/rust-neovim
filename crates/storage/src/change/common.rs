//! Modified ranges, changelist ownership and window invalidation compose directly in Rust.
use super::retired;
use super::*;
use abi_types::{Mark, MarkView as View};

const KEEP_JUMPS: i32 = 1024;
const NOT_VALID: i32 = 40;

/// Whether two changes in one line are more than a screen line apart.
fn far_apart(newest: Position, column: i32, textwidth: i32) -> bool {
    let columns = if textwidth == 0 { 79 } else { textwidth };
    newest.col + columns < column || column + columns < newest.col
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
        notify::reovim_change_modified(buffer);
        let mut in_diff_mode = false;
        buf_ref.for_each_window(|win| in_diff_mode |= win.read(win::DIFF) != 0);
        if in_diff_mode && retired::diff_internal() != 0 {
            for win in reovim_base::live_state::windows() {
                if win.buffer() == Some(buf_ref) && win.read(win::DIFF) != 0 {
                    if let Some(tab) = reovim_base::live_state::current_tab() {
                        tab.update_diff(|diff| diff.update = true);
                    }
                    retired::diff_update_line(line);
                }
            }
        }
        if reovim_base::live_state::command_modifiers() & KEEP_JUMPS == 0 {
            let mut view = View::NONE;
            let mut current = super::curwin_mut();
            let is_current = current.read(win::BUFFER) == buffer;
            if is_current
                && line >= current.read(win::TOPLINE)
                && line <= current.read(win::BOTLINE)
            {
                view = View {
                    top_offset: current.read(win::CURSOR).line - current.read(win::TOPLINE),
                    skipcol: current.read(win::SKIPCOL),
                };
            }
            let last = Mark {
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
            let mut buf_mut = LiveBufferMut::from_raw(buffer).expect("a live buffer");
            let newest = buf_mut.record_change(last, |newest| {
                far_apart(newest, column, retired::comp_textwidth(false))
            });
            let index = newest.index as i32;
            if newest.added {
                buf_ref.for_each_window(|win| {
                    let mut at = win.read(win::CHANGELIST_INDEX);
                    if newest.shifted && at > 0 {
                        at -= 1;
                    }
                    if at == index {
                        at += 1;
                    }
                    win.write(win::CHANGELIST_INDEX, at);
                });
            }
            if is_current {
                current.write(win::CHANGELIST_INDEX, index + 1);
            }
        }
        if reovim_base::editor_globals::visual_active()
            && super::curwin().read(win::BUFFER) == buffer
        {
            retired::check_visual_pos();
        }
        // The current window has a part below that asks for `line` as the windows before it left it.
        let is_current = super::curwin().read(win::BUFFER) == buffer;
        let mut shown = buf_ref.windows();
        let mut every = reovim_base::live_state::all_windows();
        let windows = core::iter::from_fn(|| {
            if is_current {
                shown.next()
            } else {
                every.next()
            }
        });
        for window in windows {
            let win = window.raw();
            let win_ptr = win.as_ptr();
            if win.read(win::BUFFER) == buffer {
                let redraw = win.field(win::REDRAW_TYPE);
                if !reovim_base::editor_globals::redraw_not_allowed() && *redraw < views::UPD_VALID
                {
                    *redraw = views::UPD_VALID;
                }
                if extra != 0 && win.read(win::REDRAW_TOP) != 0 {
                    retired::redraw_later(window, NOT_VALID);
                }
                let mut last = end + extra - 1;
                let top = win.read(win::TOPLINE);
                let skip = win.field(win::SKIPCOL);
                if *skip > 0
                    && (last < top
                        || (top >= line
                            && top < end
                            && retired::linetabsize_eol(window, top)
                                <= *skip + retired::sms_marker_overlap(window, -1)))
                {
                    *skip = 0;
                }
                retired::foldUpdate(win_ptr, line, last);
                let has_folding = retired::has_folding(window);
                let folded = has_folding
                    && retired::fold(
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
                let folded = has_folding
                    && retired::fold(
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
                views::invalidate_window(window, line, column, end, extra);
                if has_folding {
                    retired::set_topline(window, win.read(win::TOPLINE));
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
        assert!(!far_apart(p, 20, 0));
        assert!(!far_apart(p, 84, 0));
        assert!(far_apart(p, 85, 0));
        assert!(far_apart(p, 20, 10));
    }

    #[test]
    fn cursorline_adjustment() {
        assert_eq!(adjust_cursorline(3, 5, 8, 2), 3);
        assert_eq!(adjust_cursorline(6, 5, 8, 2), 0);
        assert_eq!(adjust_cursorline(8, 5, 8, 2), 10);
        assert_eq!(adjust_cursorline(10, 5, 8, -2), 8);
    }
}
