//! Literal and replay insertion connect key encoding, digraphs and redo storage in Rust.
use super::{arrow, lifecycle, movement, ui, with_edit_state};
use crate::cursor::{cluster_len_in_cstr, curbuf, curwin, with_buf_line, with_line_walker};
use crate::input::{buffer, digraph};
use crate::storage::change::{insert_bytes, insert_char, insert_text};
use crate::storage::memline;
use crate::value::expression::evaluator::vars::{
    StringVariable, set_string_variable, string_variable,
};
use crate::value::window::host::{curbuf_live, curbuf_live_mut, curwin_live};
use reovim_base::buffer_marks::BufferMark;
use reovim_base::editor_globals;
use reovim_base::live_state::{
    CurrentView, TextLock, UnmappedKeys, mode_state, replace_mode_state,
};
use reovim_base::typed_text::{
    comment_middle_and_end, is_escaped_when_typed, plain_columns, repeated_text, white,
};
use reovim_base::window_cursor::{cursor, set_cursor_col, set_cursor_line, update_cursor};
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, buf, win};
/// `kOptBoFlagCopy`.
pub(crate) const COPY_BEEP: u32 = 16;
/// `EVENT_INSERTCHARPRE`.
pub(crate) const CHARACTER_PRE_EVENT: i32 = 72;
/// `offsetof(buf_T,b_chartab)`.
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_has_event as has_event;
pub(crate) use crate::value::normal_mode::showcmd::reovim_clear_showcmd as clear_show;
pub(crate) use crate::value::textformat::retired::entry_fex_format as expression_format;
pub(crate) use crate::value::textformat::retired::entry_internal_format as internal_format;
#[inline]
pub(crate) fn no_text() {
    crate::input::buffer::host::error(reovim_base::errors::E_NOINSTEXT);
}
pub(crate) use crate::input::complete::host::check_cursor;

pub(crate) use crate::value::normal_mode::showcmd::reovim_add_to_showcmd_c as show_character;

pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing as redrawing;

pub(crate) use crate::cursor::viewport::scroll::reovim_scrolldown_clamp as scroll_down;
pub(crate) use crate::cursor::viewport::scroll::reovim_scrollup_clamp as scroll_up;
pub use crate::decoration::CharacterSizeContext;

/// Bits of `State`.
const MODE_REPLACE_FLAG: i32 = 0x100;
const MODE_VREPLACE_FLAG: i32 = 0x200;
/// Flags of `reovim_insertchar`.
const FORMAT_FORCED: i32 = 1;
const LITERAL: i32 = 4;
const NO_FORMAT_EXPRESSION: i32 = 8;
/// Bits of `mod_mask`.
const SHIFT_MODIFIER: i32 = 2;
const COMMAND_MODIFIER: i32 = 128;
const ESCAPE: i32 = 27;
const CTRL_V: &[u8] = b"\x16";
/// Most bytes one call of `reovim_insertchar` takes from the typeahead.
const TYPEAHEAD_LIMIT: usize = 100;

fn current_buffer<'a>() -> LiveBuffer<'a> {
    curbuf_live().expect("live curbuf")
}
fn current_buffer_mut<'a>() -> LiveBufferMut<'a> {
    curbuf_live_mut().expect("live curbuf")
}
fn replace_mode() -> bool {
    mode_state() & MODE_REPLACE_FLAG != 0
}
/// Whether a key can be shown at the cursor while the next one is waited for.
fn shows_pending_key() -> bool {
    redrawing() && !buffer::reovim_char_avail()
}

/// Inserts `character`, a special key as its name. With `allow_modifiers` the modifiers of the key
/// are part of that name.
pub fn reovim_insert_special(character: i32, allow_modifiers: bool, literal: bool) {
    insert_special(CurrentView::get(), character, allow_modifiers, literal);
}
pub(super) fn insert_special(
    view: CurrentView<'_>,
    character: i32,
    allow_modifiers: bool,
    literal: bool,
) {
    let modifiers = editor_globals::mod_mask();
    let named =
        character < 0 || (modifiers != 0 && (allow_modifiers || modifiers & COMMAND_MODIFIER != 0));
    let (mut character, mut literal) = (character, literal);
    if named {
        let name = crate::keycodes::special_key_name(character, modifiers);
        if let Some((&last, start)) = name.split_last() {
            // The last byte goes the way of a typed character, which triggers an abbreviation.
            character = i32::from(last);
            if start.len() > 1 {
                if !arrow::reovim_stop_arrow() {
                    return;
                }
                insert_text(start);
                buffer::append_to_redobuff_literally(start);
                literal = false;
            }
        }
    }
    if arrow::reovim_stop_arrow() {
        let flags = if literal { LITERAL } else { 0 };
        insert_character(view.again(), character, flags, -1);
    }
}

/// Lets the text of the last insert be read `count` times, after `command` when that is not 0 and
/// with an <Esc> behind it unless `no_escape`. False, with an error, when there is no such text.
pub fn reovim_stuff_inserted(command: i32, count: i32, no_escape: bool) -> bool {
    let Some(inserted) = with_edit_state(|s| s.last_insert.as_slice().map(<[u8]>::to_vec)) else {
        no_text();
        return false;
    };
    if command != 0 {
        buffer::reovim_stuff_char(command);
    }
    let (text, last) = repeated_text(&inserted, no_escape, count);
    for _ in 0..count.max(1) {
        buffer::stuff_bytes(text);
        match last {
            Some(b'0') => buffer::stuff_bytes(b"\x16048"),
            Some(_) => buffer::stuff_bytes(b"\x16^"),
            None => {}
        }
    }
    if !no_escape {
        buffer::reovim_stuff_char(ESCAPE);
    }
    true
}

pub fn reovim_ins_ctrl_v() {
    super::redraw::reovim_ins_redraw(false);
    let shown = shows_pending_key();
    if shown {
        ui::reovim_edit_putchar(i32::from(b'^'), true);
    }
    buffer::append_to_redobuff(CTRL_V);
    show_character(22);
    let character = super::reovim_get_literal(editor_globals::mod_mask() & SHIFT_MODIFIER != 0);
    if shown {
        ui::reovim_edit_unputchar();
    }
    clear_show();
    reovim_insert_special(character, true, true);
    with_edit_state(|s| s.revins.record_char());
}

fn read_unmapped_key() -> i32 {
    let _unmapped = UnmappedKeys::enter();
    buffer::reovim_plain_vgetc()
}
/// Reads the two characters of a digraph. The result is 0 when there is nothing to insert.
pub fn reovim_ins_digraph() -> i32 {
    with_edit_state(|s| s.put_char = super::PutCharState::None);
    let mut shown = false;
    if shows_pending_key() {
        super::redraw::reovim_ins_redraw(false);
        ui::reovim_edit_putchar(i32::from(b'?'), true);
        shown = true;
        show_character(11);
    }
    let first = read_unmapped_key();
    if shown {
        ui::reovim_edit_unputchar();
    }
    if first < 0 || editor_globals::mod_mask() != 0 {
        clear_show();
        reovim_insert_special(first, true, false);
        return 0;
    }
    if first != ESCAPE {
        shown = false;
        if shows_pending_key() {
            super::redraw::reovim_ins_redraw(false);
            if crate::value::expression::text::reovim_char2cells(first) == 1 {
                super::redraw::reovim_ins_redraw(false);
                ui::reovim_edit_putchar(first, true);
                shown = true;
            }
            show_character(first);
        }
        let second = read_unmapped_key();
        if shown {
            ui::reovim_edit_unputchar();
        }
        if second != ESCAPE {
            buffer::append_to_redobuff(CTRL_V);
            let character = digraph::reovim_digraph_get(first, second, true);
            clear_show();
            return character;
        }
    }
    clear_show();
    0
}

#[inline]
fn word(character: i32) -> bool {
    word_in(current_buffer(), character)
}
fn word_in(buffer: LiveBuffer<'_>, character: i32) -> bool {
    let table = buffer.read(buf::CHARTAB);
    crate::unicode::isword_with(character, &table, |c| {
        crate::utf8proc::unicode_property_bits(c)
    })
}

/// Whether the line may be broken for `character` when it gets longer than `width`.
fn may_format(character: i32, width: i32) -> bool {
    if white(character)
        || (replace_mode()
            && mode_state() & MODE_VREPLACE_FLAG == 0
            && lifecycle::cursor_character() != 0)
    {
        return false;
    }
    if cursor().line != editor_globals::INSSTART.get().line {
        return true;
    }
    let (length, blank) = with_edit_state(|s| (s.insstart_textlen, s.insstart_blank_vcol));
    (!lifecycle::format_option(i32::from(b'l')) || length <= width)
        && (!lifecycle::format_option(i32::from(b'b')) || blank <= width)
}

/// Replaces the middle of a three-piece comment, which starts this line, by the end of the comment
/// up to its last character: that one is typed and goes in next.
fn finish_comment(typed: i32) {
    let position = cursor();
    let comments = current_buffer().read_cstr_bytes(buf::COMMENTS);
    let replacement = with_buf_line(curbuf(), position.line, |line| {
        let (length, flags) =
            crate::storage::change::leader::leader_length_bytes(line, &comments, false, true);
        let flags = &comments[flags?..];
        if length <= 0 || !flags.contains(&b'm') {
            return None;
        }
        let (middle, mut end) = comment_middle_and_end(flags);
        let before = &line[..line.len().min(position.col as usize)];
        let text = before.iter().rposition(|&byte| !white(byte.into()));
        let start = text.map_or(0, |last| last + 1).checked_sub(middle.len())?;
        (end.pop().map(i32::from) == Some(typed)).then_some((start, end))
    });
    if let Some((start, end)) = replacement {
        lifecycle::reovim_backspace_until_column(start as i32);
        insert_bytes(&end);
    }
}

/// Takes the characters that are typed ahead and need no special handling, at most up to column
/// `width`, and inserts them together with `first`.
fn insert_with_typeahead(mut view: CurrentView<'_>, first: u8, flags: i32, width: i32) {
    let mut text = [0u8; TYPEAHEAD_LIMIT];
    text[0] = first;
    let mut length = 1;
    let mut column = if width > 0 {
        ui::nolist_virtcol(view.window)
    } else {
        0
    };
    while length < TYPEAHEAD_LIMIT {
        let (character, polled) = buffer::peek_before_get();
        // Every character that is not special is one byte of ASCII.
        if is_escaped_when_typed(character) {
            break;
        }
        // A mapping can have run a script.
        view = view.again();
        let previous = i32::from(text[length - 1]);
        if width != 0 {
            column += crate::value::expression::text::reovim_char2cells(previous);
            if column >= width {
                break;
            }
        }
        if !editor_globals::no_abbr()
            && !word_in(view.buffer, character)
            && word_in(view.buffer, previous)
        {
            break;
        }
        text[length] = buffer::get_after_peek(polled) as u8;
        length += 1;
    }
    let text = &text[..length];
    digraph::reovim_do_digraph(-1);
    digraph::reovim_do_digraph(text[length - 1].into());
    insert_text(text);
    let literal = usize::from(flags & LITERAL != 0);
    if literal != 0 {
        super::reovim_redo_literal(text[0].into());
    }
    if length > literal {
        buffer::append_to_redobuff_literally(&text[literal..]);
    }
}

/// Inserts `character` before the cursor and breaks the line when it gets too long. With 0 the line
/// is only formatted.
pub fn reovim_insertchar(character: i32, flags: i32, second_indent: i32) {
    insert_character(CurrentView::get(), character, flags, second_indent);
}
fn insert_character(view: CurrentView<'_>, character: i32, flags: i32, second_indent: i32) {
    let forced = flags & FORMAT_FORCED != 0;
    let width = crate::value::textformat::text_width(view, forced);
    if width > 0 && (forced || may_format(character, width)) {
        let next = if character != 0 {
            character
        } else {
            lifecycle::cursor_character()
        };
        let column = ui::reovim_get_nolist_virtcol()
            + crate::value::expression::text::reovim_char2cells(next);
        let mut internal = true;
        if flags & NO_FORMAT_EXPRESSION == 0
            && (forced || column > width)
            && current_buffer().first_byte(buf::FORMATEXPR) != 0
        {
            internal = expression_format(cursor().line, 1, character) != 0;
            with_edit_state(|s| s.ins_need_undo = true);
        }
        if internal {
            internal_format(width, second_indent, flags, character == 0, character);
        }
    }
    if character == 0 {
        return;
    }
    if editor_globals::did_ai() && character == editor_globals::end_comment_pending() {
        finish_comment(character);
    }
    editor_globals::set_end_comment_pending(0);
    editor_globals::set_did_ai(false);
    editor_globals::set_did_si(false);
    editor_globals::set_can_si(false);
    editor_globals::set_can_si_back(false);
    if !is_escaped_when_typed(character)
        && !has_event(CHARACTER_PRE_EVENT)
        && !editor_globals::char_avail_disabled()
        && buffer::reovim_vpeekc() != 0
        && !replace_mode()
        && !crate::value::cindent::cindent_on(view.again().buffer)
        && !reovim_base::option_values::REVINS.get()
    {
        insert_with_typeahead(view.again(), character as u8, flags, width);
        return;
    }
    insert_char(character);
    if flags & LITERAL != 0 && crate::text_unicode::reovim_text_charlen(character) == 1 {
        super::reovim_redo_literal(character);
    } else {
        buffer::reovim_append_char_to_redobuff(character);
    }
}

/// Triggers InsertCharPre for `character`. The result is the text that `v:char` was changed to.
pub(super) fn reovim_do_insert_char_pre(character: i32) -> Option<Vec<u8>> {
    if character == 29 || !has_event(CHARACTER_PRE_EVENT) {
        return None;
    }
    let mode = mode_state();
    let mut bytes = [0u8; 22];
    let length = crate::unicode::char2bytes_slice(character, &mut bytes);
    // The typed text ends at a NUL, as every text in a variable does.
    let typed = &bytes[..bytes[..length]
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(length)];
    let replaced = {
        let _locked = TextLock::enter();
        set_string_variable(StringVariable::Char, Some(typed));
        let replaced = (super::controller::reovim_ins_apply_autocmds(CHARACTER_PRE_EVENT) != 0)
            .then(|| string_variable(StringVariable::Char))
            .filter(|text| text != typed);
        set_string_variable(StringVariable::Char, None);
        replaced
    };
    replace_mode_state(mode);
    replaced
}

/// Where the input of the current prompt buffer begins.
pub(super) fn prompt_start() -> reovim_base::Position {
    current_buffer().mark_position(BufferMark::PROMPT)
}

/// Prepares the line with the prompt of a prompt buffer for the start of Insert mode.
pub fn reovim_init_prompt(pending_command: i32) {
    let prompt = current_buffer()
        .read_cstr(buf::PROMPT_TEXT)
        .as_deref()
        .unwrap_or(c"% ")
        .to_bytes()
        .to_vec();
    let prompt_length = prompt.len() as i32;
    let mut start = prompt_start();
    let lines = current_buffer().line_count();
    if start.line < 1 || start.line > lines {
        start.line = start.line.min(lines).max(1);
        let mut buffer = current_buffer_mut();
        buffer.with_marks(|marks| *marks.position_mut(BufferMark::PROMPT) = start);
        buffer.write(buf::PROMPT_APPEND, true);
    }
    set_cursor_line(cursor().line.max(start.line));
    let (empty, has_prompt) = with_buf_line(curbuf(), start.line, |line| {
        let from = usize::try_from(start.col - prompt_length).ok();
        let shown = from.and_then(|from| line.get(from..start.col as usize));
        (line.is_empty(), shown == Some(&prompt[..]))
    });
    if start.line == cursor().line && !has_prompt {
        if empty {
            memline::replace_current_line(start.line, &prompt);
            crate::storage::change::inserted_bytes(start.line, 0, 0, prompt_length);
        } else {
            memline::append_current_line(lines, &prompt);
            crate::storage::change::reovim_change_line_marks(lines, 1, false);
            start.line = current_buffer().line_count();
            current_buffer_mut().write(buf::PROMPT_APPEND, true);
            crate::storage::undo::reovim_undo_clear_and_free(&mut current_buffer_mut());
        }
        start.col = prompt_length;
        current_buffer_mut().with_marks(|marks| *marks.position_mut(BufferMark::PROMPT) = start);
        set_cursor_line(current_buffer().line_count());
        lifecycle::advance(curwin(), movement::MAX_COLUMN);
    }
    let original = editor_globals::INSSTART_ORIG.get();
    if original.line != start.line || original.col != start.col {
        editor_globals::INSSTART.update(|p| (p.line, p.col) = (start.line, start.col));
        editor_globals::INSSTART_ORIG.set(editor_globals::INSSTART.get());
        with_edit_state(|s| {
            s.insstart_textlen = start.col;
            s.insstart_blank_vcol = movement::MAX_COLUMN;
        });
        editor_globals::set_arrow_used(false);
    }
    if pending_command == i32::from(b'A') {
        lifecycle::advance(curwin(), movement::MAX_COLUMN);
    }
    if start.line == cursor().line {
        set_cursor_col(cursor().col.max(start.col));
    }
    check_cursor(curwin());
}

/// The character of line `line_number` at the column of the cursor, 0 with a beep without one.
pub fn reovim_ins_copychar(line_number: i32) -> i32 {
    if line_number < 1 || line_number > current_buffer().line_count() {
        movement::beep(COPY_BEEP);
        return 0;
    }
    crate::cursor::viewport::validate_vcol(curwin());
    let target = curwin_live()
        .expect("live curwin")
        .read(win::VIRTUAL_COLUMN);
    let character = with_line_walker(curbuf(), line_number, |mut line| {
        if target > 0 && !line.is_nul() {
            let mut context = crate::input::empty_character_size_context(curwin());
            let fast = crate::cursor::plines::init(&mut context, line_number);
            let plain = if fast {
                plain_columns(line.text(), target as usize)
            } else {
                0
            };
            line.move_to(plain);
            let mut column = plain as i32;
            while column < target && !line.is_nul() {
                column += line.char_size(&mut context, fast, column).width;
                if column > target {
                    break;
                }
                line.advance();
            }
        }
        line.character()
    });
    if character == 0 {
        movement::beep(COPY_BEEP);
    }
    character
}

/// CTRL-E and CTRL-Y: scroll in CTRL-X mode, else insert the character below or above the cursor.
pub fn reovim_ins_ctrl_ey(typed: i32) -> i32 {
    let up = typed == 25;
    if crate::input::complete::tail::reovim_ctrl_x_mode_scroll() {
        if up {
            scroll_down();
        } else {
            scroll_up();
        }
        crate::cursor::win_redraw(curwin(), movement::REDRAW_VALID);
        return typed;
    }
    let character = reovim_ins_copychar(cursor().line + if up { -1 } else { 1 });
    if character == 0 {
        return character;
    }
    // isalnum() as the locale has it: in a UTF-8 locale of macOS a Latin-1 letter is one.
    let alphanumeric = |byte: u8| {
        reovim_base::libc_ext::isalnum(reovim_base::libc_ext::UnsignedChar::from_u8(byte)) != 0
    };
    if u8::try_from(character).is_ok_and(|byte| !alphanumeric(byte)) {
        buffer::append_to_redobuff(CTRL_V);
    }
    let width = current_buffer().read(buf::TEXTWIDTH);
    current_buffer_mut().write(buf::TEXTWIDTH, -1);
    reovim_insert_special(character, true, false);
    current_buffer_mut().write(buf::TEXTWIDTH, width);
    with_edit_state(|s| s.revins.record_char());
    lifecycle::auto_format(false, true);
    22
}

/// CTRL-T and CTRL-D: one 'shiftwidth' more or less indent. `0` or `^` before CTRL-D is deleted and
/// so is all indent.
pub fn reovim_ins_shift(character: i32, last: i32) {
    if !arrow::reovim_stop_arrow() {
        return;
    }
    buffer::reovim_append_char_to_redobuff(character);
    let change = if character == 4 && matches!(last, 48 | 94) && cursor().col > 0 {
        update_cursor(|pos| pos.col -= 1);
        lifecycle::delete_character(false);
        if replace_mode() {
            super::reovim_replace_pop_ins();
        }
        if last == 94 {
            let indent =
                crate::value::indent_options::get_indent_buf(current_buffer(), cursor().line);
            editor_globals::set_old_indent(indent);
        }
        1
    } else if character == 4 {
        3
    } else {
        2
    };
    crate::value::indent::change_indent(change, 0, 1, true);
    if editor_globals::did_ai()
        && with_buf_line(curbuf(), cursor().line, |line| {
            line.iter().any(|&byte| !white(byte.into()))
        })
    {
        editor_globals::set_did_ai(false);
    }
    editor_globals::set_did_si(false);
    editor_globals::set_can_si(false);
    editor_globals::set_can_si_back(false);
    with_edit_state(|s| s.can_cindent = false);
}
