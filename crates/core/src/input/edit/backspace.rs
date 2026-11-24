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
        let e = &crate::input::edit::retired::reovim_edit_host;
        crate::unicode::reovim_mb_class(
            p,
            buffer(e)
                .add(crate::input::edit::text::KEYWORD_OFFSET)
                .cast(),
            super::reovim_input_unicode_property,
        )
    }
}
unsafe fn word(c: i32) -> bool {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        crate::unicode::reovim_isword(
            c,
            buffer(e)
                .add(crate::input::edit::text::KEYWORD_OFFSET)
                .cast(),
            super::reovim_input_unicode_property,
        )
    }
}
unsafe fn next(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    unsafe {
        let c = &*(*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
            .cast::<crate::value::indent::IndentEditHost>()))
        .cursor;
        crate::render::reovim_utfc_next_direct(
            ci,
            c.breaks,
            *(*c.mbyte).arabic != 0 && *(*c.mbyte).bidi == 0,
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
        let l = &crate::input::edit::retired::reovim_insert_lifecycle_host;
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        let ind = &*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
            .cast::<crate::value::indent::IndentEditHost>());
        let mut mode = delete_mode;
        let mut temp = 0;
        let mut did = false;
        let mut fix = false;
        if crate::storage::buffer::reovim_buffer_empty(buffer(e).cast(), (*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).buffer())
            || (!*((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
                && (((*cursor(e)).line == 1 && (*cursor(e)).col == 0)
                    || (!crate::input::edit::controller::backspace_allowed(115)
                        && ((*super::retired::arrow_used()
                            && !crate::storage::buffer::reovim_buffer_type(
                                buffer(e).cast(),
                                4,
                                (*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).buffer(),
                            ))
                            || ((*cursor(e)).line == (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).line
                                && (*cursor(e)).col <= (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).col)))
                    || (!crate::input::edit::controller::backspace_allowed(105)
                        && !*super::retired::arrow_used()
                        && *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>() > 0
                        && (*cursor(e)).col <= *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>())
                    || (!crate::input::edit::controller::backspace_allowed(108) && (*cursor(e)).col == 0)))
        {
            crate::input::edit::movement::beep(crate::input::edit::controller::BACKSPACE_BEEP);
            return false;
        }
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return false;
        }
        let in_indent = crate::value::indent::reovim_inindent(0, ind);
        if in_indent {
            *crate::input::edit::edit_hf::cindent() = false;
        }
        *(&raw mut crate::startup::globals_retired::end_comment_pending).cast::<i32>() = 0;
        if *((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
            crate::input::edit::lifecycle::increment();
        }
        if (*cursor(e)).extra > 0 {
            if mode == 1 {
                (*cursor(e)).extra -= 1;
                return true;
            }
            if mode == 2 {
                (*cursor(e)).extra = 0;
                return true;
            }
            (*cursor(e)).extra = 0;
        }
        if (*cursor(e)).col == 0 {
            let start_line = (*((&raw mut crate::startup::globals_retired::Insstart)
                .cast::<crate::value::mbyte::Position>()))
            .line;
            if (*cursor(e)).line == start_line
                || *((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
            {
                if crate::storage::undo::reovim_undo_save_current(
                    (*cursor(e)).line - 2,
                    (*cursor(e)).line + 1,
                    (&raw const crate::storage::undo::retired::reovim_storage_undo_host)
                        .cast::<crate::storage::undo::UndoHost>(),
                ) == 0
                {
                    return false;
                }
                (*((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>()))
                .line -= 1;
                (*((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>()))
                .col = crate::storage::memline::reovim_ml_length(
                    (*((&raw mut crate::startup::globals_retired::Insstart)
                        .cast::<crate::value::mbyte::Position>()))
                    .line,
                    (*((&raw const crate::storage::change::retired::reovim_storage_change_host)
                        .cast::<crate::storage::change::ChangeHost>()))
                    .memline(),
                );
            }
            let mut saved = -1;
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                saved = super::reovim_replace_pop_if_nul(e);
            }
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0
                && (*cursor(e)).line <= start_line
            {
                crate::input::edit::edit_hf::decrement();
            } else {
                if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 == 0
                    || (*cursor(e)).line
                        > *(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>()
                {
                    temp = crate::input::edit::lifecycle::cursor_character();
                    (*cursor(e)).line -= 1;
                    if crate::input::edit::lifecycle::format_option(97)
                        && crate::input::edit::lifecycle::format_option(119)
                    {
                        let line = crate::storage::memline::reovim_ml_get_buf(
                            buffer(e).cast(),
                            (*cursor(e)).line,
                            (*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).memline(),
                        );
                        let length = crate::storage::memline::reovim_ml_length(
                            (*cursor(e)).line,
                            (*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).memline(),
                        );
                        if length > 0 && *line.add((length - 1) as usize) == 32 {
                            let new = crate::allocation::reovim_xmemdupz(
                                line.cast(),
                                (length - 1) as usize,
                                crate::input::edit::edit_hf::allocation(),
                            )
                            .cast();
                            let cached = spacing::lines();
                            if (*cached).flags & 0x12 != 0 {
                                crate::allocation::reovim_xfree(
                                    (*cached).text.cast(),
                                    crate::input::edit::edit_hf::allocation(),
                                );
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
                if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                    let old = *(*crate::input::buffer::buffer_hf::state()).mode;
                    *(*crate::input::buffer::buffer_hf::state()).mode.cast_mut() = 1;
                    while saved > 0 {
                        let column = (*cursor(e)).col;
                        super::reovim_mb_replace_pop_ins(e);
                        (*cursor(e)).col = column;
                        saved = super::reovim_replace_pop_if_nul(e);
                    }
                    super::reovim_replace_pop_ins(e);
                    *(*crate::input::buffer::buffer_hf::state()).mode.cast_mut() = old;
                }
            }
            *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        } else {
            if *((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
                crate::input::edit::edit_hf::decrement();
            }
            let mut minimum = 0;
            if mode == 4
                && (*buffer(e).add(AUTOINDENT).cast::<i32>() != 0
                    || crate::input::edit::controller::indent_on())
                && !*((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
            {
                let column = (*cursor(e)).col;
                super::motion::reovim_beginline(
                    1,
                    (&raw const crate::input::edit::retired::reovim_insert_motion_host),
                );
                if (*cursor(e)).col < column {
                    minimum = (*cursor(e)).col;
                    fix = true;
                }
                (*cursor(e)).col = column;
            }
            if mode == 1
                && ((*super::retired::p_sta() != 0 && in_indent)
                    || ((spacing::soft() != 0
                        || spacing::count(crate::input::edit::spacing::VARIABLE_SOFT) != 0)
                        && (*cursor(e)).col > 0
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
                let line = super::arrow::current_line(a);
                let end = line.add((*cursor(e)).col as usize);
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
                    column += nowrap(buffer(e).cast(), ci.ptr, tabs, column, ci.chr.value);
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
                        ind.tabstops,
                    );
                }
                loop {
                    let size = nowrap(
                        buffer(e).cast(),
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
                while (*cursor(e)).col > stop {
                    crate::input::edit::edit_hf::decrement();
                    if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                        if (*cursor(e)).line
                            != (*((&raw mut crate::startup::globals_retired::Insstart)
                                .cast::<crate::value::mbyte::Position>()))
                            .line
                            || (*cursor(e)).col
                                >= (*((&raw mut crate::startup::globals_retired::Insstart)
                                    .cast::<crate::value::mbyte::Position>()))
                                .col
                        {
                            super::lifecycle::reovim_replace_do_bs(-1, l);
                        }
                    } else {
                        crate::input::edit::lifecycle::delete_character(false);
                    }
                }
                while space_column < wanted {
                    if (*cursor(e)).line
                        == (*(&raw const crate::startup::globals_retired::Insstart_orig)
                            .cast::<crate::value::mbyte::Position>())
                        .line
                        && (*cursor(e)).col
                            < (*(&raw const crate::startup::globals_retired::Insstart_orig)
                                .cast::<crate::value::mbyte::Position>())
                            .col
                    {
                        (*(&raw const crate::startup::globals_retired::Insstart_orig)
                            .cast::<crate::value::mbyte::Position>()
                            .cast_mut())
                        .col = (*cursor(e)).col;
                    }
                    if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 != 0 {
                        crate::storage::change::reovim_change_insert_character(32, (&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>());
                    } else {
                        crate::storage::change::reovim_change_insert_string(
                            c" ".as_ptr().cast_mut().cast(),
                            1,
                            (&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>(),
                        );
                        if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                            super::reovim_replace_push_nul(e);
                        }
                    }
                    space_column += 1;
                }
            } else {
                let mut category = class(super::lifecycle::cursor_text());
                loop {
                    if !*((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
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
                        if !*((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
                            crate::input::edit::lifecycle::increment();
                        } else if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                            crate::input::edit::edit_hf::decrement();
                        }
                        break;
                    }
                    if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                        super::lifecycle::reovim_replace_do_bs(-1, l);
                    } else {
                        let mut composing = false;
                        if *(*((&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>())).delcombine() != 0 {
                            let p = super::lifecycle::cursor_text();
                            composing = ((*crate::input::edit::edit_hf::mbyte()).compose)(
                                p,
                                p.add(crate::utf8::reovim_utf_ptr2len(p) as usize),
                                ptr::null_mut(),
                            );
                        }
                        crate::input::edit::lifecycle::delete_character(false);
                        if composing {
                            crate::input::edit::lifecycle::increment();
                        }
                        if *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() != 0
                        {
                            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() -=
                                1;
                            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() +=
                                1;
                        }
                        if *((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
                            && crate::input::edit::lifecycle::cursor_character() == 0
                        {
                            break;
                        }
                    }
                    if mode == 1 {
                        break;
                    }
                    if !(*((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
                        || ((*cursor(e)).col > minimum
                            && (crate::input::edit::controller::backspace_allowed(112)
                                || (*cursor(e)).line != (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).line
                                || (*cursor(e)).col != (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).col)))
                    {
                        break;
                    }
                }
            }
            did = true;
        }
        *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>() = false;
        if (*cursor(e)).col <= 1 {
            *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        }
        if fix {
            crate::value::indent::reovim_fix_indent(ind);
        }
        crate::input::buffer::reovim_AppendCharToRedobuff(character, b);
        if (*cursor(e)).line
            == (*(&raw const crate::startup::globals_retired::Insstart_orig)
                .cast::<crate::value::mbyte::Position>())
            .line
            && (*cursor(e)).col
                < (*(&raw const crate::startup::globals_retired::Insstart_orig)
                    .cast::<crate::value::mbyte::Position>())
                .col
        {
            (*(&raw const crate::startup::globals_retired::Insstart_orig)
                .cast::<crate::value::mbyte::Position>()
                .cast_mut())
            .col = (*cursor(e)).col;
        }
        let mut opt = *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();
        while *opt != 0 {
            if *opt == b'v' {
                if *(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>() == -1 {
                    *(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>() =
                        *(*crate::input::buffer::buffer_hf::current_window())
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
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::plines::reovim_charsize_nowrap(a0, a1, a2, a3, a4, (*v).text)
    }
}
