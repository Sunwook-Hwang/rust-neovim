//! Insert movements share Rust undo boundaries while retaining window motion services.
use super::{
    InsertEnd, Position, arrow, cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
    window_cursor,
};
use crate::cursor::plines::getvcol_nolist;
use crate::cursor::{curbuf, curwin, with_line_walker};
use crate::value::normal_mode::retired::callbacks::whichwrap_has;
use core::ffi::c_void;
use reovim_state::typed_refs::win;
/// Every former `MovementHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&MovementHost` pointers.
/// `UPD_VALID`.
pub(crate) const REDRAW_VALID: i32 = 10;
/// `K_RIGHT`.
pub(crate) const RIGHT_KEY: i32 = -29291;
/// `K_LEFT`.
pub(crate) const LEFT_KEY: i32 = -27755;
/// `K_C_END`.
pub(crate) const CONTROL_END: i32 = -22781;
/// `K_C_HOME`.
pub(crate) const CONTROL_HOME: i32 = -22525;
/// `K_S_LEFT`.
const SHIFT_LEFT_KEY: i32 = super::lifecycle::SELECTION_KEYS[6];
/// `K_S_RIGHT`.
const SHIFT_RIGHT_KEY: i32 = super::lifecycle::SELECTION_KEYS[7];
/// `MAXCOL`.
pub(crate) const MAX_COLUMN: i32 = 2147483647;
/// `offsetof(win_T,w_topfill)`.
pub(crate) const TOP_FILL_OFFSET: usize = 372;
/// `offsetof(win_T,w_topline)`.
pub(crate) const TOP_LINE_OFFSET: usize = 364;
/// `offsetof(win_T,w_set_curswant)`.
pub(crate) const SET_WANT_OFFSET: usize = 152;
/// `offsetof(win_T,w_curswant)`.
pub(crate) const WANT_OFFSET: usize = 148;
/// `kOptBoFlagCursor`.
pub(crate) const BEEP_FLAGS: u32 = 4;
/// `kOptFdoFlagHor`.
pub(crate) const HORIZONTAL_FOLD: u32 = 4;
pub(crate) use crate::value::textobject_retired::bck_word as back_word;
pub(crate) use crate::value::textobject_retired::fwd_word as forward_word;
pub(crate) use crate::value::window::reovim_goto_tabpage as tab;

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep as beep;

/// Moves the cursor of the current window to virtual column `col` of its line.
fn advance(col: i32) {
    super::lifecycle::advance(curwin(), col);
}
fn curswant_outdated() {
    window_cursor::current_mut().set_curswant_outdated(true);
}
fn open_fold_at_cursor() {
    if reovim_base::editor_globals::FDO_FLAGS.intersects(HORIZONTAL_FOLD)
        && reovim_base::editor_globals::key_typed()
    {
        arrow::open_fold();
    }
    super::ui::reovim_undisplay_dollar();
}
/// Ends the insertion for a horizontal move, unless CTRL-G U asked to keep the change together:
/// the redo text gets the key then.
fn leave_text(end: InsertEnd, end_change: bool, key: i32) {
    arrow::start_arrow_with_change(end, end_change);
    if !end_change {
        super::super::buffer::reovim_AppendCharToRedobuff(key);
    }
}
fn takes_undo_sync() -> bool {
    super::with_edit_state(|s| s.undo_sync.should_sync_undo())
}
fn undo_sync_done() {
    super::with_edit_state(|s| s.undo_sync.reset());
}
pub fn reovim_ins_left() {
    let end_change = takes_undo_sync();
    open_fold_at_cursor();
    let saved = cursor();
    if super::motion::reovim_oneleft() == 1 {
        leave_text(InsertEnd::At(saved), end_change, LEFT_KEY);
        let col = cursor().col;
        super::with_edit_state(|s| {
            if s.revins.scol != -1 && col >= s.revins.scol {
                s.revins.legal += 1;
            }
            s.revins.chars += 1;
        });
    } else if whichwrap_has(i32::from(b'[')) && saved.line > 1 {
        arrow::start_arrow(InsertEnd::At(saved));
        update_cursor(|pos| pos.line -= 1);
        advance(MAX_COLUMN);
        curswant_outdated();
    } else {
        beep(BEEP_FLAGS);
    }
    undo_sync_done();
}
pub fn reovim_ins_home(character: i32) {
    open_fold_at_cursor();
    let saved = cursor();
    set_cursor(Position {
        line: if character == CONTROL_HOME {
            1
        } else {
            saved.line
        },
        col: 0,
        extra: 0,
    });
    window_cursor::current_mut().set_curswant(0);
    arrow::start_arrow(InsertEnd::At(saved));
}
pub fn reovim_ins_end(character: i32) {
    open_fold_at_cursor();
    let saved = cursor();
    if character == CONTROL_END {
        set_cursor_line(line_count());
    }
    advance(MAX_COLUMN);
    window_cursor::current_mut().set_curswant(MAX_COLUMN);
    arrow::start_arrow(InsertEnd::At(saved));
}
pub fn reovim_ins_s_left() {
    let end_change = takes_undo_sync();
    open_fold_at_cursor();
    let pos = cursor();
    if pos.line > 1 || pos.col > 0 {
        leave_text(InsertEnd::Cursor, end_change, SHIFT_LEFT_KEY);
        back_word(1, false, false);
        curswant_outdated();
    } else {
        beep(BEEP_FLAGS);
    }
    undo_sync_done();
}
pub fn reovim_ins_right() {
    let end_change = takes_undo_sync();
    open_fold_at_cursor();
    if super::lifecycle::cursor_character() != 0 || super::lifecycle::virtual_active(curwin()) {
        leave_text(InsertEnd::Cursor, end_change, RIGHT_KEY);
        curswant_outdated();
        if super::lifecycle::virtual_active(curwin()) {
            super::motion::reovim_oneright();
        } else {
            let pos = cursor();
            let next = with_line_walker(curbuf(), pos.line, |walker| {
                walker.char_at(pos.col as usize).1
            });
            set_cursor_col(next as i32);
        }
        super::with_edit_state(|s| {
            s.revins.legal += 1;
            if s.revins.chars != 0 {
                s.revins.chars -= 1;
            }
        });
    } else if whichwrap_has(i32::from(b']')) && cursor().line < line_count() {
        // if 'whichwrap' set for cursor in insert mode, may move the cursor to the next line
        arrow::start_arrow(InsertEnd::Cursor);
        curswant_outdated();
        update_cursor(|pos| {
            pos.line += 1;
            pos.col = 0;
        });
    } else {
        beep(BEEP_FLAGS);
    }
    undo_sync_done();
}
pub fn reovim_ins_s_right() {
    let end_change = takes_undo_sync();
    open_fold_at_cursor();
    if cursor().line < line_count() || super::lifecycle::cursor_character() != 0 {
        leave_text(InsertEnd::Cursor, end_change, SHIFT_RIGHT_KEY);
        forward_word(1, false, false);
        curswant_outdated();
    } else {
        beep(BEEP_FLAGS);
    }
    undo_sync_done();
}
fn line_count() -> i32 {
    crate::cursor::buf_line_count(curbuf())
}
/// The first line of the window and the filler lines above it.
fn window_top() -> (i32, i32) {
    let window = window_cursor::current();
    (window.read(win::TOPLINE), window.read(win::TOPFILL))
}
/// <Up> and <Down>; `start_column` is CTRL-G k and CTRL-G j: to the column where the insert started.
fn vertical(start_column: bool, up: bool) {
    let top = window_top();
    super::ui::reovim_undisplay_dollar();
    let saved = cursor();
    let moved = if up {
        super::motion::reovim_cursor_up(1, true)
    } else {
        super::motion::reovim_cursor_down(1, true)
    };
    if moved != 1 {
        beep(BEEP_FLAGS);
        return;
    }
    if start_column {
        // The column lookup moves a start position that is past the end of a shortened line
        // back to its end. That is where the insert starts from now on: '[ is set from it.
        let mut start = reovim_base::editor_globals::INSSTART.get();
        let column = getvcol_nolist(&mut start);
        reovim_base::editor_globals::INSSTART.set(start);
        advance(column);
    }
    if top != window_top() {
        // SAFETY: the current window is live.
        unsafe { redraw(window_cursor::current().as_ptr(), REDRAW_VALID) };
    }
    arrow::start_arrow(InsertEnd::At(saved));
    super::with_edit_state(|s| s.can_cindent = true);
}
pub fn reovim_ins_up(start_column: bool) {
    vertical(start_column, true);
}
pub fn reovim_ins_down(start_column: bool) {
    vertical(start_column, false);
}
fn page(up: bool) {
    super::ui::reovim_undisplay_dollar();
    if reovim_base::editor_globals::mod_mask() & 4 != 0 {
        // <C-PageUp>: tab page back, <C-PageDown>: tab page forward
        if reovim_base::tabpage_store::count() > 1 {
            arrow::start_arrow(InsertEnd::Cursor);
            // SAFETY: the tab pages are live.
            unsafe { tab(if up { -1 } else { 0 }) };
        }
        return;
    }
    let saved = cursor();
    if scroll_page(if up { -1 } else { 1 }, 1, false) == 1 {
        arrow::start_arrow(InsertEnd::At(saved));
        super::with_edit_state(|s| s.can_cindent = true);
    } else {
        beep(BEEP_FLAGS);
    }
}
pub fn reovim_ins_pageup() {
    page(true);
}
pub fn reovim_ins_pagedown() {
    page(false);
}

#[inline]
pub(crate) fn scroll_page(a0: i32, a1: i32, a2: bool) -> i32 {
    crate::cursor::viewport::scroll::pagescroll(a0, a1, a2)
}
