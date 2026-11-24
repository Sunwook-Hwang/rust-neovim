//! Tab insertion composes Rust input/indent/memline ownership without a Native controller hop.
use super::{buffer, cursor, text::CharacterSizeContext};
use core::ptr;
#[repr(C)]
pub struct SpacingHost {
    pub expand: usize,
    pub soft: usize,
    pub variable_soft: usize,
    pub shift: usize,
}
pub(super) unsafe fn variable(offset: usize) -> *mut i32 {
    unsafe {
        let e = &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>())
        .controller)
            .lifecycle)
            .arrow;
        *buffer(&*e.edit).add(offset).cast::<*mut i32>()
    }
}
pub(super) unsafe fn count(offset: usize) -> i32 {
    unsafe {
        let p = variable(offset);
        if p.is_null() { 0 } else { *p }
    }
}
unsafe fn option(offset: usize) -> i64 {
    unsafe {
        let e = &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>())
        .controller)
            .lifecycle)
            .arrow;
        *buffer(&*e.edit).add(offset).cast::<i64>()
    }
}
pub(super) unsafe fn shift(h: &SpacingHost) -> i32 {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let i = &*t.indent;
        let value = option(h.shift);
        if value != 0 {
            value as i32
        } else {
            crate::regex::reovim_tabstop_at(
                0,
                option(i.buf_ts),
                variable(i.buf_vts),
                false,
                i.tabstops,
            )
        }
    }
}
pub(super) unsafe fn soft(h: &SpacingHost) -> i32 {
    unsafe {
        let value = option(h.soft);
        if value < 0 { shift(h) } else { value as i32 }
    }
}
pub(super) unsafe fn lines() -> *mut crate::storage::memline::Lines {
    unsafe {
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let e = &*(*(*t.controller).lifecycle).arrow;
        buffer(&*e.edit)
            .add((*(*t.changes).memline).lines_offset)
            .cast()
    }
}
/// # Safety
/// Current line cache and insert services obey Native tab/replace ownership and reentry ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_tab(host: *const SpacingHost) -> bool {
    unsafe {
        let h = &*host;
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let indent = &*t.indent;
        if *(&raw const crate::input::edit::retired::Insstart_blank_vcol).cast::<i32>()
            == m.max_column
            && (*cursor(e)).line == (*a.start).line
        {
            *(&raw const crate::input::edit::retired::Insstart_blank_vcol)
                .cast::<i32>()
                .cast_mut() = super::ui::reovim_get_nolist_virtcol(
                (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                    .cast::<crate::input::edit::ui::InsertUiHost>(),
            );
        }
        if super::arrow::reovim_echeck_abbr(265, a) {
            return false;
        }
        let in_indent = crate::value::indent::reovim_inindent(0, indent);
        if in_indent {
            *e.cindent = false;
        }
        if *buffer(e).add(h.expand).cast::<i32>() == 0
            && !(*super::retired::p_sta() != 0
                && in_indent
                && (count(indent.buf_vts) > 1
                    || (count(indent.buf_vts) == 1
                        && crate::regex::reovim_tabstop_first(
                            variable(indent.buf_vts),
                            indent.tabstops,
                        ) != shift(h))
                    || (count(indent.buf_vts) == 0
                        && option(indent.buf_ts) != i64::from(shift(h)))))
            && count(h.variable_soft) == 0
            && soft(h) == 0
        {
            return true;
        }
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return true;
        }
        *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>() = false;
        crate::input::buffer::reovim_AppendToRedobuff(c"\t".as_ptr().cast(), b);
        let mut padding = if *super::retired::p_sta() != 0 && in_indent {
            let width = shift(h);
            width
                - super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ) % width
        } else if count(h.variable_soft) > 0 || option(h.soft) != 0 {
            crate::render::reovim_tabstop_padding(
                super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ),
                i64::from(soft(h)),
                variable(h.variable_soft),
            )
        } else {
            crate::render::reovim_tabstop_padding(
                super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ),
                option(indent.buf_ts),
                variable(indent.buf_vts),
            )
        };
        crate::storage::change::reovim_change_insert_character(32, t.changes);
        loop {
            padding -= 1;
            if padding <= 0 {
                break;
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
        }
        if *buffer(e).add(h.expand).cast::<i32>() == 0
            && (count(h.variable_soft) > 0
                || soft(h) > 0
                || (*super::retired::p_sta() != 0 && in_indent))
        {
            let mut saved_line = ptr::null_mut();
            let mut position = *cursor(e);
            let mut change_column = -1;
            let saved_list = *(*b.current_window)
                .cast::<u8>()
                .add(
                    (*(&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>())
                    .list,
                )
                .cast::<i32>();
            let target_cursor;
            let mut p;
            if *(*b.state).mode & 0x200 != 0 {
                let line = super::arrow::current_line(a);
                let length = crate::storage::memline::reovim_ml_length(
                    (*cursor(e)).line,
                    (*t.changes).memline,
                );
                saved_line =
                    crate::allocation::reovim_xstrnsave(line, length as usize, e.allocation);
                p = saved_line.add(position.col as usize);
                target_cursor = ptr::addr_of_mut!(position);
            } else {
                p = super::lifecycle::cursor_text(l);
                target_cursor = cursor(e);
            }
            let mut option =
                *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();
            let mut list_width = false;
            while *option != 0 {
                if *option == b'L' {
                    list_width = true;
                    break;
                }
                option = option.add(1);
            }
            if !list_width {
                *(*b.current_window)
                    .cast::<u8>()
                    .add(
                        (*(&raw const crate::input::edit::retired::reovim_insert_ui_host)
                            .cast::<crate::input::edit::ui::InsertUiHost>())
                        .list,
                    )
                    .cast::<i32>() = 0;
            }
            let mut first = *cursor(e);
            while first.col > 0 && matches!(*p.sub(1), b' ' | b'\t') {
                first.col -= 1;
                p = p.sub(1);
            }
            if *(*b.state).mode & 0x100 != 0
                && first.line == (*a.start).line
                && first.col < (*a.start).col
            {
                p = p.add(((*a.start).col - first.col) as usize);
                first.col = (*a.start).col;
            }
            let mut vcol = 0;
            let mut wanted = 0;
            l.virtual_column(
                *b.current_window,
                &mut first,
                &mut vcol,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            l.virtual_column(
                *b.current_window,
                target_cursor,
                &mut wanted,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            let tab = c"\t".as_ptr().cast_mut().cast();
            let mut context: CharacterSizeContext = core::mem::zeroed();
            let raw = ptr::addr_of_mut!(context).cast();
            let ch = &*indent.cursor;
            let mut typ = ch.init_size(raw, *b.current_window, 0, tab);
            while matches!(*p, b' ' | b'\t') {
                let width = ch.char_size(typ, vcol, tab, 9, raw).width;
                if vcol + width > wanted {
                    break;
                }
                if *p != 9 {
                    *p = 9;
                    if change_column < 0 {
                        change_column = first.col;
                        if first.line == (*a.start).line && first.col < (*a.start).col {
                            (*a.start).col = first.col;
                        }
                    }
                }
                first.col += 1;
                p = p.add(1);
                vcol += width;
            }
            if change_column >= 0 {
                let mut replace_offset = 0;
                typ = ch.init_size(raw, *b.current_window, 0, p);
                while vcol < wanted && *p == 32 {
                    vcol += ch.char_size(typ, vcol, p, 32, raw).width;
                    p = p.add(1);
                    replace_offset += 1;
                }
                if vcol > wanted {
                    p = p.sub(1);
                    replace_offset -= 1;
                }
                first.col += replace_offset;
                let removed = (*target_cursor).col - first.col;
                if removed > 0 {
                    if *(*b.state).mode & 0x200 == 0 {
                        let cached = lines();
                        let length = (*cached).text_length - removed;
                        let new = crate::allocation::reovim_xmalloc(length as usize, e.allocation)
                            .cast::<u8>();
                        let column = p.offset_from((*cached).text);
                        if column > 0 {
                            ptr::copy_nonoverlapping(p.offset(-column), new, column as usize);
                        }
                        ptr::copy_nonoverlapping(
                            p.add(removed as usize),
                            new.offset(column),
                            (length as isize - column) as usize,
                        );
                        if (*cached).flags & 0x12 != 0 {
                            crate::allocation::reovim_xfree((*cached).text.cast(), e.allocation);
                        }
                        (*cached).text = new;
                        (*cached).text_length = length;
                        (*cached).flags = ((*cached).flags | 2) & !1;
                        crate::storage::change::reovim_change_inserted(
                            first.line,
                            change_column,
                            (*target_cursor).col - change_column,
                            first.col - change_column,
                            t.changes,
                        );
                    } else {
                        let length = core::ffi::CStr::from_ptr(p.add(removed as usize).cast())
                            .to_bytes()
                            .len()
                            + 1;
                        ptr::copy(p.add(removed as usize), p, length);
                    }
                    if *(*b.state).mode & 0x100 != 0 && *(*b.state).mode & 0x200 == 0 {
                        for _ in 0..removed {
                            super::reovim_replace_join(replace_offset, e);
                        }
                    }
                }
                (*target_cursor).col -= removed;
                if *(*b.state).mode & 0x200 != 0 {
                    super::lifecycle::reovim_backspace_until_column(change_column, l);
                    crate::storage::change::reovim_change_insert_bytes(
                        saved_line.add(change_column as usize),
                        ((*target_cursor).col - change_column) as usize,
                        t.changes,
                    );
                }
            }
            if *(*b.state).mode & 0x200 != 0 {
                crate::allocation::reovim_xfree(saved_line.cast(), e.allocation);
            }
            *(*b.current_window)
                .cast::<u8>()
                .add(
                    (*(&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>())
                    .list,
                )
                .cast::<i32>() = saved_list;
        }
        false
    }
}
