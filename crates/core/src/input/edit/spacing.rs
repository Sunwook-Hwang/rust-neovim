//! Tab insertion composes Rust input/indent/memline ownership without a Native controller hop.
use super::{buffer, cursor, text::CharacterSizeContext};
use core::ptr;
/// `offsetof(buf_T,b_p_sw)`.
pub(crate) const SHIFT: usize = 10624;
/// `offsetof(buf_T,b_p_vsts_array)`.
pub(crate) const VARIABLE_SOFT: usize = 10760;
/// `offsetof(buf_T,b_p_sts)`.
pub(crate) const SOFT: usize = 10648;
/// `offsetof(buf_T,b_p_et)`.
pub(crate) const EXPAND: usize = 10388;
pub(super) unsafe fn variable(offset: usize) -> *mut i32 {
    unsafe {
        *buffer(&crate::input::edit::retired::reovim_edit_host)
            .add(offset)
            .cast::<*mut i32>()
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
        *buffer(&crate::input::edit::retired::reovim_edit_host)
            .add(offset)
            .cast::<i64>()
    }
}
pub(super) unsafe fn shift() -> i32 {
    unsafe {
        let i = &*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
            .cast::<crate::value::indent::IndentEditHost>());
        let value = option(SHIFT);
        if value != 0 {
            value as i32
        } else {
            crate::regex::reovim_tabstop_at(
                0,
                option(crate::value::indent::retired::B_P_TS),
                variable(crate::value::indent::retired::B_P_VTS_ARRAY),
                false,
                i.tabstops,
            )
        }
    }
}
pub(super) unsafe fn soft() -> i32 {
    unsafe {
        let value = option(SOFT);
        if value < 0 { shift() } else { value as i32 }
    }
}
pub(super) unsafe fn lines() -> *mut crate::storage::memline::Lines {
    unsafe {
        buffer(&crate::input::edit::retired::reovim_edit_host)
            .add(crate::storage::memline::LINES_OFFSET)
            .cast()
    }
}
/// # Safety
/// Current line cache and insert services obey Native tab/replace ownership and reentry ordering.
pub unsafe extern "C" fn reovim_ins_tab(_host: *const core::ffi::c_void) -> bool {
    unsafe {
        let l = &crate::input::edit::retired::reovim_insert_lifecycle_host;
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        let indent = &*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
            .cast::<crate::value::indent::IndentEditHost>());
        if *(&raw const crate::input::edit::retired::Insstart_blank_vcol).cast::<i32>()
            == crate::input::edit::movement::MAX_COLUMN
            && (*cursor(e)).line
                == (*((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>()))
                .line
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
            *crate::input::edit::edit_hf::cindent() = false;
        }
        if *buffer(e).add(EXPAND).cast::<i32>() == 0
            && !(*super::retired::p_sta() != 0
                && in_indent
                && (count(crate::value::indent::retired::B_P_VTS_ARRAY) > 1
                    || (count(crate::value::indent::retired::B_P_VTS_ARRAY) == 1
                        && crate::regex::reovim_tabstop_first(
                            variable(crate::value::indent::retired::B_P_VTS_ARRAY),
                            indent.tabstops,
                        ) != shift())
                    || (count(crate::value::indent::retired::B_P_VTS_ARRAY) == 0
                        && option(crate::value::indent::retired::B_P_TS) != i64::from(shift()))))
            && count(VARIABLE_SOFT) == 0
            && soft() == 0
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
            let width = shift();
            width
                - super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ) % width
        } else if count(VARIABLE_SOFT) > 0 || option(SOFT) != 0 {
            crate::render::reovim_tabstop_padding(
                super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ),
                i64::from(soft()),
                variable(VARIABLE_SOFT),
            )
        } else {
            crate::render::reovim_tabstop_padding(
                super::ui::reovim_get_nolist_virtcol(
                    (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                        .cast::<crate::input::edit::ui::InsertUiHost>(),
                ),
                option(crate::value::indent::retired::B_P_TS),
                variable(crate::value::indent::retired::B_P_VTS_ARRAY),
            )
        };
        crate::storage::change::reovim_change_insert_character(
            32,
            (&raw const crate::storage::change::retired::reovim_storage_change_host)
                .cast::<crate::storage::change::ChangeHost>(),
        );
        loop {
            padding -= 1;
            if padding <= 0 {
                break;
            }
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 != 0 {
                crate::storage::change::reovim_change_insert_character(
                    32,
                    (&raw const crate::storage::change::retired::reovim_storage_change_host)
                        .cast::<crate::storage::change::ChangeHost>(),
                );
            } else {
                crate::storage::change::reovim_change_insert_string(
                    c" ".as_ptr().cast_mut().cast(),
                    1,
                    (&raw const crate::storage::change::retired::reovim_storage_change_host)
                        .cast::<crate::storage::change::ChangeHost>(),
                );
                if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0 {
                    super::reovim_replace_push_nul(e);
                }
            }
        }
        if *buffer(e).add(EXPAND).cast::<i32>() == 0
            && (count(VARIABLE_SOFT) > 0
                || soft() > 0
                || (*super::retired::p_sta() != 0 && in_indent))
        {
            let mut saved_line = ptr::null_mut();
            let mut position = *cursor(e);
            let mut change_column = -1;
            let saved_list = *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::ui::LIST)
                .cast::<i32>();
            let target_cursor;
            let mut p;
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 != 0 {
                let line = super::arrow::current_line(a);
                let length = crate::storage::memline::reovim_ml_length(
                    (*cursor(e)).line,
                    (*((&raw const crate::storage::change::retired::reovim_storage_change_host)
                        .cast::<crate::storage::change::ChangeHost>()))
                    .memline(),
                );
                saved_line = crate::allocation::reovim_xstrnsave(
                    line,
                    length as usize,
                    crate::input::edit::edit_hf::allocation(),
                );
                p = saved_line.add(position.col as usize);
                target_cursor = ptr::addr_of_mut!(position);
            } else {
                p = super::lifecycle::cursor_text();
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
                *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::ui::LIST)
                    .cast::<i32>() = 0;
            }
            let mut first = *cursor(e);
            while first.col > 0 && matches!(*p.sub(1), b' ' | b'\t') {
                first.col -= 1;
                p = p.sub(1);
            }
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0
                && first.line
                    == (*((&raw mut crate::startup::globals_retired::Insstart)
                        .cast::<crate::value::mbyte::Position>()))
                    .line
                && first.col
                    < (*((&raw mut crate::startup::globals_retired::Insstart)
                        .cast::<crate::value::mbyte::Position>()))
                    .col
            {
                p = p.add(
                    ((*((&raw mut crate::startup::globals_retired::Insstart)
                        .cast::<crate::value::mbyte::Position>()))
                    .col - first.col) as usize,
                );
                first.col = (*((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>()))
                .col;
            }
            let mut vcol = 0;
            let mut wanted = 0;
            crate::input::edit::lifecycle::virtual_column(
                *crate::input::buffer::buffer_hf::current_window(),
                &mut first,
                &mut vcol,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            crate::input::edit::lifecycle::virtual_column(
                *crate::input::buffer::buffer_hf::current_window(),
                target_cursor,
                &mut wanted,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            let tab = c"\t".as_ptr().cast_mut().cast();
            let mut context: CharacterSizeContext = core::mem::zeroed();
            let raw = ptr::addr_of_mut!(context).cast();
            let ch = &*indent.cursor;
            let mut typ = ch.init_size(
                raw,
                *crate::input::buffer::buffer_hf::current_window(),
                0,
                tab,
            );
            while matches!(*p, b' ' | b'\t') {
                let width = ch.char_size(typ, vcol, tab, 9, raw).width;
                if vcol + width > wanted {
                    break;
                }
                if *p != 9 {
                    *p = 9;
                    if change_column < 0 {
                        change_column = first.col;
                        if first.line
                            == (*((&raw mut crate::startup::globals_retired::Insstart)
                                .cast::<crate::value::mbyte::Position>()))
                            .line
                            && first.col
                                < (*((&raw mut crate::startup::globals_retired::Insstart)
                                    .cast::<crate::value::mbyte::Position>()))
                                .col
                        {
                            (*((&raw mut crate::startup::globals_retired::Insstart)
                                .cast::<crate::value::mbyte::Position>()))
                            .col = first.col;
                        }
                    }
                }
                first.col += 1;
                p = p.add(1);
                vcol += width;
            }
            if change_column >= 0 {
                let mut replace_offset = 0;
                typ = ch.init_size(
                    raw,
                    *crate::input::buffer::buffer_hf::current_window(),
                    0,
                    p,
                );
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
                    if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 == 0 {
                        let cached = lines();
                        let length = (*cached).text_length - removed;
                        let new = crate::allocation::reovim_xmalloc(
                            length as usize,
                            crate::input::edit::edit_hf::allocation(),
                        )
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
                            crate::allocation::reovim_xfree(
                                (*cached).text.cast(),
                                crate::input::edit::edit_hf::allocation(),
                            );
                        }
                        (*cached).text = new;
                        (*cached).text_length = length;
                        (*cached).flags = ((*cached).flags | 2) & !1;
                        crate::storage::change::reovim_change_inserted(
                            first.line,
                            change_column,
                            (*target_cursor).col - change_column,
                            first.col - change_column,
                            (&raw const crate::storage::change::retired::reovim_storage_change_host).cast::<crate::storage::change::ChangeHost>(),
                        );
                    } else {
                        let length = core::ffi::CStr::from_ptr(p.add(removed as usize).cast())
                            .to_bytes()
                            .len()
                            + 1;
                        ptr::copy(p.add(removed as usize), p, length);
                    }
                    if *(*crate::input::buffer::buffer_hf::state()).mode & 0x100 != 0
                        && *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 == 0
                    {
                        for _ in 0..removed {
                            super::reovim_replace_join(replace_offset, e);
                        }
                    }
                }
                (*target_cursor).col -= removed;
                if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 != 0 {
                    super::lifecycle::reovim_backspace_until_column(change_column, l);
                    crate::storage::change::reovim_change_insert_bytes(
                        saved_line.add(change_column as usize),
                        ((*target_cursor).col - change_column) as usize,
                        (&raw const crate::storage::change::retired::reovim_storage_change_host)
                            .cast::<crate::storage::change::ChangeHost>(),
                    );
                }
            }
            if *(*crate::input::buffer::buffer_hf::state()).mode & 0x200 != 0 {
                crate::allocation::reovim_xfree(
                    saved_line.cast(),
                    crate::input::edit::edit_hf::allocation(),
                );
            }
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::ui::LIST)
                .cast::<i32>() = saved_list;
        }
        false
    }
}
