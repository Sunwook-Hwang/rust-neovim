//! Modified ranges, changelist ownership and window invalidation compose directly in Rust.
use super::{retired, *};
use crate::value::marks::{Mark, View};

const KEEP_JUMPS: i32 = 1024;
const JUMP_CAPACITY: i32 = 100;
const TAB_DIFF_UPDATE: usize = 164;
const REDRAW_TOP: usize = 692;
const CURSOR_FOLDED: usize = 588;
const LAST_RELATIVE_LINE: usize = 192;
const LAST_CURSORLINE: usize = 160;
const NOT_VALID: i32 = 40;

/// # Safety
/// Buffer and all tab windows remain live across Native folding/diff callbacks.
pub unsafe fn change_common(buffer: *mut c_void, mut line: i32, column: i32, end: i32, extra: i32) {
    unsafe {
        let notify_ptr = &raw const retired::reovim_storage_notify_host;
        let c = &*(*notify_ptr).change();
        let w = &*c.window();
        let _v = &*c.views();
        let l = &*c.lifecycle();
        notify::reovim_change_modified(buffer, notify_ptr);
        let mut win = *w.first_win();
        while !win.is_null() {
            if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == buffer
                && *field::<i32>(win, crate::value::window::WIN_DIFF) != 0
                && super::retired::diff_internal() != 0
            {
                *field::<i32>(*w.current_tab(), TAB_DIFF_UPDATE) = 1;
                retired::diff_update_line(line);
            }
            win = *field::<*mut c_void>(win, crate::value::window::WIN_NEXT);
        }
        if *l.command_flags() & KEEP_JUMPS == 0 {
            let mut view = View {
                top_offset: i32::MAX,
                skipcol: 0,
            };
            let current = *w.current_win();
            if *field::<*mut c_void>(current, crate::value::window::WIN_BUFFER) == buffer
                && line >= *field::<i32>(current, crate::value::window::WIN_TOPLINE)
                && line <= *field::<i32>(current, crate::value::window::WIN_BOTLINE)
            {
                view = View {
                    top_offset: (*field::<Position>(current, w.win_cursor())).line
                        - *field::<i32>(current, crate::value::window::WIN_TOPLINE),
                    skipcol: *field::<i32>(current, crate::value::window::WIN_SKIPCOL),
                };
            }
            let last = field::<Mark>(buffer, 1544_usize);
            allocation::reovim_xfree((*last).additional, c.allocation());
            ptr::write(
                last,
                Mark {
                    position: Position {
                        line,
                        col: column,
                        extra: 0,
                    },
                    number: *field::<i32>(buffer, 0_usize),
                    timestamp: crate::os_time::entry_os_time(),
                    view,
                    additional: ptr::null_mut(),
                },
            );
            let length = field::<i32>(buffer, 5584_usize);
            let changes = field::<Mark>(buffer, 1584_usize);
            let new_change = field::<bool>(buffer, super::super::undo::save::B_NEW_CHANGE);
            if *new_change || *length == 0 {
                let add = if *length == 0 {
                    true
                } else {
                    let previous = (*changes.add(*length as usize - 1)).position;
                    if previous.line != line {
                        true
                    } else {
                        let mut columns = retired::comp_textwidth(false);
                        if columns == 0 {
                            columns = 79;
                        }
                        previous.col + columns < column || column + columns < previous.col
                    }
                };
                if add {
                    *new_change = false;
                    if *length == JUMP_CAPACITY {
                        *length = JUMP_CAPACITY - 1;
                        ptr::copy(changes.add(1), changes, *length as usize);
                        let mut tab = *w.first_tab();
                        while !tab.is_null() {
                            let mut win = if tab == *w.current_tab() {
                                *w.first_win()
                            } else {
                                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                            };
                            while !win.is_null() {
                                let index = field::<i32>(win, 8992_usize);
                                if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
                                    == buffer
                                    && *index > 0
                                {
                                    *index -= 1;
                                }
                                win = *field::<*mut c_void>(win, crate::value::window::WIN_NEXT);
                            }
                            tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
                        }
                    }
                    let mut tab = *w.first_tab();
                    while !tab.is_null() {
                        let mut win = if tab == *w.current_tab() {
                            *w.first_win()
                        } else {
                            *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
                        };
                        while !win.is_null() {
                            let index = field::<i32>(win, 8992_usize);
                            if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
                                == buffer
                                && *index == *length
                            {
                                *index += 1;
                            }
                            win = *field::<*mut c_void>(win, crate::value::window::WIN_NEXT);
                        }
                        tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
                    }
                    *length += 1;
                }
            }
            ptr::write(changes.add(*length as usize - 1), ptr::read(last));
            if *field::<*mut c_void>(*w.current_win(), crate::value::window::WIN_BUFFER) == buffer {
                *field::<i32>(*w.current_win(), 8992_usize) = *length;
            }
        }
        if *field::<*mut c_void>(*w.current_win(), crate::value::window::WIN_BUFFER) == buffer
            && *w.visual_active()
        {
            retired::check_visual_pos();
        }
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            let mut win = if tab == *w.current_tab() {
                *w.first_win()
            } else {
                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, crate::value::window::WIN_BUFFER) == buffer {
                    let redraw = field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE);
                    if !*(&raw const retired::redraw_not_allowed).cast::<bool>()
                        && *redraw < views::UPD_VALID
                    {
                        *redraw = views::UPD_VALID;
                    }
                    if extra != 0 && *field::<i32>(win, REDRAW_TOP) != 0 {
                        crate::screen::retired::redraw_later(win, NOT_VALID);
                    }
                    let mut last = end + extra - 1;
                    let top = *field::<i32>(win, crate::value::window::WIN_TOPLINE);
                    let skip = field::<i32>(win, crate::value::window::WIN_SKIPCOL);
                    if *skip > 0
                        && (last < top
                            || (top >= line
                                && top < end
                                && retired::linetabsize_eol(win, top)
                                    <= *skip + retired::sms_marker_overlap(win, -1)))
                    {
                        *skip = 0;
                    }
                    retired::foldUpdate(win, line, last);
                    let folded = retired::fold(win, line, &mut line, ptr::null_mut());
                    if (*field::<Position>(win, w.win_cursor())).line == line {
                        *field::<bool>(win, CURSOR_FOLDED) = folded;
                    }
                    let folded = retired::fold(win, last, ptr::null_mut(), &mut last);
                    if (*field::<Position>(win, w.win_cursor())).line == last {
                        *field::<bool>(win, CURSOR_FOLDED) = folded;
                    }
                    views::reovim_change_invalidate_window(
                        win,
                        line,
                        column,
                        end,
                        extra,
                        c.views(),
                    );
                    if retired::has_folding(win) {
                        retired::set_topline(
                            win,
                            *field::<i32>(win, crate::value::window::WIN_TOPLINE),
                        );
                    }
                    if *field::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0
                        && extra != 0
                    {
                        *field::<i32>(win, LAST_RELATIVE_LINE) = 0;
                    }
                    let cursorline = field::<i32>(win, LAST_CURSORLINE);
                    if *field::<i32>(win, crate::value::window::WIN_CURSORLINE) != 0
                        && *cursorline >= line
                    {
                        if *cursorline < end {
                            *cursorline = 0;
                        } else {
                            *cursorline += extra;
                        }
                    }
                }
                let search_cursor_line =
                    (&raw mut retired::search_hl_has_cursor_lnum).cast::<i32>();
                if win == *w.current_win() && extra != 0 && *search_cursor_line >= line {
                    *search_cursor_line += extra;
                }
                win = *field::<*mut c_void>(win, crate::value::window::WIN_NEXT);
            }
            tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
        }
        retired::set_must_redraw(views::UPD_VALID);
        let current = *w.current_win();
        let cursor = (*field::<Position>(current, w.win_cursor())).line;
        if *(&raw const retired::last_cursormoved_win).cast::<*mut c_void>() == current
            && *field::<*mut c_void>(current, crate::value::window::WIN_BUFFER) == buffer
            && line <= cursor
            && end + extra.abs() > cursor
        {
            (*(&raw mut retired::last_cursormoved).cast::<Position>()).line = 0;
        }
    }
}
