//! The characters insert mode shows for a moment (`^`, `?`, `"`) and the `$` of a change.
use super::{PutCharState, arrow::redraw_line, with_edit_state};
use crate::cursor::{curwin, plines, viewport, with_buf_line_cstr};
use crate::message::host as message;
use crate::upcalls_l6_grid::{
    reovim_upcall_l6g_grid_line_cell as cell_at, reovim_upcall_l6g_grid_line_flush as flush_line,
    reovim_upcall_l6g_grid_line_put_schar as put_cell,
    reovim_upcall_l6g_grid_line_text as put_text,
    reovim_upcall_l6g_window_line_start as start_line,
};
use crate::value::mbyte::utf_head_off_slice;
use reovim_base::live_state::{current_window, current_window_mut};
use reovim_base::option_values::CPOPTIONS;
use reovim_base::unicode::char2bytes_slice;
use reovim_base::window_cursor::{cursor, set_cursor_col, update_cursor};
use reovim_state::typed_refs::{buf, win};

/// `HLF_8`: special keys and unprintable characters.
const HIGHLIGHT_SPECIAL: i32 = 1;
const SPACE: u32 = b' ' as u32;

/// Shows `character` at the cursor until [`reovim_edit_unputchar`] takes it away again.
pub fn reovim_edit_putchar(character: i32, highlight: bool) {
    let Some(shown) = current_window() else {
        return;
    };
    if !shown.grid().has_cells() && !reovim_base::screen_grid::has_screen() {
        return;
    }
    viewport::scroll::update_topline(curwin());
    viewport::validate_cursor_win(curwin());
    let attr = if highlight {
        message::default_hl_at(HIGHLIGHT_SPECIAL)
    } else {
        0
    };
    let row = shown.read(win::WROW);
    let mut col = shown.read(win::WCOL);
    start_line(shown, row);
    // The other half of a double-wide character is an empty cell.
    let state = if shown.read(win::RIGHTLEFT) != 0 {
        col = shown.read(win::VIEW_WIDTH) - 1 - col;
        (cell_at(col).0 == 0).then(|| {
            put_cell(col - 1, SPACE, attr);
            move_window_column(-1);
            PutCharState::RightLeftDoubleWidth
        })
    } else {
        (cell_at(col + 1).0 == 0).then_some(PutCharState::DoubleWidth)
    };
    let state = state.unwrap_or_else(|| {
        let (schar, attr) = cell_at(col);
        PutCharState::SavedCell {
            row,
            col,
            schar,
            attr,
        }
    });
    with_edit_state(|s| s.put_char = state);
    let mut bytes = [0u8; 6];
    let len = char2bytes_slice(character, &mut bytes);
    put_text(col, &bytes[..len], attr);
    flush_line();
}

fn move_window_column(by: i32) {
    if let Some(mut window) = current_window_mut() {
        let col = window.read(win::WCOL);
        window.write(win::WCOL, col + by);
    }
}

/// Takes the character of [`reovim_edit_putchar`] off the screen.
pub fn reovim_edit_unputchar() {
    match with_edit_state(|s| s.put_char) {
        PutCharState::None => {}
        PutCharState::RightLeftDoubleWidth => {
            move_window_column(1);
            redraw_line(cursor().line);
        }
        PutCharState::DoubleWidth => redraw_line(cursor().line),
        PutCharState::SavedCell {
            row,
            col,
            schar,
            attr,
        } => {
            if let Some(shown) = current_window() {
                start_line(shown, row);
                put_cell(col, schar, attr);
                flush_line();
            }
        }
    }
}

/// Marks the end of the text to change with a `$`, when `column` is on the screen ('cpoptions' has `$`).
pub fn reovim_display_dollar(column: i32) {
    if !super::text::redrawing() {
        return;
    }
    let column = column.max(0);
    let saved = cursor();
    let head = with_buf_line_cstr(crate::cursor::curbuf(), saved.line, |line| {
        utf_head_off_slice(line, column as usize)
    });
    set_cursor_col(column - head as i32);
    viewport::scroll::curs_columns(curwin(), false);
    if let Some(shown) = current_window()
        && shown.read(win::WCOL) < shown.read(win::VIEW_WIDTH)
    {
        reovim_edit_putchar(i32::from(b'$'), false);
        reovim_base::editor_globals::set_dollar_vcol(shown.read(win::VIRTUAL_COLUMN));
    }
    set_cursor_col(saved.col);
}

/// Takes the `$` of [`reovim_display_dollar`] off the screen.
pub fn reovim_undisplay_dollar() {
    if reovim_base::editor_globals::dollar_vcol() >= 0 {
        reovim_base::editor_globals::set_dollar_vcol(-1);
        redraw_line(cursor().line);
    }
}

/// The virtual column of the cursor, with 'list' off unless 'cpoptions' has `L`.
#[inline]
pub fn reovim_get_nolist_virtcol() -> i32 {
    current_window().map_or(0, nolist_virtcol)
}
pub(crate) fn nolist_virtcol(shown: reovim_state::typed_refs::LiveWindow<'_>) -> i32 {
    let has_line = shown
        .buffer()
        .is_some_and(|buffer| buffer.is_loaded() && shown.cursor().line <= buffer.line_count());
    if !has_line {
        return 0;
    }
    if shown.read(win::LIST) != 0 && !CPOPTIONS.has_flag(b'L') {
        return crate::cursor::with_cursor_mut(shown, plines::getvcol_nolist);
    }
    viewport::validate_vcol(shown);
    shown.read(win::VIRTUAL_COLUMN)
}
