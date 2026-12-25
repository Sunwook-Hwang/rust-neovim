//! Insert arrow boundaries retain undo/redo ordering and re-read Native state after services.
use super::*;
use crate::input::buffer as input_buffer;
/// Every former `ArrowHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&ArrowHost` pointers.
/// `offsetof(buf_T,b_ml.ml_line_count)`.
pub(crate) const LINE_COUNT_OFFSET: usize = 8;
pub(crate) use crate::fold::reovim_fold_open_cursor as open_fold;

pub(crate) fn current_line() -> *mut u8 {
    crate::storage::memline::reovim_ml_get(cursor().line)
}
/// Marks a line of the current window as to be drawn again.
pub(crate) fn redraw_line(line: i32) {
    if let Some(win) = reovim_base::live_state::current_window() {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(win, line);
    }
}
/// Draws the line again that was left with a bad word when typing went on in another line.
pub fn reovim_check_spell_redraw() {
    let line = reovim_base::editor_globals::spell_redraw_lnum();
    if line != 0 {
        reovim_base::editor_globals::set_spell_redraw_lnum(0);
        redraw_line(line);
    }
}
/// Ends the insertion before a cursor key moves away from the text typed so far.
fn start_arrow_common(end: InsertEnd, end_change: bool) {
    if !reovim_base::editor_globals::arrow_used() && end_change {
        input_buffer::append_to_redobuff(b"\x1b");
        super::lifecycle::stop_insert(end, false, false);
        reovim_base::editor_globals::set_arrow_used(true);
    }
    reovim_check_spell_redraw();
}
pub(crate) fn start_arrow(end: InsertEnd) {
    start_arrow_common(end, true);
}
/// Like `start_arrow`, but without `end_change` the insertion goes on and the redo text says so.
pub(crate) fn start_arrow_with_change(end: InsertEnd, end_change: bool) {
    start_arrow_common(end, end_change);
    if !end_change {
        input_buffer::reovim_append_char_to_redobuff(7); // CTRL-G
        input_buffer::reovim_append_char_to_redobuff(85); // U
    }
}
/// Starts a new insert when a cursor key ended the last one. False when undo cannot be saved.
pub fn reovim_stop_arrow() -> bool {
    use reovim_base::editor_globals as globals;
    if globals::arrow_used() {
        let start = cursor();
        globals::INSSTART.set(start);
        let need_undo = super::with_edit_state(|s| s.ins_need_undo);
        if start.col > globals::INSSTART_ORIG.get().col && !need_undo {
            super::with_edit_state(|s| s.update_insstart_orig = false);
        }
        let width = crate::cursor::plines::line_text_cells(crate::cursor::curwin(), start.line);
        super::with_edit_state(|s| s.insstart_textlen = width);
        if crate::storage::undo::reovim_undo_save_cursor() == 1 {
            globals::set_arrow_used(false);
            super::with_edit_state(|s| s.ins_need_undo = false);
        }
        globals::set_ai_col(0);
        if reovim_base::live_state::mode_state() & 0x200 != 0 {
            globals::set_orig_line_count(crate::cursor::buf_line_count(crate::cursor::curbuf()));
            globals::set_vr_lines_changed(1);
        }
        input_buffer::reovim_reset_redobuff();
        input_buffer::append_to_redobuff(b"1i");
        super::with_edit_state(|s| s.new_insert_skip = 2);
    } else if super::with_edit_state(|s| s.ins_need_undo)
        && crate::storage::undo::reovim_undo_save_cursor() == 1
    {
        super::with_edit_state(|s| s.ins_need_undo = false);
    }
    open_fold();
    !(globals::arrow_used() || super::with_edit_state(|s| s.ins_need_undo))
}

/// Replaces an abbreviation before the cursor, when `character` ends one.
pub fn reovim_echeck_abbr(character: i32) -> bool {
    use reovim_base::editor_globals as globals;
    if reovim_base::option_values::PASTE.get() || globals::no_abbr() || globals::arrow_used() {
        return false;
    }
    let pos = cursor();
    let start = globals::INSSTART.get();
    // What was in the line before the insert started is not part of an abbreviation.
    let minimum = if pos.line == start.line { start.col } else { 0 };
    // SAFETY: the pointer is the NUL-terminated cursor line, and `pos.col` is inside it. The line
    // is not read after the right side of the abbreviation is evaluated.
    unsafe { super::super::mapping::reovim_check_abbr(character, current_line(), pos.col, minimum) }
}
