//! Backspace owns line/word/indent decisions and composes replace, undo and memline kernels.
use super::{
    buffer, cursor,
    spacing::{self},
};
use core::ptr;
#[repr(C)]
pub struct BackspaceHost {
    pub autoindent: usize,
    pub tab_character: usize,
}
fn white(c: i32) -> bool {
    matches!(c, 9 | 32)
}
fn space(c: i32) -> bool {
    matches!(c, 9..=13 | 32)
}
unsafe fn class(p: *const u8) -> i32 {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let e = &*(*(*(*t.controller).lifecycle).arrow).edit;
        crate::unicode::reovim_mb_class(
            p,
            buffer(e).add(t.keyword_offset).cast(),
            super::reovim_input_unicode_property,
        )
    }
}
unsafe fn word(c: i32) -> bool {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let e = &*(*(*(*t.controller).lifecycle).arrow).edit;
        crate::unicode::reovim_isword(
            c,
            buffer(e).add(t.keyword_offset).cast(),
            super::reovim_input_unicode_property,
        )
    }
}
unsafe fn next(ci: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*(*t.indent).cursor;
        crate::render::reovim_utfc_next_direct(
            ci,
            c.breaks,
            *(*c.mbyte).arabic != 0 && *(*c.mbyte).bidi == 0,
        )
    }
}
/// # Safety
/// Native cursor, line ownership and callbacks follow backspace/replace-mode reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_bs(
    character: i32,
    delete_mode: i32,
    inserted_space: *mut i32,
    host: *const BackspaceHost,
) -> bool {
    unsafe {
        let h = &*host;
        let sp = &*(&raw const crate::input::edit::retired::reovim_insert_spacing_host)
            .cast::<crate::input::edit::spacing::SpacingHost>();
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let ind = &*t.indent;
        let mut mode = delete_mode;
        let mut temp = 0;
        let mut did = false;
        let mut fix = false;
        if crate::storage::buffer::reovim_buffer_empty(buffer(e).cast(), (*t.changes).buffer)
            || (!*l.reverse
                && (((*cursor(e)).line == 1 && (*cursor(e)).col == 0)
                    || (!c.backspace_allowed(115)
                        && ((*super::retired::arrow_used()
                            && !crate::storage::buffer::reovim_buffer_type(
                                buffer(e).cast(),
                                4,
                                (*t.changes).buffer,
                            ))
                            || ((*cursor(e)).line == (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).line
                                && (*cursor(e)).col <= (*(&raw const crate::startup::globals_retired::Insstart_orig).cast::<crate::value::mbyte::Position>()).col)))
                    || (!c.backspace_allowed(105)
                        && !*super::retired::arrow_used()
                        && *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>() > 0
                        && (*cursor(e)).col <= *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>())
                    || (!c.backspace_allowed(108) && (*cursor(e)).col == 0)))
        {
            m.beep(c.backspace_beep);
            return false;
        }
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return false;
        }
        let in_indent = crate::value::indent::reovim_inindent(0, ind);
        if in_indent {
            *e.cindent = false;
        }
        *(&raw mut crate::startup::globals_retired::end_comment_pending).cast::<i32>() = 0;
        if *l.reverse {
            l.increment();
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
            let start_line = (*a.start).line;
            if (*cursor(e)).line == start_line || *l.reverse {
                if crate::storage::undo::reovim_undo_save_current(
                    (*cursor(e)).line - 2,
                    (*cursor(e)).line + 1,
                    (&raw const crate::storage::undo::retired::reovim_storage_undo_host)
                        .cast::<crate::storage::undo::UndoHost>(),
                ) == 0
                {
                    return false;
                }
                (*a.start).line -= 1;
                (*a.start).col = crate::storage::memline::reovim_ml_length(
                    (*a.start).line,
                    (*t.changes).memline,
                );
            }
            let mut saved = -1;
            if *(*b.state).mode & 0x100 != 0 {
                saved = super::reovim_replace_pop_if_nul(e);
            }
            if *(*b.state).mode & 0x100 != 0 && (*cursor(e)).line <= start_line {
                e.decrement();
            } else {
                if *(*b.state).mode & 0x200 == 0
                    || (*cursor(e)).line
                        > *(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>()
                {
                    temp = l.character();
                    (*cursor(e)).line -= 1;
                    if l.format_option(97) && l.format_option(119) {
                        let line = crate::storage::memline::reovim_ml_get_buf(
                            buffer(e).cast(),
                            (*cursor(e)).line,
                            (*t.changes).memline,
                        );
                        let length = crate::storage::memline::reovim_ml_length(
                            (*cursor(e)).line,
                            (*t.changes).memline,
                        );
                        if length > 0 && *line.add((length - 1) as usize) == 32 {
                            let new = crate::allocation::reovim_xmemdupz(
                                line.cast(),
                                (length - 1) as usize,
                                e.allocation,
                            )
                            .cast();
                            let cached = spacing::lines();
                            if (*cached).flags & 0x12 != 0 {
                                crate::allocation::reovim_xfree(
                                    (*cached).text.cast(),
                                    e.allocation,
                                );
                            }
                            (*cached).text = new;
                            (*cached).text_length -= 1;
                            (*cached).flags |= 2;
                        }
                    }
                    c.join(2, false, false, false, false);
                    if temp == 0 && l.character() != 0 {
                        l.increment();
                    }
                } else {
                    e.decrement();
                }
                if *(*b.state).mode & 0x100 != 0 {
                    let old = *(*b.state).mode;
                    *(*b.state).mode.cast_mut() = 1;
                    while saved > 0 {
                        let column = (*cursor(e)).col;
                        super::reovim_mb_replace_pop_ins(e);
                        (*cursor(e)).col = column;
                        saved = super::reovim_replace_pop_if_nul(e);
                    }
                    super::reovim_replace_pop_ins(e);
                    *(*b.state).mode.cast_mut() = old;
                }
            }
            *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        } else {
            if *l.reverse {
                e.decrement();
            }
            let mut minimum = 0;
            if mode == 4
                && (*buffer(e).add(h.autoindent).cast::<i32>() != 0 || c.indent_on())
                && !*l.reverse
            {
                let column = (*cursor(e)).col;
                super::motion::reovim_beginline(1, m.motion);
                if (*cursor(e)).col < column {
                    minimum = (*cursor(e)).col;
                    fix = true;
                }
                (*cursor(e)).col = column;
            }
            if mode == 1
                && ((*super::retired::p_sta() != 0 && in_indent)
                    || ((spacing::soft(sp) != 0 || spacing::count(sp.variable_soft) != 0)
                        && (*cursor(e)).col > 0
                        && (*super::lifecycle::cursor_text(l).sub(1) == 9
                            || (*super::lifecycle::cursor_text(l).sub(1) == 32
                                && (*inserted_space == 0 || *super::retired::arrow_used())))))
            {
                *inserted_space = 0;
                let tabs = *(*b.current_window)
                    .cast::<u8>()
                    .add(
                        (*(&raw const crate::input::edit::retired::reovim_insert_ui_host)
                            .cast::<crate::input::edit::ui::InsertUiHost>())
                        .list,
                    )
                    .cast::<i32>()
                    == 0
                    || *(*b.current_window)
                        .cast::<u8>()
                        .add(h.tab_character)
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
                    column += h.nowrap(buffer(e).cast(), ci.ptr, tabs, column, ci.chr.value);
                    ci = next(ci);
                    previous = current;
                }
                let mut wanted = if column > 0 { column - 1 } else { 0 };
                if *super::retired::p_sta() != 0 && in_indent {
                    wanted -= wanted % spacing::shift(sp);
                } else {
                    wanted = crate::regex::reovim_tabstop_start(
                        wanted,
                        spacing::soft(sp),
                        spacing::variable(sp.variable_soft),
                        ind.tabstops,
                    );
                }
                loop {
                    let size = h.nowrap(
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
                    e.decrement();
                    if *(*b.state).mode & 0x100 != 0 {
                        if (*cursor(e)).line != (*a.start).line
                            || (*cursor(e)).col >= (*a.start).col
                        {
                            super::lifecycle::reovim_replace_do_bs(-1, l);
                        }
                    } else {
                        l.delete_character(false);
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
                    if *(*b.state).mode & 0x200 != 0 {
                        crate::storage::change::reovim_change_insert_character(32, t.changes);
                    } else {
                        crate::storage::change::reovim_change_insert_string(
                            c" ".as_ptr().cast_mut().cast(),
                            1,
                            t.changes,
                        );
                        if *(*b.state).mode & 0x100 != 0 {
                            super::reovim_replace_push_nul(e);
                        }
                    }
                    space_column += 1;
                }
            } else {
                let mut category = class(super::lifecycle::cursor_text(l));
                loop {
                    if !*l.reverse {
                        e.decrement();
                    }
                    let ch = l.character();
                    let previous = category;
                    category = class(super::lifecycle::cursor_text(l));
                    if mode == 2 && !space(ch) {
                        mode = 3;
                        temp = i32::from(word(ch));
                    } else if mode == 3
                        && (space(ch) || i32::from(word(ch)) != temp || previous != category)
                    {
                        if !*l.reverse {
                            l.increment();
                        } else if *(*b.state).mode & 0x100 != 0 {
                            e.decrement();
                        }
                        break;
                    }
                    if *(*b.state).mode & 0x100 != 0 {
                        super::lifecycle::reovim_replace_do_bs(-1, l);
                    } else {
                        let mut composing = false;
                        if *(*t.changes).delcombine != 0 {
                            let p = super::lifecycle::cursor_text(l);
                            composing = ((*e.mbyte).compose)(
                                p,
                                p.add(crate::utf8::reovim_utf_ptr2len(p) as usize),
                                ptr::null_mut(),
                            );
                        }
                        l.delete_character(false);
                        if composing {
                            l.increment();
                        }
                        if *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() != 0
                        {
                            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() -=
                                1;
                            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() +=
                                1;
                        }
                        if *l.reverse && l.character() == 0 {
                            break;
                        }
                    }
                    if mode == 1 {
                        break;
                    }
                    if !(*l.reverse
                        || ((*cursor(e)).col > minimum
                            && (c.backspace_allowed(112)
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
                    *(&raw mut crate::startup::globals_retired::dollar_vcol).cast::<i32>() = *(*b
                        .current_window)
                        .cast::<u8>()
                        .add(
                            (*(&raw const crate::input::edit::retired::reovim_insert_ui_host)
                                .cast::<crate::input::edit::ui::InsertUiHost>())
                            .virtual_column,
                        )
                        .cast::<i32>();
                }
                break;
            }
            opt = opt.add(1);
        }
        if did {
            a.open_fold();
        }
        did
    }
}

impl BackspaceHost {
    #[inline]
    pub(crate) unsafe fn nowrap(
        &self,
        a0: *mut core::ffi::c_void,
        a1: *const u8,
        a2: bool,
        a3: i32,
        a4: i32,
    ) -> i32 {
        unsafe {
            let e = &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                .cast::<crate::input::edit::text::InsertTextHost>())
            .controller)
                .lifecycle)
                .arrow)
                .edit;
            let v = super::viewport(e);
            crate::cursor::plines::reovim_charsize_nowrap(a0, a1, a2, a3, a4, (*v).text)
        }
    }
}
