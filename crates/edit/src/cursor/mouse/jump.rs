//! Mouse focus/drag controller; persistent state is shared with the Native mouse owner.
use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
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

impl State {
    pub(super) const fn new() -> Self {
        Self {
            status_offset: 0,
            separator_offset: 0,
            status: false,
            separator: false,
            winbar: false,
            statuscolumn: false,
            previous_row: -1,
            previous_col: -1,
            dragged: 0,
        }
    }

    pub(super) fn no_move_result(&self) -> Option<i32> {
        if self.status_offset != 0 {
            Some(2)
        } else if self.separator_offset != 0 {
            Some(4)
        } else if self.winbar {
            Some(8 | 0x800)
        } else if self.statuscolumn {
            Some(8 | 0x1000)
        } else {
            None
        }
    }
}

fn no_move(flags: i32) -> i32 {
    if let Some(result) = with_mouse_state(|s| s.jump.no_move_result()) {
        return result;
    }
    if flags & 0x10 != 0 {
        // SAFETY: Caller guarantees editor visual mode and redraw state are live.
        unsafe {
            crate::value::window::eval_retired::end_visual_mode();
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
        }
    }
    1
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
        let showmode = crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>();
        let (mut row, mut col, mut grid) = (
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
            reovim_base::editor_globals::mouse_grid(),
        );
        let keep = flags & 1 != 0;
        reovim_base::editor_globals::set_mouse_past_bottom(false);
        reovim_base::editor_globals::set_mouse_past_eol(false);
        flags = with_mouse_state(|s| s.finish_release_flags(flags));
        let unchanged = with_mouse_state(|s| {
            if flags & 4 != 0 && s.jump.previous_row == row && s.jump.previous_col == col {
                true
            } else {
                s.jump.previous_row = row;
                s.jump.previous_col = col;
                false
            }
        });
        if unchanged || flags & 8 != 0 {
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
        let mut status = below
            && row
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::HEIGHT)
                + 1
                == 1;
        let mut separator = grid == 1
            && col
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::WIDTH)
            && col
                - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::WIDTH)
                + 1
                == 1;
        let winbar = row < 0
            && row
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                >= 0;
        let statuscolumn = !below
            && !status
            && !separator
            && !winbar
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
        if status && separator {
            if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_connected(wp) {
                separator = false;
            } else {
                status = false;
            }
        }
        with_mouse_state(|s| {
            s.jump.status = status;
            s.jump.separator = separator;
            s.jump.winbar = winbar;
            s.jump.statuscolumn = statuscolumn;
        });
        if keep {
            row = reovim_base::editor_globals::mouse_row();
            col = reovim_base::editor_globals::mouse_col();
            grid = reovim_base::editor_globals::mouse_grid();
        }
        let old = *crate::value::window::host::current_win();
        let old_cursor = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(old));
        let foldclick = !keep && statuscolumn;
        let (mut status_offset, mut separator_offset) =
            with_mouse_state(|s| (s.jump.status_offset, s.jump.separator_offset));
        if !keep {
            if winbar {
                return 8 | 0x800;
            }
            if !foldclick {
                let fdc = crate::value::window::reovim_win_fdccol_count(wp);
                let mut drag_win = ptr::null_mut();
                if below {
                    status_offset = row
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::HEIGHT)
                        + 1;
                    drag_win = wp;
                } else {
                    status_offset = 0;
                }
                if grid == 1
                    && col
                        >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::WIDTH)
                {
                    separator_offset = col
                        - reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                            .read(reovim_state::typed_refs::win::WIDTH)
                        + 1;
                    drag_win = wp;
                } else {
                    separator_offset = 0;
                }
                if status_offset != 0 && separator_offset != 0 {
                    if crate::upcalls_l6_grid::reovim_upcall_l6g_stl_connected(wp) {
                        separator_offset = 0;
                    } else {
                        status_offset = 0;
                    }
                }
                with_mouse_state(|s| {
                    s.dragwin = drag_win;
                    s.jump.status_offset = status_offset;
                    s.jump.separator_offset = separator_offset;
                });
                if reovim_base::editor_globals::visual_active()
                    && (buffer(reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp))
                        != buffer(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        ))
                        || (status_offset == 0
                            && separator_offset == 0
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
                    separator_offset = 0;
                    with_mouse_state(|s| s.jump.separator_offset = 0);
                    row = 0;
                    col += reovim_state::typed_refs::WindowRef::from_raw_unchecked(wp)
                        .read(reovim_state::typed_refs::win::COL);
                    wp = *crate::value::window::host::command_win();
                }
                if drag_win.is_null() || flags & 0x20 != 0 {
                    crate::value::window::control::reovim_win_enter(wp, true);
                }
                if *crate::value::window::host::current_win() != old {
                    let cur = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    );
                    let topline = cur.read(reovim_state::typed_refs::win::TOPLINE);
                    let topfill = cur.read(reovim_state::typed_refs::win::TOPFILL);
                    with_mouse_state(|s| s.set_topline(topline, topfill));
                }
                if status_offset != 0 {
                    return 2 | if *crate::value::window::host::current_win() == old {
                        0
                    } else {
                        0x100
                    };
                }
                if separator_offset != 0 {
                    return 4 | if *crate::value::window::host::current_win() == old {
                        0
                    } else {
                        0x100
                    };
                }
                (*position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )))
                .line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::TOPLINE);
            }
        } else if status_offset != 0 {
            let d = with_mouse_state(|s| s.dragwin);
            if button == 0 && !d.is_null() {
                let count = row
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::ROW)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::HEIGHT)
                    + 1
                    - status_offset;
                crate::value::window::reovim_win_drag_status_line(d, count);
                with_mouse_state(|s| s.jump.dragged |= count);
            }
            return 2;
        } else if separator_offset != 0 && button == 0 {
            let d = with_mouse_state(|s| s.dragwin);
            if !d.is_null() {
                let count = col
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::COL)
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(d)
                        .read(reovim_state::typed_refs::win::WIDTH)
                    + 1
                    - separator_offset;
                crate::value::window::reovim_win_drag_vsep_line(d, count);
                with_mouse_state(|s| s.jump.dragged |= count);
            }
            return 4;
        } else if status && button == 2 {
            return 2;
        } else if winbar && button == 2 {
            return 8 | 0x800;
        } else if statuscolumn && button == 2 {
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
                    .field(reovim_state::typed_refs::win::VALID) &= !(crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE
                    | crate::cursor::VALID_BOTLINE_AP);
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
                    .field(reovim_state::typed_refs::win::VALID) &= !(crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE
                    | crate::cursor::VALID_BOTLINE_AP);
                row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 1;
            } else if row == 0 {
                let w = *crate::value::window::host::current_win();
                let n =
                    (*position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w))).line;
                if reovim_base::editor_globals::mouse_dragging() > 0
                    && n == reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
                    ))
                    .read(reovim_state::typed_refs::buf::LINES)
                    && n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::VALID) &=
                        !crate::cursor::VALID_TOPLINE;
                }
            }
        }
        let (mut screen_col, mut fold_flags) = (-1, 0);
        check_grid(&mut screen_col, &mut fold_flags);
        let w = *crate::value::window::host::current_win();
        if reovim_mouse_comp_pos(
            w,
            &mut row,
            &mut col,
            &mut (*position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w))).line,
        ) {
            reovim_base::editor_globals::set_mouse_past_bottom(true);
        }
        if flags & 2 != 0 && !reovim_base::editor_globals::visual_active() {
            reovim_base::editor_globals::VISUAL.set(old_cursor);
            reovim_base::editor_globals::set_visual_active(true);
            reovim_base::editor_globals::set_visual_reselect(1);
            super::retired::may_start_select(i32::from(b'o'));
            super::reovim_setmouse();
            if *showmode != 0 && reovim_base::editor_globals::msg_silent() == 0 {
                reovim_base::editor_globals::set_redraw_cmdline(true);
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
        if advance(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w),
            col,
        ) == 0
        {
            if !inclusive.is_null() {
                *inclusive = true;
            }
            reovim_base::editor_globals::set_mouse_past_eol(true);
        } else if !inclusive.is_null() {
            *inclusive = false;
        }
        let mut count = if statuscolumn { 8 | 0x1000 } else { 1 };
        let now = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        ));
        if *crate::value::window::host::current_win() != old
            || now.line != old_cursor.line
            || now.col != old_cursor.col
        {
            count |= 0x100;
        }
        count | fold_flags
    }
}
