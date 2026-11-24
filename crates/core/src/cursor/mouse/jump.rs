//! Mouse focus/drag controller; persistent state is shared with the Native mouse owner.
use super::*;
#[repr(C)]
pub struct State {
    pub status_offset: i32,
    pub separator_offset: i32,
    pub status: bool,
    pub separator: bool,
    pub winbar: bool,
    pub statuscolumn: bool,
    pub previous_row: i32,
    pub previous_col: i32,
    pub dragged: i32,
}
#[repr(C)]
pub struct Host {
    pub mouse: *const super::Host,
    pub state: *mut State,
    pub window_control: *const crate::value::window::control::ControlHost,
    pub past_bottom: *mut bool,
    pub past_eol: *mut bool,
    pub dragging: *const i32,
    pub showmode: *const i32,
    pub redraw_commandline: *mut bool,
}
unsafe fn no_move(h: &Host, flags: i32) -> i32 {
    unsafe {
        let m = &*h.mouse;
        let v = &*m.viewport;
        if (*h.state).status_offset != 0 {
            return 2;
        }
        if (*h.state).separator_offset != 0 {
            return 4;
        }
        if (*h.state).winbar {
            return 8 | 0x800;
        }
        if (*h.state).statuscolumn {
            return 8 | 0x1000;
        }
        if flags & 0x10 != 0 {
            crate::value::window::eval_retired::end_visual_mode();
            crate::screen::reovim_redraw_curbuf_later(20, v.screen);
        }
        1
    }
}
#[inline(never)]
pub(super) unsafe fn advance(v: &ViewportHost, w: *mut c_void, col: i32) -> i32 {
    unsafe {
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(w, col, scratch.as_mut_ptr().cast(), v.cursor)
    }
}
/// # Safety
/// Mouse/editor globals are live and Native service callbacks preserve the editor reentry contract.
pub unsafe extern "C" fn reovim_jump_to_mouse(
    mut flags: i32,
    inclusive: *mut bool,
    button: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let m = &*h.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let st = h.state;
        let (mut row, mut col, mut grid) = (*m.row, *m.col, *m.grid);
        let keep = flags & 1 != 0;
        *h.past_bottom = false;
        *h.past_eol = false;
        if flags & 0x20 != 0 {
            if !(*m.drag_window).is_null() && (*st).dragged == 0 {
                flags &= !(1 | 4);
            }
            *m.drag_window = ptr::null_mut();
            (*st).dragged = 0;
        }
        if flags & 4 != 0 && (*st).previous_row == *m.row && (*st).previous_col == *m.col {
            return no_move(h, flags);
        }
        (*st).previous_row = *m.row;
        (*st).previous_col = *m.col;
        if flags & 8 != 0 {
            return no_move(h, flags);
        }
        if row < 0 || col < 0 {
            return 0;
        }
        let mut wp = inner(m, &mut grid, &mut row, &mut col);
        if wp.is_null() {
            return 0;
        }
        let below = grid == 1
            && row + load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT)
                >= load::<i32>(wp, crate::value::window::WIN_HEIGHT);
        (*st).status = below
            && row + load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT)
                - load::<i32>(wp, crate::value::window::WIN_HEIGHT)
                + 1
                == 1;
        (*st).separator = grid == 1
            && col >= load::<i32>(wp, crate::value::window::WIN_WIDTH)
            && col - load::<i32>(wp, crate::value::window::WIN_WIDTH) + 1 == 1;
        (*st).winbar = row < 0 && row + load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT) >= 0;
        (*st).statuscolumn = !below
            && !(*st).status
            && !(*st).separator
            && !(*st).winbar
            && *load::<*mut u8>(wp, crate::cursor::viewport::W_P_STC) != 0
            && (if load::<i32>(wp, crate::screen::WIN_RIGHTLEFT) != 0 {
                col >= load::<i32>(wp, crate::value::window::WIN_VIEW_WIDTH) - col_off(v, wp)
            } else {
                col < col_off(v, wp)
            });
        if (*st).status && (*st).separator {
            if crate::statusline::reovim_stl_connected(wp, (*v.screen).status) {
                (*st).separator = false;
            } else {
                (*st).status = false;
            }
        }
        if keep {
            row = *m.row;
            col = *m.col;
            grid = *m.grid;
        }
        let old = *wh.current_win;
        let old_cursor = *position(v, old);
        let foldclick = !keep && (*st).statuscolumn;
        if !keep {
            if (*st).winbar {
                return 8 | 0x800;
            }
            if !foldclick {
                let fdc = crate::value::window::reovim_win_fdccol_count(wp, wh);
                *m.drag_window = ptr::null_mut();
                if below {
                    (*st).status_offset = row
                        + load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT)
                        - load::<i32>(wp, crate::value::window::WIN_HEIGHT)
                        + 1;
                    *m.drag_window = wp;
                } else {
                    (*st).status_offset = 0;
                }
                if grid == 1 && col >= load::<i32>(wp, crate::value::window::WIN_WIDTH) {
                    (*st).separator_offset =
                        col - load::<i32>(wp, crate::value::window::WIN_WIDTH) + 1;
                    *m.drag_window = wp;
                } else {
                    (*st).separator_offset = 0;
                }
                if (*st).status_offset != 0 && (*st).separator_offset != 0 {
                    if crate::statusline::reovim_stl_connected(wp, (*v.screen).status) {
                        (*st).separator_offset = 0;
                    } else {
                        (*st).status_offset = 0;
                    }
                }
                if *wh.visual_active
                    && (buffer(v, wp) != buffer(v, *wh.current_win)
                        || ((*st).status_offset == 0
                            && (*st).separator_offset == 0
                            && (if load::<i32>(wp, crate::screen::WIN_RIGHTLEFT) != 0 {
                                col < load::<i32>(wp, crate::value::window::WIN_VIEW_WIDTH) - fdc
                            } else {
                                col >= fdc + i32::from(wp == *wh.command_win)
                            })
                            && flags & 0x10 != 0))
                {
                    crate::value::window::eval_retired::end_visual_mode();
                    crate::screen::reovim_redraw_curbuf_later(20, v.screen);
                }
                if *wh.cmdwin_type != 0 && wp != *wh.command_win {
                    (*st).separator_offset = 0;
                    row = 0;
                    col += load::<i32>(wp, crate::value::window::WIN_COL);
                    wp = *wh.command_win;
                }
                if (*m.drag_window).is_null() || flags & 0x20 != 0 {
                    crate::value::window::control::reovim_win_enter(wp, true, h.window_control);
                }
                if *wh.current_win != old {
                    super::reovim_set_mouse_topline(*wh.current_win, m);
                }
                if (*st).status_offset != 0 {
                    return 2 | if *wh.current_win == old { 0 } else { 0x100 };
                }
                if (*st).separator_offset != 0 {
                    return 4 | if *wh.current_win == old { 0 } else { 0x100 };
                }
                (*position(v, *wh.current_win)).line =
                    load(*wh.current_win, crate::value::window::WIN_TOPLINE);
            }
        } else if (*st).status_offset != 0 {
            if button == 0 && !(*m.drag_window).is_null() {
                let d = *m.drag_window;
                let count = row
                    - load::<i32>(d, crate::value::window::WIN_ROW)
                    - load::<i32>(d, crate::value::window::WIN_HEIGHT)
                    + 1
                    - (*st).status_offset;
                crate::value::window::reovim_win_drag_status_line(d, count, wh);
                (*st).dragged |= count;
            }
            return 2;
        } else if (*st).separator_offset != 0 && button == 0 {
            if !(*m.drag_window).is_null() {
                let d = *m.drag_window;
                let count = col
                    - load::<i32>(d, crate::value::window::WIN_COL)
                    - load::<i32>(d, crate::value::window::WIN_WIDTH)
                    + 1
                    - (*st).separator_offset;
                crate::value::window::reovim_win_drag_vsep_line(d, count, wh);
                (*st).dragged |= count;
            }
            return 4;
        } else if (*st).status && button == 2 {
            return 2;
        } else if (*st).winbar && button == 2 {
            return 8 | 0x800;
        } else if (*st).statuscolumn && button == 2 {
            return 8 | 0x1000;
        } else {
            if flags & 0x10 != 0 {
                crate::value::window::eval_retired::end_visual_mode();
                crate::screen::reovim_redraw_curbuf_later(20, v.screen);
            }
            let w = *wh.current_win;
            let view =
                field::<crate::grid::controller::View>(w, crate::value::window::WIN_GRIDVIEW);
            if grid == 0 {
                let alloc = field::<crate::compositor::Grid>(w, crate::value::window::WIN_GRID);
                row -= (*alloc).comp_row + (*view).row;
                col -= (*alloc).comp_col + (*view).col;
            } else if grid != 1 {
                row -= (*view).row;
                col -= (*view).col;
            }
            if row < 0 {
                let mut count = 0;
                let mut first = true;
                while load::<i32>(*wh.current_win, crate::value::window::WIN_TOPLINE) > 1 {
                    let w = *wh.current_win;
                    let top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
                    count += if load::<i32>(w, crate::value::window::WIN_TOPFILL)
                        < plines::reovim_win_get_fill(w, top, v.text)
                    {
                        1
                    } else {
                        plines::reovim_plines_win(w, top - 1, true, v.text)
                    };
                    if !first && count > -row {
                        break;
                    }
                    first = false;
                    crate::value::window::eval_retired::reovim_window_folding(
                        w,
                        top,
                        field(w, crate::value::window::WIN_TOPLINE),
                        ptr::null_mut(),
                    );
                    let top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
                    if load::<i32>(w, crate::value::window::WIN_TOPFILL)
                        < plines::reovim_win_get_fill(w, top, v.text)
                    {
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) += 1;
                    } else {
                        *field::<i32>(w, crate::value::window::WIN_TOPLINE) -= 1;
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) = 0;
                    }
                }
                let w = *wh.current_win;
                super::super::viewport::reovim_check_topfill(w, false, v);
                *field::<i32>(w, v.win_valid) &= !(1 | 0x10 | 0x20 | 0x40);
                crate::screen::reovim_redraw_later(w, 10, v.screen);
                row = 0;
            } else if row >= load::<i32>(*wh.current_win, crate::value::window::WIN_VIEW_HEIGHT) {
                let mut count = 0;
                let mut first = true;
                while load::<i32>(*wh.current_win, crate::value::window::WIN_TOPLINE)
                    < load::<i32>(*wh.current_buf, (*v.cursor).buf_lines)
                {
                    let w = *wh.current_win;
                    let top = load::<i32>(w, crate::value::window::WIN_TOPLINE);
                    count += if load::<i32>(w, crate::value::window::WIN_TOPFILL) > 0 {
                        1
                    } else {
                        plines::reovim_plines_win(w, top, true, v.text)
                    };
                    if !first
                        && count > row - load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) + 1
                    {
                        break;
                    }
                    first = false;
                    if load::<i32>(w, crate::value::window::WIN_TOPFILL) > 0 {
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) -= 1;
                    } else {
                        if crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            top,
                            ptr::null_mut(),
                            field(w, crate::value::window::WIN_TOPLINE),
                        ) && load::<i32>(w, crate::value::window::WIN_TOPLINE)
                            == load::<i32>(*wh.current_buf, (*v.cursor).buf_lines)
                        {
                            break;
                        }
                        *field::<i32>(w, crate::value::window::WIN_TOPLINE) += 1;
                        *field::<i32>(w, crate::value::window::WIN_TOPFILL) =
                            plines::reovim_win_get_fill(
                                w,
                                load(w, crate::value::window::WIN_TOPLINE),
                                v.text,
                            );
                    }
                }
                let w = *wh.current_win;
                super::super::viewport::reovim_check_topfill(w, false, v);
                crate::screen::reovim_redraw_later(w, 10, v.screen);
                *field::<i32>(w, v.win_valid) &= !(1 | 0x10 | 0x20 | 0x40);
                row = load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT) - 1;
            } else if row == 0 {
                let w = *wh.current_win;
                let n = (*position(v, w)).line;
                if *h.dragging > 0
                    && n == load::<i32>(buffer(v, w), (*v.cursor).buf_lines)
                    && n == load::<i32>(w, crate::value::window::WIN_TOPLINE)
                {
                    *field::<i32>(w, v.win_valid) &= !0x80;
                }
            }
        }
        let (mut screen_col, mut fold_flags) = (-1, 0);
        check_grid(m, &mut screen_col, &mut fold_flags);
        let w = *wh.current_win;
        if compose(v, w, &mut row, &mut col, &mut (*position(v, w)).line) {
            *h.past_bottom = true;
        }
        if flags & 2 != 0 && !*wh.visual_active {
            *wh.visual = old_cursor;
            *wh.visual_active = true;
            *wh.visual_reselect = 1;
            super::retired::may_start_select(i32::from(b'o'));
            super::reovim_setmouse(m);
            if *h.showmode != 0 && *wh.message_silent == 0 {
                *h.redraw_commandline = true;
            }
        }
        if screen_col >= 0 {
            col = screen_col;
        }
        let w = *wh.current_win;
        *field::<i32>(w, crate::value::window::WIN_CURSWANT) = col;
        *field::<i32>(w, crate::value::window::WIN_SET_CURSWANT) = 0;
        if advance(v, w, col) == 0 {
            if !inclusive.is_null() {
                *inclusive = true;
            }
            *h.past_eol = true;
        } else if !inclusive.is_null() {
            *inclusive = false;
        }
        let mut count = if (*st).statuscolumn { 8 | 0x1000 } else { 1 };
        let now = *position(v, *wh.current_win);
        if *wh.current_win != old || now.line != old_cursor.line || now.col != old_cursor.col {
            count |= 0x100;
        }
        count | fold_flags
    }
}

/// # Safety
/// `out` points to `capacity` writable size values.
pub unsafe extern "C" fn reovim_mouse_jump_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Host>(),
        core::mem::align_of::<Host>(),
        core::mem::offset_of!(Host, mouse),
        core::mem::offset_of!(Host, state),
        core::mem::offset_of!(Host, window_control),
        core::mem::offset_of!(Host, past_bottom),
        core::mem::offset_of!(Host, past_eol),
        core::mem::offset_of!(Host, dragging),
        core::mem::offset_of!(Host, showmode),
        core::mem::offset_of!(Host, redraw_commandline),
        core::mem::size_of::<State>(),
        core::mem::align_of::<State>(),
        core::mem::offset_of!(State, status_offset),
        core::mem::offset_of!(State, separator_offset),
        core::mem::offset_of!(State, status),
        core::mem::offset_of!(State, separator),
        core::mem::offset_of!(State, winbar),
        core::mem::offset_of!(State, statuscolumn),
        core::mem::offset_of!(State, previous_row),
        core::mem::offset_of!(State, previous_col),
        core::mem::offset_of!(State, dragged),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
