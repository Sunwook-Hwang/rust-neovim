//! Backspace owns line/word/indent decisions and composes replace, undo and memline kernels.
use super::{
    buffer, cursor,
    spacing::{self},
};
use core::ptr;
/// `offsetof(win_T,w_p_lcs_chars.tab1)`.
pub(crate) const TAB_CHARACTER: usize = 220;
/// `offsetof(buf_T,b_p_ai)`.
pub(crate) const AUTOINDENT: usize = 10108;
fn white(c: i32) -> bool {
    matches!(c, 9 | 32)
}
fn space(c: i32) -> bool {
    matches!(c, 9..=13 | 32)
}
fn class(text: &core::ffi::CStr) -> i32 {
    // SAFETY: `text` is NUL-terminated and `curbuf->b_chartab` is initialized on the main thread.
    unsafe {
        crate::unicode::reovim_mb_class(
            text.as_ptr().cast(),
            buffer()
                .add(crate::input::edit::text::KEYWORD_OFFSET)
                .cast(),
            super::reovim_input_unicode_property,
        )
    }
}
fn word(c: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf->b_chartab` is initialized.
    unsafe {
        crate::unicode::reovim_isword(
            c,
            buffer()
                .add(crate::input::edit::text::KEYWORD_OFFSET)
                .cast(),
            super::reovim_input_unicode_property,
        )
    }
}
fn next(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    // SAFETY: `ci` holds a live grapheme cursor; grapheme break and arabic shaping globals are live.
    unsafe {
        crate::render::reovim_utfc_next_direct(
            ci,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}
/// Handle `<BS>`, `<C-W>`, and `<C-U>` deletion in Insert/Replace mode.
pub fn reovim_ins_bs(character: i32, delete_mode: i32, inserted_space: &mut i32) -> bool {
    // SAFETY: Single-threaded editor runtime; cursor, line ownership, and insert state are live.
    unsafe {
        let mut mode = delete_mode;
        let mut temp = 0;
        let mut did = false;
        let mut fix = false;
        if crate::storage::buffer::reovim_buffer_empty(buffer().cast())
            || (!super::with_edit_state(|s| s.revins.on)
                && (((*cursor()).line == 1 && (*cursor()).col == 0)
                    || (!crate::input::edit::controller::backspace_allowed(115)
                        && ((reovim_base::editor_globals::arrow_used()
                            && !crate::storage::buffer::reovim_buffer_type(buffer().cast(), 4))
                            || ((*cursor()).line
                                == (*crate::startup::globals_retired::Insstart_orig
                                    .get()
                                    .cast_const()
                                    .cast::<crate::value::mbyte::Position>())
                                .line
                                && (*cursor()).col
                                    <= (*crate::startup::globals_retired::Insstart_orig
                                        .get()
                                        .cast_const()
                                        .cast::<crate::value::mbyte::Position>())
                                    .col)))
                    || (!crate::input::edit::controller::backspace_allowed(105)
                        && !reovim_base::editor_globals::arrow_used()
                        && reovim_base::editor_globals::ai_col() > 0
                        && (*cursor()).col <= reovim_base::editor_globals::ai_col())
                    || (!crate::input::edit::controller::backspace_allowed(108)
                        && (*cursor()).col == 0)))
        {
            crate::input::edit::movement::beep(crate::input::edit::controller::BACKSPACE_BEEP);
            return false;
        }
        if super::arrow::reovim_stop_arrow() == 0 {
            return false;
        }
        let in_indent = crate::value::indent::reovim_inindent(0);
        if in_indent {
            super::with_edit_state(|s| s.can_cindent = false);
        }
        reovim_base::editor_globals::set_end_comment_pending(0);
        if super::with_edit_state(|s| s.revins.on) {
            crate::input::edit::lifecycle::increment();
        }
        if (*cursor()).extra > 0 {
            if mode == 1 {
                (*cursor()).extra -= 1;
                return true;
            }
            if mode == 2 {
                (*cursor()).extra = 0;
                return true;
            }
            (*cursor()).extra = 0;
        }
        if (*cursor()).col == 0 {
            let start_line = (*(crate::startup::globals_retired::Insstart
                .get()
                .cast::<crate::value::mbyte::Position>()))
            .line;
            if (*cursor()).line == start_line || super::with_edit_state(|s| s.revins.on) {
                if crate::storage::undo::reovim_undo_save_current(
                    (*cursor()).line - 2,
                    (*cursor()).line + 1,
                ) == 0
                {
                    return false;
                }
                (*(crate::startup::globals_retired::Insstart
                    .get()
                    .cast::<crate::value::mbyte::Position>()))
                .line -= 1;
                (*(crate::startup::globals_retired::Insstart
                    .get()
                    .cast::<crate::value::mbyte::Position>()))
                .col = crate::storage::memline::reovim_ml_length(
                    (*(crate::startup::globals_retired::Insstart
                        .get()
                        .cast::<crate::value::mbyte::Position>()))
                    .line,
                );
            }
            let mut saved = -1;
            if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                saved = super::reovim_replace_pop_if_nul();
            }
            if *crate::input::state::state_hf::mode() & 0x100 != 0 && (*cursor()).line <= start_line
            {
                crate::input::edit::edit_hf::decrement();
            } else {
                if *crate::input::state::state_hf::mode() & 0x200 == 0
                    || (*cursor()).line > reovim_base::editor_globals::orig_line_count()
                {
                    temp = crate::input::edit::lifecycle::cursor_character();
                    (*cursor()).line -= 1;
                    if crate::input::edit::lifecycle::format_option(97)
                        && crate::input::edit::lifecycle::format_option(119)
                    {
                        let line = crate::storage::memline::reovim_ml_get_buf(
                            buffer().cast(),
                            (*cursor()).line,
                        );
                        let length = crate::storage::memline::reovim_ml_length((*cursor()).line);
                        if length > 0 && *line.add((length - 1) as usize) == 32 {
                            let new = crate::allocation::reovim_xmemdupz(
                                line.cast(),
                                (length - 1) as usize,
                            )
                            .cast();
                            let cached = spacing::lines();
                            if (*cached).flags & 0x12 != 0 {
                                crate::allocation::reovim_xfree((*cached).text.cast());
                            }
                            (*cached).text = new;
                            (*cached).text_length -= 1;
                            (*cached).flags |= 2;
                        }
                    }
                    crate::input::edit::controller::join(2, false, false, false, false);
                    if temp == 0 && crate::input::edit::lifecycle::cursor_character() != 0 {
                        crate::input::edit::lifecycle::increment();
                    }
                } else {
                    crate::input::edit::edit_hf::decrement();
                }
                if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                    let old = *crate::input::state::state_hf::mode();
                    *crate::input::state::state_hf::mode().cast_mut() = 1;
                    while saved > 0 {
                        let column = (*cursor()).col;
                        super::reovim_mb_replace_pop_ins();
                        (*cursor()).col = column;
                        saved = super::reovim_replace_pop_if_nul();
                    }
                    super::reovim_replace_pop_ins();
                    *crate::input::state::state_hf::mode().cast_mut() = old;
                }
            }
            reovim_base::editor_globals::set_did_ai(false);
        } else {
            if super::with_edit_state(|s| s.revins.on) {
                crate::input::edit::edit_hf::decrement();
            }
            let mut minimum = 0;
            if mode == 4
                && (reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer().cast())
                    .read(reovim_state::typed_refs::buf::AUTOINDENT)
                    != 0
                    || crate::input::edit::controller::indent_on())
                && !super::with_edit_state(|s| s.revins.on)
            {
                let column = (*cursor()).col;
                super::motion::reovim_beginline(1);
                if (*cursor()).col < column {
                    minimum = (*cursor()).col;
                    fix = true;
                }
                (*cursor()).col = column;
            }
            if mode == 1
                && ((*super::retired::p_sta() != 0 && in_indent)
                    || ((spacing::soft() != 0
                        || spacing::count(crate::input::edit::spacing::VARIABLE_SOFT) != 0)
                        && (*cursor()).col > 0
                        && (*super::lifecycle::cursor_text().sub(1) == 9
                            || (*super::lifecycle::cursor_text().sub(1) == 32
                                && (*inserted_space == 0
                                    || reovim_base::editor_globals::arrow_used())))))
            {
                *inserted_space = 0;
                let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::input::buffer::buffer_hf::current_window(),
                );
                const WIN_TAB_CHAR: reovim_state::typed_refs::FieldOffset<
                    reovim_state::typed_refs::WindowTag,
                    u32,
                > = reovim_state::typed_refs::FieldOffset::new(TAB_CHARACTER);
                let tabs = win_ref.read(reovim_state::typed_refs::win::LIST) == 0
                    || win_ref.read(WIN_TAB_CHAR) != 0;
                let line = super::arrow::current_line();
                let end = line.add((*cursor()).col as usize);
                let mut column = 0;
                let mut space_column = 0;
                let mut ci = crate::render::char_info(line);
                let mut blank = ci;
                let mut previous = false;
                while ci.ptr < end {
                    let current = white(ci.chr.value);
                    if !previous && current {
                        blank = ci;
                        space_column = column;
                    }
                    column += nowrap(buffer().cast(), ci.ptr, tabs, column, ci.chr.value);
                    ci = next(ci);
                    previous = current;
                }
                let mut wanted = if column > 0 { column - 1 } else { 0 };
                if *super::retired::p_sta() != 0 && in_indent {
                    wanted -= wanted % spacing::shift();
                } else {
                    wanted = crate::regex::reovim_tabstop_start(
                        wanted,
                        spacing::soft(),
                        spacing::variable(crate::input::edit::spacing::VARIABLE_SOFT),
                    );
                }
                loop {
                    let size = nowrap(
                        buffer().cast(),
                        blank.ptr,
                        tabs,
                        space_column,
                        blank.chr.value,
                    );
                    if space_column + size > wanted {
                        break;
                    }
                    space_column += size;
                    blank = next(blank);
                }
                let stop = blank.ptr.offset_from(line) as i32;
                while (*cursor()).col > stop {
                    crate::input::edit::edit_hf::decrement();
                    if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                        if (*cursor()).line
                            != (*(crate::startup::globals_retired::Insstart
                                .get()
                                .cast::<crate::value::mbyte::Position>()))
                            .line
                            || (*cursor()).col
                                >= (*(crate::startup::globals_retired::Insstart
                                    .get()
                                    .cast::<crate::value::mbyte::Position>()))
                                .col
                        {
                            super::lifecycle::reovim_replace_do_bs(-1);
                        }
                    } else {
                        crate::input::edit::lifecycle::delete_character(false);
                    }
                }
                while space_column < wanted {
                    if (*cursor()).line
                        == (*crate::startup::globals_retired::Insstart_orig
                            .get()
                            .cast_const()
                            .cast::<crate::value::mbyte::Position>())
                        .line
                        && (*cursor()).col
                            < (*crate::startup::globals_retired::Insstart_orig
                                .get()
                                .cast_const()
                                .cast::<crate::value::mbyte::Position>())
                            .col
                    {
                        (*crate::startup::globals_retired::Insstart_orig
                            .get()
                            .cast_const()
                            .cast::<crate::value::mbyte::Position>()
                            .cast_mut())
                        .col = (*cursor()).col;
                    }
                    if *crate::input::state::state_hf::mode() & 0x200 != 0 {
                        crate::storage::change::reovim_change_insert_character(32);
                    } else {
                        crate::storage::change::reovim_change_insert_string(
                            c" ".as_ptr().cast_mut().cast(),
                            1,
                        );
                        if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                            super::reovim_replace_push_nul();
                        }
                    }
                    space_column += 1;
                }
            } else {
                let mut category = class(core::ffi::CStr::from_ptr(
                    super::lifecycle::cursor_text().cast(),
                ));
                loop {
                    if !super::with_edit_state(|s| s.revins.on) {
                        crate::input::edit::edit_hf::decrement();
                    }
                    let ch = crate::input::edit::lifecycle::cursor_character();
                    let previous = category;
                    category = class(core::ffi::CStr::from_ptr(
                        super::lifecycle::cursor_text().cast(),
                    ));
                    if mode == 2 && !space(ch) {
                        mode = 3;
                        temp = i32::from(word(ch));
                    } else if mode == 3
                        && (space(ch) || i32::from(word(ch)) != temp || previous != category)
                    {
                        if !super::with_edit_state(|s| s.revins.on) {
                            crate::input::edit::lifecycle::increment();
                        } else if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                            crate::input::edit::edit_hf::decrement();
                        }
                        break;
                    }
                    if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                        super::lifecycle::reovim_replace_do_bs(-1);
                    } else {
                        let mut composing = false;
                        if *crate::storage::change::delcombine() != 0 {
                            let p = super::lifecycle::cursor_text();
                            composing = (crate::value::mbyte::retired::utf_composinglike)(
                                p,
                                p.add(crate::utf8::reovim_utf_ptr2len(p) as usize),
                                ptr::null_mut(),
                            );
                        }
                        crate::input::edit::lifecycle::delete_character(false);
                        if composing {
                            crate::input::edit::lifecycle::increment();
                        }
                        super::with_edit_state(|s| {
                            if s.revins.chars != 0 {
                                s.revins.chars -= 1;
                                s.revins.legal += 1;
                            }
                        });
                        if super::with_edit_state(|s| s.revins.on)
                            && crate::input::edit::lifecycle::cursor_character() == 0
                        {
                            break;
                        }
                    }
                    if mode == 1 {
                        break;
                    }
                    if !(super::with_edit_state(|s| s.revins.on)
                        || ((*cursor()).col > minimum
                            && (crate::input::edit::controller::backspace_allowed(112)
                                || (*cursor()).line
                                    != (*crate::startup::globals_retired::Insstart_orig
                                        .get()
                                        .cast_const()
                                        .cast::<crate::value::mbyte::Position>())
                                    .line
                                || (*cursor()).col
                                    != (*crate::startup::globals_retired::Insstart_orig
                                        .get()
                                        .cast_const()
                                        .cast::<crate::value::mbyte::Position>())
                                    .col)))
                    {
                        break;
                    }
                }
            }
            did = true;
        }
        reovim_base::editor_globals::set_did_si(false);
        reovim_base::editor_globals::set_can_si(false);
        reovim_base::editor_globals::set_can_si_back(false);
        if (*cursor()).col <= 1 {
            reovim_base::editor_globals::set_did_ai(false);
        }
        if fix {
            crate::value::indent::reovim_fix_indent();
        }
        crate::input::buffer::reovim_AppendCharToRedobuff(character);
        if (*cursor()).line
            == (*crate::startup::globals_retired::Insstart_orig
                .get()
                .cast_const()
                .cast::<crate::value::mbyte::Position>())
            .line
            && (*cursor()).col
                < (*crate::startup::globals_retired::Insstart_orig
                    .get()
                    .cast_const()
                    .cast::<crate::value::mbyte::Position>())
                .col
        {
            (*crate::startup::globals_retired::Insstart_orig
                .get()
                .cast_const()
                .cast::<crate::value::mbyte::Position>()
                .cast_mut())
            .col = (*cursor()).col;
        }
        let mut opt = *crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*const u8>();
        while *opt != 0 {
            if *opt == b'v' {
                if reovim_base::editor_globals::dollar_vcol() == -1 {
                    reovim_base::editor_globals::set_dollar_vcol(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::input::buffer::buffer_hf::current_window(),
                        )
                        .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
                    );
                }
                break;
            }
            opt = opt.add(1);
        }
        if did {
            crate::input::edit::arrow::open_fold();
        }
        did
    }
}

pub(crate) use crate::cursor::plines::reovim_charsize_nowrap as nowrap;
