//! Insert completion owns redo text and restores cursor state after formatting services.
use super::{Position, buffer, cursor, set_cursor, set_cursor_col, update_cursor};
use crate::cursor::{curbuf, with_buf_line};
use reovim_state::typed_refs::{BufferTag, FieldOffset, buf};

/// Every former `LifecycleHost` field is a constant or a direct reference now; the type stays
/// as an address token because exports and other hosts still pass `&LifecycleHost` pointers.
pub(crate) const SELECTION_KEYS: [i32; 12] = [
    -12619, -13387, -20587, -13131, -20075, -13643, -13347, -26917, -1277, -1533, -14122, -12835,
];
/// `offsetof(buf_T,b_p_fo)`.
pub(crate) const FORMAT_OPTION_OFFSET: usize = 10424;
/// `offsetof(buf_T,b_op_start_orig)`.
const OP_START_ORIG: FieldOffset<BufferTag, Position> = FieldOffset::new(7716);
pub(crate) use crate::value::normal_mode::reovim_start_selection as selection;
pub(crate) use crate::value::textformat::retired::entry_auto_format as auto_format;
pub(crate) use crate::value::textformat::retired::entry_check_auto_format as check_auto_format;
// Keep the large character-size scratch out of callers on nonvirtual cursor paths.
pub(crate) use crate::cursor::viewport::scroll::advance;
/// The character under the cursor, 0 at the end of the line.
#[inline]
pub(crate) fn cursor_character() -> i32 {
    character_at(&cursor())
}
pub(crate) use crate::storage::memline::reovim_ml_position_char as character_at;
#[inline]
pub(crate) fn increment() -> i32 {
    reovim_base::window_cursor::update_cursor(|pos| {
        crate::storage::memline::reovim_ml_increment(pos)
    })
}
pub(crate) use crate::cursor::check_cursor_col as check_column;
pub(crate) use crate::cursor::reovim_check_visual_pos as check_visual;
pub(crate) fn delete_bytes(count: i32, fix_cursor: bool, state_delete: bool) -> i32 {
    // SAFETY: the current buffer and the cursor are live; the service checks the range.
    unsafe { crate::storage::change::reovim_change_delete_bytes(count, fix_cursor, state_delete) }
}
pub(crate) fn delete_character(fix_cursor: bool) -> i32 {
    // SAFETY: the current buffer and the cursor are live; the service checks the column.
    unsafe { crate::storage::change::reovim_change_delete_character(fix_cursor) }
}
#[inline]
pub(crate) fn format_option(character: i32) -> bool {
    if reovim_base::option_values::PASTE.get() {
        return false;
    }
    // SAFETY: Single-threaded editor runtime; `curbuf->b_p_fo` is live.
    unsafe {
        !crate::text_unicode::reovim_text_strchr(
            *buffer().add(FORMAT_OPTION_OFFSET).cast::<*const u8>(),
            character,
        )
        .is_null()
    }
}

pub(super) use crate::input::state::reovim_virtual_active as virtual_active;
pub(super) fn adjust_cursor() {
    update_cursor(|pos| crate::value::marks::adjust_mb_pos(curbuf(), pos));
}
pub(super) fn cursor_text() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.col` is within the current line.
    unsafe { super::arrow::current_line().add(cursor().col as usize) }
}
/// Bytes from the cursor to the end of its line.
pub(super) fn text_length() -> i32 {
    let pos = cursor();
    crate::cursor::buf_line_len(curbuf(), pos.line) - pos.col
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}

/// Keeps the text that was inserted for CTRL-A and the `.` register.
fn save_last_insert() {
    let inserted = super::super::buffer::inserted_text();
    let (new_skip, did_restart) =
        super::with_edit_state(|s| (s.new_insert_skip, s.did_restart_edit));
    let length = inserted.as_ref().map_or(0, |text| text.len() as i32);
    let added = if inserted.is_some() {
        length.wrapping_sub(new_skip)
    } else {
        0
    };
    if did_restart != 0 && added <= 0 {
        return;
    }
    let skip = if added < 0 {
        0
    } else {
        new_skip.max(0) as usize
    };
    super::with_edit_state(|s| match &inserted {
        Some(text) => s.last_insert.set_bytes(text, skip),
        None => s.last_insert.clear(),
    });
}

/// With the `a` flag in 'formatoptions': formats the paragraph with the cursor on the character
/// that was typed last, because a blank at the end of a line means that the paragraph goes on.
fn format_paragraph_at_end() {
    let saved = cursor();
    let mut character = i32::from(b'x');
    if saved.col > 0 && cursor_character() == 0 {
        super::edit_hf::decrement();
        character = cursor_character();
        if !white(character) {
            set_cursor(saved);
        }
    }
    auto_format(true, false);
    if white(character) {
        if cursor_character() != 0 {
            increment();
        }
        // "extra" may have been reset when moving forward and back.
        let pos = cursor();
        if cursor_character() == 0 && (pos.line, pos.col) == (saved.line, saved.col) {
            update_cursor(|pos| pos.extra = saved.extra);
        }
    }
}

/// Deletes the indent of a line where nothing was typed behind it. `end` is the end of the insert.
fn delete_unused_indent(end: Position) {
    let mut saved = cursor();
    set_cursor(end);
    check_column(crate::cursor::curwin());
    let character = loop {
        if cursor().col > 0 && cursor_character() == 0 {
            update_cursor(|pos| pos.col -= 1);
        }
        let character = cursor_character();
        if !white(character) || delete_character(true) == 0 {
            break character;
        }
    };
    if cursor().line != saved.line {
        set_cursor(saved);
    } else if cursor().col < end.col {
        // The last character that is left was not deleted: the cursor goes behind it.
        saved = cursor();
        saved.col += 1;
        if character != 0 && character_at(&saved) == 0 {
            update_cursor(|pos| pos.col += 1);
        }
    }
    if reovim_base::editor_globals::visual_active() {
        check_visual();
    }
}

/// Ends the insertion: saves its text, formats, removes an unused indent and sets the marks.
/// `escape` is set for <Esc>, `no_move` when CTRL-O keeps the cursor where it is.
pub(crate) fn stop_insert(end: super::InsertEnd, escape: bool, no_move: bool) {
    use reovim_base::editor_globals as globals;
    super::super::buffer::reovim_stop_redo_ins();
    super::replace_stack_clear();
    save_last_insert();
    if !globals::arrow_used() && !matches!(end, super::InsertEnd::OtherBuffer) {
        if !super::with_edit_state(|s| s.ins_need_undo) && format_option(i32::from(b'a')) {
            format_paragraph_at_end();
        }
        check_auto_format(true);
        if !no_move
            && globals::did_ai()
            && let Some(last) = end.position()
            && (escape
                || (!reovim_base::option_values::CPOPTIONS.has_flag(b'I')
                    && cursor().line != last.line))
            && last.line <= crate::cursor::buf_line_count(curbuf())
        {
            delete_unused_indent(last);
        }
    }
    globals::set_did_ai(false);
    globals::set_did_si(false);
    globals::set_can_si(false);
    globals::set_can_si_back(false);
    if let Some(last) = end.position() {
        let mut buffer =
            reovim_base::live_state::current_buffer_mut().expect("the editor has a current buffer");
        buffer.write(buf::OP_START, globals::INSSTART.get());
        buffer.write(OP_START_ORIG, globals::INSSTART_ORIG.get());
        buffer.write(buf::OP_END, last);
    }
}

/// Delete characters after `limit` (or one character when `limit < 0`).
pub fn reovim_del_char_after_col(limit: i32) -> bool {
    if limit < 0 {
        delete_character(false);
        return true;
    }
    let end_column = cursor().col + 1;
    adjust_cursor();
    let pos = cursor();
    let (col, at_end) = with_buf_line(curbuf(), pos.line, |text| {
        let mut col = pos.col;
        while col < limit && (col as usize) < text.len() {
            col += crate::utf8::byte_length_slice(&text[col as usize..]) as i32;
        }
        (col, col as usize >= text.len())
    });
    set_cursor_col(col);
    if at_end || col == end_column {
        return false;
    }
    delete_bytes(end_column - col, false, true);
    true
}

/// Start Select mode from Insert mode when `'keymodel'` includes `startsel`.
pub fn reovim_ins_start_select(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; selection services and input state are live.
    unsafe {
        if !reovim_base::editor_globals::km_startsel() {
            return false;
        }
        let shifted_navigation = reovim_base::editor_globals::mod_mask() & 2 != 0
            && SELECTION_KEYS[..6].contains(&character);
        if !shifted_navigation && !SELECTION_KEYS[6..].contains(&character) {
            return false;
        }
        selection();
        super::super::buffer::reovim_stuffcharReadbuff(15);
        if reovim_base::editor_globals::mod_mask() != 0 {
            let bytes = [128, 252, reovim_base::editor_globals::mod_mask() as u8, 0];
            super::super::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), 3);
        }
        super::super::buffer::reovim_stuffcharReadbuff(character);
        true
    }
}

/// Handle `<C-O>` in Insert mode.
pub fn reovim_ins_ctrl_o() {
    // SAFETY: Single-threaded editor runtime; restart flags and current window are live.
    unsafe {
        reovim_base::editor_globals::set_restart_visual_select(0);
        let mode = *crate::input::state::state_hf::mode();
        reovim_base::editor_globals::set_restart_edit(if mode & 0x200 != 0 {
            86
        } else if mode & 0x100 != 0 {
            82
        } else {
            73
        });
        reovim_base::editor_globals::set_ins_at_eol(
            if virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::input::buffer::buffer_hf::current_window(),
            )) {
                false
            } else {
                cursor_character() == 0
            },
        );
    }
}

/// Handle `<CR>` / `<NL>` in Insert mode.
pub fn reovim_ins_eol(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; insert/undo state and open-line services are live.
    unsafe {
        if super::arrow::reovim_echeck_abbr(character + 256) {
            return true;
        }
        if super::arrow::reovim_stop_arrow() == 0 {
            return false;
        }
        super::ui::reovim_undisplay_dollar();
        let mode = *crate::input::state::state_hf::mode();
        if mode & 0x100 != 0 && mode & 0x200 == 0 {
            super::reovim_replace_push_nul();
        }
        if virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::input::buffer::buffer_hf::current_window(),
        )) && cursor().extra > 0
        {
            advance(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::input::buffer::buffer_hf::current_window(),
                ),
                visual_column(),
            );
        }
        if super::with_edit_state(|s| s.revins.on) {
            let rest = text_length();
            update_cursor(|pos| pos.col += rest);
        }
        super::super::buffer::reovim_AppendToRedobuff(c"\n".as_ptr().cast());
        let result = crate::storage::change::open::reovim_change_open_line(
            1,
            if format_option(114) { 2 } else { 0 },
            reovim_base::editor_globals::old_indent(),
            core::ptr::null_mut(),
        );
        reovim_base::editor_globals::set_old_indent(0);
        super::with_edit_state(|s| s.can_cindent = true);
        crate::input::edit::arrow::open_fold();
        result
    }
}

/// Backspace one step in Replace/VReplace mode up to `limit`.
pub fn reovim_replace_do_bs(limit: i32) {
    // SAFETY: Single-threaded editor runtime; replace-stack and current buffer services are live.
    unsafe {
        let mode = *crate::input::state::state_hf::mode();
        let character = super::reovim_replace_pop_if_nul();
        if character > 0 {
            let mut original_length = 0;
            let mut original_cells = 0;
            let mut start_column = 0;
            if mode & 0x200 != 0 {
                let win = crate::cursor::curwin();
                update_cursor(|pos| {
                    crate::cursor::plines::vcol(win, pos, None, Some(&mut start_column), None);
                });
                original_cells = cell_width(
                    *crate::input::buffer::buffer_hf::current_window(),
                    cursor_text(),
                    start_column,
                );
            }
            reovim_del_char_after_col(limit);
            if mode & 0x200 != 0 {
                original_length = text_length();
            }
            super::reovim_replace_pop_ins();
            if mode & 0x200 != 0 {
                let p = cursor_text();
                let inserted_length = text_length() - original_length;
                let mut column = start_column;
                let mut index = 0;
                while index < inserted_length {
                    column += cell_width(
                        *crate::input::buffer::buffer_hf::current_window(),
                        p.add(index as usize),
                        column,
                    );
                    // Native counts cluster bytes from the original p on each iteration.
                    index += crate::grapheme::reovim_utfc_ptr2len(
                        p,
                        crate::value::mbyte::retired::utf_composinglike,
                    );
                }
                column -= start_column;
                update_cursor(|pos| pos.col += inserted_length);
                while column > original_cells && cursor_character() == 32 {
                    delete_character(false);
                    original_cells += 1;
                }
                update_cursor(|pos| pos.col -= inserted_length);
            }
            crate::storage::change::views::reovim_change_bytes(cursor().line, cursor().col);
        } else if character == 0 {
            reovim_del_char_after_col(limit);
        }
    }
}
/// Backspace until cursor column reaches `column`.
pub fn reovim_backspace_until_column(column: i32) {
    // SAFETY: Single-threaded editor runtime; cursor and replace state are live.
    unsafe {
        while cursor().col > column {
            update_cursor(|pos| pos.col -= 1);
            if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                reovim_replace_do_bs(column);
            } else if !reovim_del_char_after_col(column) {
                break;
            }
        }
    }
}

pub(crate) use crate::cursor::plines::reovim_getvcol as virtual_column;
pub(crate) use crate::cursor::plines::reovim_win_chartabsize as cell_width;
pub(crate) use crate::cursor::reovim_getviscol as visual_column;
