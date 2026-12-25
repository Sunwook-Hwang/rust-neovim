//! Mouse focus/drag controller; persistent state is shared with the Native mouse owner.
use super::*;
use crate::cursor::{
    curbuf, cursor_pos, curwin, has_folding, win_buffer, win_flags_and_not, win_redraw, win_write,
    with_cursor_mut,
};
use crate::value::window::host;
use reovim_base::arena::WindowId;
use reovim_state::typed_refs::{GridViewTag, ScreenGridTag, buf, grid_view, screen_grid, win};

const _: () = {
    use crate::value::abi_types::GridView;
    assert!(grid_view::ROW.offset() == core::mem::offset_of!(GridView, row));
    assert!(grid_view::COL.offset() == core::mem::offset_of!(GridView, col));
};

fn col_offset(w: LiveWindow<'_>) -> i32 {
    crate::cursor::viewport::col_off(w)
}
fn status_line_connected(w: LiveWindow<'_>) -> bool {
    // SAFETY: `w` is a live window.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_stl_connected(w.as_ptr()) }
}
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
        crate::value::window::eval_retired::end_visual_mode();
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
    }
    1
}
pub(super) use crate::cursor::viewport::scroll::advance;
/// Moves the cursor, or the window that is dragged, to the mouse. The result says where the mouse is
/// and whether the cursor moved.
pub fn reovim_jump_to_mouse(mut flags: i32, inclusive: Option<&mut bool>, button: i32) -> i32 {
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
    let Some(mut wp) = inner(&mut grid, &mut row, &mut col) else {
        return 0;
    };
    let below = grid == 1 && row + wp.read(win::BAR_HEIGHT) >= wp.read(win::HEIGHT);
    let mut status = below && row + wp.read(win::BAR_HEIGHT) - wp.read(win::HEIGHT) + 1 == 1;
    let mut separator =
        grid == 1 && col >= wp.read(win::WIDTH) && col - wp.read(win::WIDTH) + 1 == 1;
    let winbar = row < 0 && row + wp.read(win::BAR_HEIGHT) >= 0;
    let statuscolumn = !below
        && !status
        && !separator
        && !winbar
        && wp.first_byte(win::STATUSCOLUMN) != 0
        && (if wp.read(win::RIGHTLEFT) != 0 {
            col >= wp.read(win::VIEW_WIDTH) - col_offset(wp)
        } else {
            col < col_offset(wp)
        });
    if status && separator {
        if status_line_connected(wp) {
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
    let old_cursor = cursor_pos(curwin());
    // Only compared: a window that is entered can close this one.
    let old = curwin().raw();
    let foldclick = !keep && statuscolumn;
    let (mut status_offset, mut separator_offset) =
        with_mouse_state(|s| (s.jump.status_offset, s.jump.separator_offset));
    if !keep {
        if winbar {
            return 8 | 0x800;
        }
        if !foldclick {
            let fdc = crate::value::window::win_fdccol_count(Some(wp));
            let mut drag_win = None;
            if below {
                status_offset = row + wp.read(win::BAR_HEIGHT) - wp.read(win::HEIGHT) + 1;
                drag_win = WindowId::from_ptr(wp.as_ptr());
            } else {
                status_offset = 0;
            }
            if grid == 1 && col >= wp.read(win::WIDTH) {
                separator_offset = col - wp.read(win::WIDTH) + 1;
                drag_win = WindowId::from_ptr(wp.as_ptr());
            } else {
                separator_offset = 0;
            }
            if status_offset != 0 && separator_offset != 0 {
                if status_line_connected(wp) {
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
                && (wp.buffer().map(|b| b.raw()) != curwin().buffer().map(|b| b.raw())
                    || (status_offset == 0
                        && separator_offset == 0
                        && (if wp.read(win::RIGHTLEFT) != 0 {
                            col < wp.read(win::VIEW_WIDTH) - fdc
                        } else {
                            col >= fdc
                                + i32::from(Some(wp.raw()) == host::cmdwin_live().map(|w| w.raw()))
                        })
                        && flags & 0x10 != 0))
            {
                crate::value::window::eval_retired::end_visual_mode();
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
            }
            if reovim_base::editor_globals::cmdwin_type() != 0
                && Some(wp.raw()) != host::cmdwin_live().map(|w| w.raw())
            {
                separator_offset = 0;
                with_mouse_state(|s| s.jump.separator_offset = 0);
                row = 0;
                col += wp.read(win::COL);
                wp = host::cmdwin_live().expect("the command-line window is open");
            }
            if drag_win.is_none() || flags & 0x20 != 0 {
                // SAFETY: `wp` is a live window that was found just now.
                unsafe { crate::value::window::control::reovim_win_enter(wp.as_ptr(), true) };
            }
            if curwin().raw() != old {
                let cur = curwin();
                let topline = cur.read(win::TOPLINE);
                let topfill = cur.read(win::TOPFILL);
                with_mouse_state(|s| s.set_topline(topline, topfill));
            }
            if status_offset != 0 {
                return 2 | if curwin().raw() == old { 0 } else { 0x100 };
            }
            if separator_offset != 0 {
                return 4 | if curwin().raw() == old { 0 } else { 0x100 };
            }
            let current = curwin();
            with_cursor_mut(current, |p| p.line = current.topline());
        }
    } else if status_offset != 0 {
        if button == 0
            && let Some(d) = with_mouse_state(|s| s.dragwin).and_then(WindowId::live)
        {
            let count = row - d.read(win::ROW) - d.read(win::HEIGHT) + 1 - status_offset;
            crate::value::window::win_drag_status_line(Some(d), count);
            with_mouse_state(|s| s.jump.dragged |= count);
        }
        return 2;
    } else if separator_offset != 0 && button == 0 {
        if let Some(d) = with_mouse_state(|s| s.dragwin).and_then(WindowId::live) {
            let count = col - d.read(win::COL) - d.read(win::WIDTH) + 1 - separator_offset;
            crate::value::window::win_drag_vsep_line(Some(d), count);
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
        let w = curwin();
        let view = w.sub_ref::<GridViewTag, _>(win::GRIDVIEW);
        if grid == 0 {
            let own = w.sub_ref::<ScreenGridTag, _>(win::GRID);
            row -= own.read(screen_grid::COMP_ROW) + view.read(grid_view::ROW);
            col -= own.read(screen_grid::COMP_COL) + view.read(grid_view::COL);
        } else if grid != 1 {
            row -= view.read(grid_view::ROW);
            col -= view.read(grid_view::COL);
        }
        if row < 0 {
            let mut count = 0;
            let mut first = true;
            while curwin().read(win::TOPLINE) > 1 {
                let w = curwin();
                let top = w.read(win::TOPLINE);
                count += if w.read(win::TOPFILL) < plines::fill(w, top) {
                    1
                } else {
                    plines::plines_win(w, top - 1, true)
                };
                if !first && count > -row {
                    break;
                }
                first = false;
                let mut first_line = top;
                has_folding(w, top, Some(&mut first_line), None);
                win_write(w, win::TOPLINE, first_line);
                let top = w.read(win::TOPLINE);
                if w.read(win::TOPFILL) < plines::fill(w, top) {
                    win_write(w, win::TOPFILL, w.read(win::TOPFILL) + 1);
                } else {
                    win_write(w, win::TOPLINE, w.read(win::TOPLINE) - 1);
                    win_write(w, win::TOPFILL, 0);
                }
            }
            let w = curwin();
            // SAFETY: `w` is the current window.
            unsafe { super::super::viewport::reovim_check_topfill(w.as_ptr(), false) };
            win_flags_and_not(
                w,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE
                    | crate::cursor::VALID_BOTLINE_AP,
            );
            win_redraw(w, 10);
            row = 0;
        } else if row >= curwin().read(win::VIEW_HEIGHT) {
            let mut count = 0;
            let mut first = true;
            while curwin().read(win::TOPLINE) < curbuf().read(buf::LINES) {
                let w = curwin();
                let top = w.read(win::TOPLINE);
                count += if w.read(win::TOPFILL) > 0 {
                    1
                } else {
                    plines::plines_win(w, top, true)
                };
                if !first && count > row - w.read(win::VIEW_HEIGHT) + 1 {
                    break;
                }
                first = false;
                if w.read(win::TOPFILL) > 0 {
                    win_write(w, win::TOPFILL, w.read(win::TOPFILL) - 1);
                } else {
                    let mut last_line = top;
                    let folded = has_folding(w, top, None, Some(&mut last_line));
                    win_write(w, win::TOPLINE, last_line);
                    if folded && w.read(win::TOPLINE) == curbuf().read(buf::LINES) {
                        break;
                    }
                    win_write(w, win::TOPLINE, w.read(win::TOPLINE) + 1);
                    win_write(w, win::TOPFILL, plines::fill(w, w.read(win::TOPLINE)));
                }
            }
            let w = curwin();
            // SAFETY: `w` is the current window.
            unsafe { super::super::viewport::reovim_check_topfill(w.as_ptr(), false) };
            win_redraw(w, 10);
            win_flags_and_not(
                w,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE
                    | crate::cursor::VALID_BOTLINE_AP,
            );
            row = w.read(win::VIEW_HEIGHT) - 1;
        } else if row == 0 {
            let w = curwin();
            let n = cursor_pos(w).line;
            if reovim_base::editor_globals::mouse_dragging() > 0
                && n == win_buffer(w).read(buf::LINES)
                && n == w.read(win::TOPLINE)
            {
                win_flags_and_not(w, crate::cursor::VALID_TOPLINE);
            }
        }
    }
    let (mut screen_col, mut fold_flags) = (-1, 0);
    check_grid(&mut screen_col, &mut fold_flags);
    let w = curwin();
    let mut line = 0;
    let past_bottom = reovim_mouse_comp_pos(w, &mut row, &mut col, &mut line);
    with_cursor_mut(w, |p| p.line = line);
    if past_bottom {
        reovim_base::editor_globals::set_mouse_past_bottom(true);
    }
    if flags & 2 != 0 && !reovim_base::editor_globals::visual_active() {
        reovim_base::editor_globals::VISUAL.set(old_cursor);
        reovim_base::editor_globals::set_visual_active(true);
        reovim_base::editor_globals::set_visual_reselect(1);
        super::retired::may_start_select(i32::from(b'o'));
        super::reovim_setmouse();
        if reovim_base::option_values::SHOWMODE.get()
            && reovim_base::editor_globals::msg_silent() == 0
        {
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
    }
    if screen_col >= 0 {
        col = screen_col;
    }
    let w = curwin();
    win_write(w, win::CURSWANT, col);
    win_write(w, win::SET_CURSWANT, 0);
    if advance(w, col) == 0 {
        if let Some(inclusive) = inclusive {
            *inclusive = true;
        }
        reovim_base::editor_globals::set_mouse_past_eol(true);
    } else if let Some(inclusive) = inclusive {
        *inclusive = false;
    }
    let mut count = if statuscolumn { 8 | 0x1000 } else { 1 };
    let now = cursor_pos(curwin());
    if curwin().raw() != old || now.line != old_cursor.line || now.col != old_cursor.col {
        count |= 0x100;
    }
    count | fold_flags
}
