//! Modified ranges, changelist ownership and window invalidation compose directly in Rust.
use super::*;
use crate::value::marks::{Mark, MarkHost, View};
#[repr(C)]
pub struct CommonHost {
    pub notify: *const notify::NotifyHost,
    pub marks: *const MarkHost,
    pub keep_jumps: i32,
    pub jump_capacity: i32,
    pub tab_diff_update: usize,
    pub redraw_top: usize,
    pub cursor_folded: usize,
    pub last_relative_line: usize,
    pub last_cursorline: usize,
    pub redraw_not_allowed: *const bool,
    pub search_cursor_line: *mut i32,
    pub last_moved_window: *const *mut c_void,
    pub last_moved: *mut Position,
    pub not_valid: i32,
    pub diff_update: unsafe extern "C" fn(i32),
    pub text_width: unsafe extern "C" fn(bool) -> i32,
    pub check_visual: unsafe extern "C" fn(),
    pub line_size: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub overlap: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub update_fold: unsafe extern "C" fn(*mut c_void, i32, i32),
    pub fold: unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
    pub has_folding: unsafe extern "C" fn(*mut c_void) -> bool,
    pub set_topline: unsafe extern "C" fn(*mut c_void, i32),
    pub must_redraw: unsafe extern "C" fn(i32),
}
/// # Safety
/// Buffer and all tab windows remain live across Native folding/diff callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_common(
    buffer: *mut c_void,
    mut line: i32,
    column: i32,
    end: i32,
    extra: i32,
    host: *const CommonHost,
) {
    unsafe {
        let h = &*host;
        let c = &*(*h.notify).change;
        let w = &*c.window;
        let v = &*c.views;
        let marks = &*h.marks;
        let l = &*c.lifecycle;
        notify::reovim_change_modified(buffer, h.notify);
        let mut win = *w.first_win;
        while !win.is_null() {
            if *field::<*mut c_void>(win, w.win_buffer) == buffer
                && *field::<i32>(win, w.win_diff) != 0
                && (v.diff_internal)() != 0
            {
                *field::<i32>(*w.current_tab, h.tab_diff_update) = 1;
                (h.diff_update)(line);
            }
            win = *field::<*mut c_void>(win, w.win_next);
        }
        if *l.command_flags & h.keep_jumps == 0 {
            let mut view = View {
                top_offset: i32::MAX,
                skipcol: 0,
            };
            let current = *w.current_win;
            if *field::<*mut c_void>(current, w.win_buffer) == buffer
                && line >= *field::<i32>(current, w.win_topline)
                && line <= *field::<i32>(current, w.win_botline)
            {
                view = View {
                    top_offset: (*field::<Position>(current, w.win_cursor)).line
                        - *field::<i32>(current, w.win_topline),
                    skipcol: *field::<i32>(current, w.win_skipcol),
                };
            }
            let last = field::<Mark>(buffer, marks.buf_last_change);
            allocation::reovim_xfree((*last).additional, c.allocation);
            ptr::write(
                last,
                Mark {
                    position: Position {
                        line,
                        col: column,
                        extra: 0,
                    },
                    number: *field::<i32>(buffer, marks.buf_handle),
                    timestamp: (marks.time)(),
                    view,
                    additional: ptr::null_mut(),
                },
            );
            let length = field::<i32>(buffer, marks.buf_changes_len);
            let changes = field::<Mark>(buffer, marks.buf_changes);
            let new_change = field::<bool>(buffer, (*(*c.undo).save).new_change);
            if *new_change || *length == 0 {
                let add = if *length == 0 {
                    true
                } else {
                    let previous = (*changes.add(*length as usize - 1)).position;
                    if previous.line != line {
                        true
                    } else {
                        let mut columns = (h.text_width)(false);
                        if columns == 0 {
                            columns = 79;
                        }
                        previous.col + columns < column || column + columns < previous.col
                    }
                };
                if add {
                    *new_change = false;
                    if *length == h.jump_capacity {
                        *length = h.jump_capacity - 1;
                        ptr::copy(changes.add(1), changes, *length as usize);
                        let mut tab = *w.first_tab;
                        while !tab.is_null() {
                            let mut win = if tab == *w.current_tab {
                                *w.first_win
                            } else {
                                *field::<*mut c_void>(tab, w.tab_first)
                            };
                            while !win.is_null() {
                                let index = field::<i32>(win, marks.win_change_idx);
                                if *field::<*mut c_void>(win, w.win_buffer) == buffer && *index > 0
                                {
                                    *index -= 1;
                                }
                                win = *field::<*mut c_void>(win, w.win_next);
                            }
                            tab = *field::<*mut c_void>(tab, w.tab_next);
                        }
                    }
                    let mut tab = *w.first_tab;
                    while !tab.is_null() {
                        let mut win = if tab == *w.current_tab {
                            *w.first_win
                        } else {
                            *field::<*mut c_void>(tab, w.tab_first)
                        };
                        while !win.is_null() {
                            let index = field::<i32>(win, marks.win_change_idx);
                            if *field::<*mut c_void>(win, w.win_buffer) == buffer
                                && *index == *length
                            {
                                *index += 1;
                            }
                            win = *field::<*mut c_void>(win, w.win_next);
                        }
                        tab = *field::<*mut c_void>(tab, w.tab_next);
                    }
                    *length += 1;
                }
            }
            ptr::write(changes.add(*length as usize - 1), ptr::read(last));
            if *field::<*mut c_void>(*w.current_win, w.win_buffer) == buffer {
                *field::<i32>(*w.current_win, marks.win_change_idx) = *length;
            }
        }
        if *field::<*mut c_void>(*w.current_win, w.win_buffer) == buffer && *w.visual_active {
            (h.check_visual)();
        }
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            let mut win = if tab == *w.current_tab {
                *w.first_win
            } else {
                *field::<*mut c_void>(tab, w.tab_first)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, w.win_buffer) == buffer {
                    let redraw = field::<i32>(win, w.win_redraw_type);
                    if !*h.redraw_not_allowed && *redraw < v.valid_code {
                        *redraw = v.valid_code;
                    }
                    if extra != 0 && *field::<i32>(win, h.redraw_top) != 0 {
                        (v.redraw)(win, h.not_valid);
                    }
                    let mut last = end + extra - 1;
                    let top = *field::<i32>(win, w.win_topline);
                    let skip = field::<i32>(win, w.win_skipcol);
                    if *skip > 0
                        && (last < top
                            || (top >= line
                                && top < end
                                && (h.line_size)(win, top) <= *skip + (h.overlap)(win, -1)))
                    {
                        *skip = 0;
                    }
                    (h.update_fold)(win, line, last);
                    let folded = (h.fold)(win, line, &mut line, ptr::null_mut());
                    if (*field::<Position>(win, w.win_cursor)).line == line {
                        *field::<bool>(win, h.cursor_folded) = folded;
                    }
                    let folded = (h.fold)(win, last, ptr::null_mut(), &mut last);
                    if (*field::<Position>(win, w.win_cursor)).line == last {
                        *field::<bool>(win, h.cursor_folded) = folded;
                    }
                    views::reovim_change_invalidate_window(win, line, column, end, extra, c.views);
                    if (h.has_folding)(win) {
                        (h.set_topline)(win, *field::<i32>(win, w.win_topline));
                    }
                    if *field::<i32>(win, w.win_relativenumber) != 0 && extra != 0 {
                        *field::<i32>(win, h.last_relative_line) = 0;
                    }
                    let cursorline = field::<i32>(win, h.last_cursorline);
                    if *field::<i32>(win, w.win_cursorline) != 0 && *cursorline >= line {
                        if *cursorline < end {
                            *cursorline = 0;
                        } else {
                            *cursorline += extra;
                        }
                    }
                }
                if win == *w.current_win && extra != 0 && *h.search_cursor_line >= line {
                    *h.search_cursor_line += extra;
                }
                win = *field::<*mut c_void>(win, w.win_next);
            }
            tab = *field::<*mut c_void>(tab, w.tab_next);
        }
        (h.must_redraw)(v.valid_code);
        let current = *w.current_win;
        let cursor = (*field::<Position>(current, w.win_cursor)).line;
        if *h.last_moved_window == current
            && *field::<*mut c_void>(current, w.win_buffer) == buffer
            && line <= cursor
            && end + extra.abs() > cursor
        {
            (*h.last_moved).line = 0;
        }
    }
}
