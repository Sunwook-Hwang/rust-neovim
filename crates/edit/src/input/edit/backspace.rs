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
unsafe fn class(p: *const u8) -> i32 {
    unsafe {
        crate::unicode::reovim_mb_class(
            p,
            buffer()
                .add(crate::input::edit::text::KEYWORD_OFFSET)
                .cast(),
            super::reovim_input_unicode_property,
        )
    }
}
unsafe fn word(c: i32) -> bool {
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
unsafe fn next(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    unsafe {
        crate::render::reovim_utfc_next_direct(
            ci,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}
/// # Safety
/// Native cursor, line ownership and callbacks follow backspace/replace-mode reentry contracts.
pub unsafe extern "C" fn reovim_ins_bs(
    character: i32,
    delete_mode: i32,
    inserted_space: *mut i32,
    _host: *const core::ffi::c_void,
) -> bool {
    unsafe {
        let mut mode = delete_mode;
        let mut temp = 0;
        let mut did = false;
        let mut fix = false;
        if crate::storage::buffer::reovim_buffer_empty(buffer().cast())
            || (!*(crate::input::edit::retired::revins_on
                .get()
                .cast_const()
                .cast::<bool>())
                && (((*cursor()).line == 1 && (*cursor()).col == 0)
                    || (!crate::input::edit::controller::backspace_allowed(115)
                        && ((*super::retired::arrow_used()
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
                        && !*super::retired::arrow_used()
                        && *crate::startup::globals_retired::ai_col.get().cast::<i32>() > 0
                        && (*cursor()).col
                            <= *crate::startup::globals_retired::ai_col.get().cast::<i32>())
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
            *crate::input::edit::edit_hf::cindent() = false;
        }
        *crate::startup::globals_retired::end_comment_pending
            .get()
            .cast::<i32>() = 0;
        if *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        {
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
            if (*cursor()).line == start_line
                || *(crate::input::edit::retired::revins_on
                    .get()
                    .cast_const()
                    .cast::<bool>())
            {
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
                    || (*cursor()).line
                        > *crate::startup::globals_retired::orig_line_count
                            .get()
                            .cast::<i32>()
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
            *crate::startup::globals_retired::did_ai.get().cast::<bool>() = false;
        } else {
            if *(crate::input::edit::retired::revins_on
                .get()
                .cast_const()
                .cast::<bool>())
            {
                crate::input::edit::edit_hf::decrement();
            }
            let mut minimum = 0;
            if mode == 4
                && (*buffer().add(AUTOINDENT).cast::<i32>() != 0
                    || crate::input::edit::controller::indent_on())
                && !*(crate::input::edit::retired::revins_on
                    .get()
                    .cast_const()
                    .cast::<bool>())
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
                                && (*inserted_space == 0 || *super::retired::arrow_used())))))
            {
                *inserted_space = 0;
                let tabs = *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::ui::LIST)
                    .cast::<i32>()
                    == 0
                    || *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(TAB_CHARACTER)
                        .cast::<u32>()
                        != 0;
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
                let mut category = class(super::lifecycle::cursor_text());
                loop {
                    if !*(crate::input::edit::retired::revins_on
                        .get()
                        .cast_const()
                        .cast::<bool>())
                    {
                        crate::input::edit::edit_hf::decrement();
                    }
                    let ch = crate::input::edit::lifecycle::cursor_character();
                    let previous = category;
                    category = class(super::lifecycle::cursor_text());
                    if mode == 2 && !space(ch) {
                        mode = 3;
                        temp = i32::from(word(ch));
                    } else if mode == 3
                        && (space(ch) || i32::from(word(ch)) != temp || previous != category)
                    {
                        if !*(crate::input::edit::retired::revins_on
                            .get()
                            .cast_const()
                            .cast::<bool>())
                        {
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
                        if *crate::input::edit::retired::revins_chars
                            .get()
                            .cast::<i32>()
                            != 0
                        {
                            *crate::input::edit::retired::revins_chars
                                .get()
                                .cast::<i32>() -= 1;
                            *crate::input::edit::retired::revins_legal
                                .get()
                                .cast::<i32>() += 1;
                        }
                        if *(crate::input::edit::retired::revins_on
                            .get()
                            .cast_const()
                            .cast::<bool>())
                            && crate::input::edit::lifecycle::cursor_character() == 0
                        {
                            break;
                        }
                    }
                    if mode == 1 {
                        break;
                    }
                    if !(*(crate::input::edit::retired::revins_on
                        .get()
                        .cast_const()
                        .cast::<bool>())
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
        *crate::startup::globals_retired::did_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si_back
            .get()
            .cast::<bool>() = false;
        if (*cursor()).col <= 1 {
            *crate::startup::globals_retired::did_ai.get().cast::<bool>() = false;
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
                if *crate::startup::globals_retired::dollar_vcol
                    .get()
                    .cast::<i32>()
                    == -1
                {
                    *crate::startup::globals_retired::dollar_vcol
                        .get()
                        .cast::<i32>() = *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::ui::VIRTUAL_COLUMN)
                        .cast::<i32>();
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

#[inline]
pub(crate) unsafe fn nowrap(
    a0: *mut core::ffi::c_void,
    a1: *const u8,
    a2: bool,
    a3: i32,
    a4: i32,
) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::cursor::plines::reovim_charsize_nowrap(a0, a1, a2, a3, a4) }
}
