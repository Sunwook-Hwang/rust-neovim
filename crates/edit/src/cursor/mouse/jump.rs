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
unsafe fn no_move(flags: i32) -> i32 {
    unsafe {
        let st = super::retired::reovim_mouse_jump_state.get();
        if (*st).status_offset != 0 {
            return 2;
        }
        if (*st).separator_offset != 0 {
            return 4;
        }
        if (*st).winbar {
            return 8 | 0x800;
        }
        if (*st).statuscolumn {
            return 8 | 0x1000;
        }
        if flags & 0x10 != 0 {
            crate::value::window::eval_retired::end_visual_mode();
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
        }
        1
    }
}
pub(super) use crate::cursor::viewport::scroll::advance;
/// # Safety
/// Mouse/editor globals are live and Native service callbacks preserve the editor reentry contract.
pub unsafe extern "C" fn reovim_jump_to_mouse(
    mut flags: i32,
    inclusive: *mut bool,
    button: i32,
) -> i32 {
    unsafe {
        let st = super::retired::reovim_mouse_jump_state.get();
        let drag_window = super::retired::dragwin.get();
        let past_bottom = crate::startup::globals_retired::mouse_past_bottom
            .get()
            .cast::<bool>();
        let past_eol = crate::startup::globals_retired::mouse_past_eol
            .get()
            .cast::<bool>();
        let dragging = crate::startup::globals_retired::mouse_dragging
            .get()
            .cast_const()
            .cast::<i32>();
        let showmode = crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>();
        let redraw_commandline = crate::startup::globals_retired::redraw_cmdline
            .get()
            .cast::<bool>();
        let (mut row, mut col, mut grid) = (
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
            reovim_base::editor_globals::mouse_grid(),
        );
        let keep = flags & 1 != 0;
        *past_bottom = false;
        *past_eol = false;
        if flags & 0x20 != 0 {
            if !(*drag_window).is_null() && (*st).dragged == 0 {
                flags &= !(1 | 4);
            }
            *drag_window = ptr::null_mut();
            (*st).dragged = 0;
        }
        if flags & 4 != 0
            && (*st).previous_row == reovim_base::editor_globals::mouse_row()
            && (*st).previous_col == reovim_base::editor_globals::mouse_col()
        {
            return no_move(flags);
        }
        (*st).previous_row = reovim_base::editor_globals::mouse_row();
        (*st).previous_col = reovim_base::editor_globals::mouse_col();
        if flags & 8 != 0 {
            return no_move(flags);
        }
        if row < 0 || col < 0 {
            return 0;
        }
        let mut wp = inner(&mut grid, &mut row, &mut col);
        if wp.is_null() {
            return 0;
        }
        let below = grid == 1
            && row
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::HEIGHT);
        (*st).status = below
            && row
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::HEIGHT)
                + 1
                == 1;
        (*st).separator = grid == 1
            && col
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::WIDTH)
            && col
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::WIDTH)
                + 1
                == 1;
        (*st).winbar = row < 0
            && row
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                >= 0;
        (*st).statuscolumn = !below
            && !(*st).status
            && !(*st).separator
            && !(*st).winbar
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                != 0
            && (if reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                .read(reovim_state::typed_refs::win::RIGHTLEFT)
                != 0
            {
                col >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - col_off(wp)
            } else {
                col < col_off(wp)
            });
        if (*st).status && (*st).separator {
            if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_connected(wp) {
                (*st).separator = false;
            } else {
                (*st).status = false;
            }
        }
        if keep {
            row = reovim_base::editor_globals::mouse_row();
            col = reovim_base::editor_globals::mouse_col();
            grid = reovim_base::editor_globals::mouse_grid();
        }
        let old = *crate::value::window::host::current_win();
        let old_cursor = *position(old);
        let foldclick = !keep && (*st).statuscolumn;
        if !keep {
            if (*st).winbar {
                return 8 | 0x800;
            }
            if !foldclick {
                let fdc = crate::value::window::reovim_win_fdccol_count(wp);
                *drag_window = ptr::null_mut();
                if below {
                    (*st).status_offset = row
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::HEIGHT)
                        + 1;
                    *drag_window = wp;
                } else {
                    (*st).status_offset = 0;
                }
                if grid == 1
                    && col
                        >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::WIDTH)
                {
                    (*st).separator_offset = col
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::WIDTH)
                        + 1;
                    *drag_window = wp;
                } else {
                    (*st).separator_offset = 0;
                }
                if (*st).status_offset != 0 && (*st).separator_offset != 0 {
                    if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_connected(wp) {
                        (*st).separator_offset = 0;
                    } else {
                        (*st).status_offset = 0;
                    }
                }
                if *crate::value::window::host::visual_active()
                    && (buffer(wp) != buffer(*crate::value::window::host::current_win())
                        || ((*st).status_offset == 0
                            && (*st).separator_offset == 0
                            && (if reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                                .read(reovim_state::typed_refs::win::RIGHTLEFT)
                                != 0
                            {
                                col < reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                                    - fdc
                            } else {
                                col >= fdc
                                    + i32::from(wp == *crate::value::window::host::command_win())
                            })
                            && flags & 0x10 != 0))
                {
                    crate::value::window::eval_retired::end_visual_mode();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
                }
                if reovim_base::editor_globals::cmdwin_type() != 0
                    && wp != *crate::value::window::host::command_win()
                {
                    (*st).separator_offset = 0;
                    row = 0;
                    col += reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                        .read(reovim_state::typed_refs::win::COL);
                    wp = *crate::value::window::host::command_win();
                }
                if (*drag_window).is_null() || flags & 0x20 != 0 {
                    crate::value::window::control::reovim_win_enter(wp, true);
                }
                if *crate::value::window::host::current_win() != old {
                    super::reovim_set_mouse_topline(*crate::value::window::host::current_win());
                }
                if (*st).status_offset != 0 {
                    return 2 | if *crate::value::window::host::current_win() == old {
                        0
                    } else {
                        0x100
                    };
                }
                if (*st).separator_offset != 0 {
                    return 4 | if *crate::value::window::host::current_win() == old {
                        0
                    } else {
                        0x100
                    };
                }
                (*position(*crate::value::window::host::current_win())).line =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::TOPLINE);
            }
        } else if (*st).status_offset != 0 {
            if button == 0 && !(*drag_window).is_null() {
                let d = *drag_window;
                let count = row
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::ROW)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::HEIGHT)
                    + 1
                    - (*st).status_offset;
                crate::value::window::reovim_win_drag_status_line(d, count);
                (*st).dragged |= count;
            }
            return 2;
        } else if (*st).separator_offset != 0 && button == 0 {
            if !(*drag_window).is_null() {
                let d = *drag_window;
                let count = col
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::COL)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::WIDTH)
                    + 1
                    - (*st).separator_offset;
                crate::value::window::reovim_win_drag_vsep_line(d, count);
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
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
            }
            let w = *crate::value::window::host::current_win();
            let view = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::GRIDVIEW)
                .cast::<crate::value::abi_types::GridView>();
            if grid == 0 {
                let alloc = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::GRID)
                    .cast::<crate::value::abi_types::ScreenGrid>();
                row -= (*alloc).comp_row + (*view).row;
                col -= (*alloc).comp_col + (*view).col;
            } else if grid != 1 {
                row -= (*view).row;
                col -= (*view).col;
            }
            if row < 0 {
                let mut count = 0;
                let mut first = true;
                while reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::TOPLINE)
                    > 1
                {
                    let w = *crate::value::window::host::current_win();
                    let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE);
                    count += if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                        < plines::reovim_win_get_fill(w, top)
                    {
                        1
                    } else {
                        plines::reovim_plines_win(w, top - 1, true)
                    };
                    if !first && count > -row {
                        break;
                    }
                    first = false;
                    crate::value::window::eval_retired::reovim_window_folding(
                        w,
                        top,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPLINE),
                        ptr::null_mut(),
                    );
                    let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE);
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                        < plines::reovim_win_get_fill(w, top)
                    {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) += 1;
                    } else {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPLINE) -= 1;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) = 0;
                    }
                }
                let w = *crate::value::window::host::current_win();
                super::super::viewport::reovim_check_topfill(w, false);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::VALID) &= !(1 | 0x10 | 0x20 | 0x40);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, 10);
                row = 0;
            } else if row
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                let mut count = 0;
                let mut first = true;
                while reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::TOPLINE)
                    < reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .read(reovim_state::typed_refs::buf::LINES)
                {
                    let w = *crate::value::window::host::current_win();
                    let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE);
                    count += if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                        > 0
                    {
                        1
                    } else {
                        plines::reovim_plines_win(w, top, true)
                    };
                    if !first
                        && count
                            > row
                                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                                + 1
                    {
                        break;
                    }
                    first = false;
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                        > 0
                    {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) -= 1;
                    } else {
                        if crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            top,
                            ptr::null_mut(),
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                .field(reovim_state::typed_refs::win::TOPLINE),
                        ) && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::TOPLINE)
                            == reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::value::window::host::current_buf(),
                            )
                            .read(reovim_state::typed_refs::buf::LINES)
                        {
                            break;
                        }
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPLINE) += 1;
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::TOPFILL) =
                            plines::reovim_win_get_fill(
                                w,
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                                    .read(reovim_state::typed_refs::win::TOPLINE),
                            );
                    }
                }
                let w = *crate::value::window::host::current_win();
                super::super::viewport::reovim_check_topfill(w, false);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, 10);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::VALID) &= !(1 | 0x10 | 0x20 | 0x40);
                row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1;
            } else if row == 0 {
                let w = *crate::value::window::host::current_win();
                let n = (*position(w)).line;
                if *dragging > 0
                    && n == reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::LINES)
                    && n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::VALID) &= !0x80;
                }
            }
        }
        let (mut screen_col, mut fold_flags) = (-1, 0);
        check_grid(&mut screen_col, &mut fold_flags);
        let w = *crate::value::window::host::current_win();
        if compose(w, &mut row, &mut col, &mut (*position(w)).line) {
            *past_bottom = true;
        }
        if flags & 2 != 0 && !*crate::value::window::host::visual_active() {
            *crate::value::window::host::visual() = old_cursor;
            *crate::value::window::host::visual_active() = true;
            reovim_base::editor_globals::set_visual_reselect(1);
            super::retired::may_start_select(i32::from(b'o'));
            super::reovim_setmouse();
            if *showmode != 0 && *crate::value::window::host::message_silent() == 0 {
                *redraw_commandline = true;
            }
        }
        if screen_col >= 0 {
            col = screen_col;
        }
        let w = *crate::value::window::host::current_win();
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CURSWANT) = col;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = 0;
        if advance(w, col) == 0 {
            if !inclusive.is_null() {
                *inclusive = true;
            }
            *past_eol = true;
        } else if !inclusive.is_null() {
            *inclusive = false;
        }
        let mut count = if (*st).statuscolumn { 8 | 0x1000 } else { 1 };
        let now = *position(*crate::value::window::host::current_win());
        if *crate::value::window::host::current_win() != old
            || now.line != old_cursor.line
            || now.col != old_cursor.col
        {
            count |= 0x100;
        }
        count | fold_flags
    }
}
