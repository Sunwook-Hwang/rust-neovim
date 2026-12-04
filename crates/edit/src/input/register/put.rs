//! Character, line and block puts own their mutation sequence in Rust.
use super::{RegisterHost, YankRegister};
use crate::{
    decoration::ApiString,
    input::{buffer, edit},
    storage::{change, memline, undo},
    value::{indent, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
/// Every former `PutHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&PutHost` pointers.
pub type PutHost = u8;
#[inline]
pub(crate) unsafe fn fold(window: *mut c_void, line: i32, first: *mut i32, last: *mut i32) -> bool {
    unsafe {
        crate::fold::reovim_fold_has(
            window,
            line,
            first,
            last,
            &raw const crate::input::edit::reovim_fold_query_host,
        )
    }
}
#[inline]
pub(crate) unsafe fn terminal_paste(count: i32, lines: *mut ApiString, size: usize) {
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_paste(count, lines.cast_const(), size)
    }
}
#[inline]
pub(crate) unsafe fn preprocessor_left() -> bool {
    unsafe { crate::value::indent::retired::entry_preprocs_left() }
}
#[inline]
pub(crate) unsafe fn adjust_eol() {
    unsafe {
        crate::value::operators::reovim_adjust_cursor_eol(
            (&raw const crate::value::operators::retired::reovim_ops_host).cast(),
        )
    }
}
#[inline]
pub(crate) unsafe fn virtual_flags(window: *mut c_void) -> u32 {
    unsafe { crate::options::lifecycle::reovim_get_ve_flags(window) }
}
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn splice(
    buffer: *mut c_void,
    row: i32,
    col: i32,
    old_row: i32,
    old_col: i32,
    old_bytes: isize,
    new_row: i32,
    new_col: i32,
    new_bytes: isize,
    op: i32,
) {
    unsafe {
        let m = crate::input::input_hf::messages();
        let _ = m;
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
            buffer, row, col, old_row, old_col, old_bytes, new_row, new_col, new_bytes, op,
        )
    }
}
#[inline]
pub(crate) unsafe fn get_indent() -> i32 {
    unsafe {
        let m = crate::input::input_hf::messages();
        let _ = m;
        let h = &*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
            .cast::<crate::value::indent::IndentEditHost>());
        let b = buffer().cast::<u8>();
        crate::value::indent::reovim_indent_size_ts(
            current_text(),
            *b.add(crate::value::indent::retired::B_P_TS).cast::<i64>(),
            *b.add(crate::value::indent::retired::B_P_VTS_ARRAY)
                .cast::<*mut i32>(),
            h,
        )
    }
}
#[inline]
pub(crate) unsafe fn empty_register(name: i32) {
    unsafe {
        let m = crate::input::input_hf::messages();
        let text = if name == 0 {
            c"\"".as_ptr().cast()
        } else {
            crate::message::translated(name, false, &*m)
        };
        crate::message::typed_error(
            c"E353: Nothing in register %s".as_ptr().cast(),
            text,
            false,
            &*m,
        )
    }
}
#[inline]
pub(crate) unsafe fn too_long() {
    unsafe {
        let m = crate::input::input_hf::messages();
        crate::message::reovim_emsg(
            (crate::input::prompt::prompt_hf::translate)(
                (&raw const crate::startup::globals_retired::e_resulting_text_too_long)
                    .cast::<u8>(),
            ),
            m,
        );
    }
}
#[inline]
pub(crate) unsafe fn more_lines(count: i32) {
    unsafe {
        let m = crate::input::input_hf::messages();
        crate::message::reovim_msgmore(count, m)
    }
}
unsafe fn register() -> &'static RegisterHost {
    unsafe {
        &*(&raw const crate::input::register::retired::reovim_register_host)
            .cast::<crate::input::register::RegisterHost>()
    }
}
unsafe fn buffer() -> *mut c_void {
    unsafe { *super::reg_hf::current_buffer() }
}
unsafe fn window() -> *mut c_void {
    unsafe { *super::reg_hf::current_window() }
}
unsafe fn cursor() -> *mut Position {
    unsafe {
        window()
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast()
    }
}
unsafe fn start() -> *mut Position {
    unsafe {
        buffer()
            .cast::<u8>()
            .add(super::retired::BUF_OP_START)
            .cast()
    }
}
unsafe fn end() -> *mut Position {
    unsafe { buffer().cast::<u8>().add(super::retired::BUF_OP_END).cast() }
}
unsafe fn line(n: i32) -> *mut u8 {
    unsafe {
        memline::reovim_ml_get(
            n,
            (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                .cast::<crate::storage::memline::Host>(),
        )
    }
}
unsafe fn length(n: i32) -> i32 {
    unsafe {
        memline::reovim_ml_length(
            n,
            (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                .cast::<crate::storage::memline::Host>(),
        )
    }
}
unsafe fn current_text() -> *mut u8 {
    unsafe { line((*cursor()).line) }
}
unsafe fn cursor_text() -> *mut u8 {
    unsafe { current_text().add((*cursor()).col as usize) }
}
unsafe fn lines() -> i32 {
    unsafe {
        *buffer()
            .cast::<u8>()
            .add(crate::value::indent::retired::B_ML_LINE_COUNT)
            .cast::<i32>()
    }
}
unsafe fn is_terminal() -> bool {
    unsafe {
        !(*buffer()
            .cast::<u8>()
            .add(crate::input::register::retired::BUF_TERMINAL)
            .cast::<*mut c_void>())
        .is_null()
    }
}
unsafe fn duplicate(p: *const u8, n: usize) -> *mut u8 {
    unsafe { super::duplicate(register(), p, n) }
}
unsafe fn free(p: *mut u8) {
    unsafe { (*super::reg_hf::input()).free(p.cast()) }
}
unsafe fn allocate(n: usize) -> *mut u8 {
    unsafe { (*super::reg_hf::input()).allocate(n).cast() }
}
unsafe fn cluster(_h: &PutHost, p: *const u8) -> i32 {
    unsafe {
        crate::grapheme::reovim_utfc_ptr2len(p, crate::value::mbyte::retired::utf_composinglike)
    }
}
unsafe fn head(_h: &PutHost, base: *const u8, p: *const u8) -> i32 {
    unsafe {
        crate::value::mbyte::reovim_utf_head_off(
            base,
            p,
            crate::storage::change::retired::reovim_storage_change_host
                .mbyte()
                .cast(),
        )
    }
}
unsafe fn character() -> i32 {
    unsafe { crate::utf8::reovim_utf_ptr2char(cursor_text()) }
}
unsafe fn append(n: i32, p: *mut u8, len: i32) -> i32 {
    unsafe {
        memline::reovim_ml_append_current(
            n,
            p,
            len,
            0,
            (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                .cast::<crate::storage::memline::Host>(),
        )
    }
}
unsafe fn replace(n: i32, p: *mut u8) {
    unsafe {
        memline::reovim_ml_replace_current(
            n,
            p,
            false,
            (&raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST)
                .cast::<crate::storage::memline::Host>(),
        );
    }
}
unsafe fn save(_h: &PutHost, a: i32, b: i32) -> bool {
    unsafe {
        undo::reovim_undo_save_current(
            a,
            b,
            crate::storage::change::retired::reovim_storage_change_host.undo(),
        ) != 0
    }
}
unsafe fn save_cursor(_h: &PutHost) -> bool {
    unsafe {
        undo::reovim_undo_save_cursor(
            crate::storage::change::retired::reovim_storage_change_host.undo(),
        ) != 0
    }
}
unsafe fn visual_position(_h: &PutHost, first: *mut i32, middle: *mut i32, last: *mut i32) {
    unsafe {
        crate::cursor::plines::retired::entry_getvcol(window(), cursor(), first, middle, last)
    }
}
unsafe fn next(info: crate::render::StrCharInfo) -> crate::render::StrCharInfo {
    unsafe {
        let p = info.ptr.add(info.chr.len as usize);
        if *p < 128 {
            crate::render::char_info(p)
        } else {
            crate::render::reovim_utfc_next_direct(
                info,
                crate::grapheme::utf8proc_grapheme_break_stateful,
                crate::value::mbyte::MbyteHost::arabic_shaping(),
            )
        }
    }
}
unsafe fn splice_columns(_h: &PutHost, line: i32, col: i32, old: i32, new: i32) {
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols(
            buffer(),
            line,
            col,
            old,
            new,
            1,
        )
    }
}
unsafe fn changed_lines(_h: &PutHost, first: i32, col: i32, last: i32, extra: i32) {
    unsafe {
        change::views::reovim_change_lines(
            buffer(),
            first,
            col,
            last,
            extra,
            true,
            crate::storage::change::retired::reovim_storage_change_host.views(),
        )
    }
}
unsafe fn visual_boundary(offset: usize) -> Position {
    unsafe { *buffer().cast::<u8>().add(offset).cast() }
}

/// # Safety
/// Native put arguments, register ownership and current state follow the original
/// register contract. Undo may reenter before source register storage is borrowed.
pub unsafe extern "C" fn reovim_do_put(
    name: i32,
    mut reg: *mut YankRegister,
    mut direction: i32,
    mut count: i32,
    flags: i32,
    host: *const PutHost,
) {
    unsafe {
        let h = &*host;
        let r = register();
        let b = &*super::reg_hf::buffers();
        let changes = &crate::storage::change::retired::reovim_storage_change_host;
        let insert = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let original_start = *start();
        let original_end = *end();
        let ve = virtual_flags(window());
        if crate::input::complete::tail::reovim_ins_compl_preinsert_effect(
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        ) {
            crate::input::complete::reovim_ins_compl_delete(
                false,
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            );
        }
        *start() = *cursor();
        *end() = *cursor();
        if name == 46 && reg.is_null() {
            let command = if *crate::input::buffer::buffer_hf::visual_active()
                && *crate::input::state::state_hf::visual_mode() != 86
            {
                99
            } else if flags & 8 != 0 {
                105
            } else if direction == 1 {
                97
            } else {
                105
            };
            if flags & 8 != 0 {
                reovim_do_put(95, ptr::null_mut(), direction, 1, 8, h);
                buffer::reovim_stuffcharReadbuff(command, b);
                while count > 0 {
                    edit::text::reovim_stuff_inserted(0, 1, i32::from(count != 1), insert);
                    if count != 1 {
                        buffer::reovim_stuffReadbuff(c"\n ".as_ptr().cast(), b);
                        buffer::reovim_stuffcharReadbuff(21, b);
                    }
                    count -= 1;
                }
            } else {
                edit::text::reovim_stuff_inserted(command, count, 0, insert);
            }
            if flags & 2 != 0 {
                if flags & 8 != 0 {
                    buffer::reovim_stuffReadbuff(c"j0".as_ptr().cast(), b);
                } else {
                    let p = cursor_text();
                    let past = *p == 0;
                    let at_end = !past && *p.add(cluster(h, p) as usize) == 0;
                    let eof = lines() == (*cursor()).line && past;
                    if ve == 4 || ve == 8 || !(at_end || eof) {
                        buffer::reovim_stuffcharReadbuff(108, b);
                    }
                }
            } else if flags & 8 != 0 {
                buffer::reovim_stuffReadbuff(c"g'[".as_ptr().cast(), b);
            }
            if command == 97 {
                save(h, (*cursor()).line, (*cursor()).line + 1);
            }
            return;
        }
        let mut special = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        let mut allocated = false;
        if reg.is_null()
            && super::reovim_get_spec_reg(name, &mut special.data, &mut allocated, true, r)
            && special.data.is_null()
        {
            return;
        }
        if !is_terminal() && !save(h, (*cursor()).line, (*cursor()).line + 1) {
            return;
        }
        let mut motion;
        let size;
        let width;
        let array: *mut ApiString;
        if !special.data.is_null() {
            special.size = CStr::from_ptr(special.data.cast()).to_bytes().len();
            motion = 0;
            width = 0;
            if name == 61 {
                let mut n = 1;
                let mut p = special.data;
                while *p != 0 {
                    if *p == 10 {
                        if *p.add(1) == 0 {
                            motion = 1;
                            break;
                        }
                        n += 1;
                    }
                    p = p.add(1);
                }
                size = n;
                array = allocate(n * core::mem::size_of::<ApiString>()).cast();
                let mut p = special.data;
                let mut index = 0;
                loop {
                    let mut tail = p;
                    while *tail != 0 && *tail != 10 {
                        tail = tail.add(1);
                    }
                    *array.add(index) = ApiString {
                        data: p,
                        size: tail.offset_from(p) as usize,
                    };
                    index += 1;
                    if *tail == 0 {
                        break;
                    }
                    *tail = 0;
                    p = tail.add(1);
                    if *p == 0 {
                        break;
                    }
                }
            } else {
                size = 1;
                array = ptr::addr_of_mut!(special);
            }
        } else {
            if reg.is_null() {
                reg = super::reovim_get_yank_register(name, 0, r);
            }
            motion = (*reg).motion;
            width = (*reg).width;
            size = (*reg).count;
            array = (*reg).lines;
        }
        let mut total = 0usize;
        let mut added = 0;
        let mut split = 0;
        let mut vcol = 0;
        'body: {
            if is_terminal() {
                terminal_paste(count, array, size);
                break 'body;
            }
            if motion == 1 {
                if flags & 16 != 0 {
                    if !save_cursor(h) {
                        break 'body;
                    }
                    let current = current_text();
                    let original = current.add((*cursor()).col as usize);
                    let mut p = original;
                    let remaining = length((*cursor()).line) - (*cursor()).col;
                    if direction == 1 && *p != 0 {
                        p = p.add(cluster(h, p) as usize);
                    }
                    split = p.offset_from(current) as i32;
                    let text =
                        duplicate(p, (remaining - (p.offset_from(original) as i32)) as usize);
                    append((*cursor()).line, text, 0);
                    free(text);
                    let text = duplicate(current_text(), split as usize);
                    replace((*cursor()).line, text);
                    added += 1;
                    direction = 1;
                    crate::storage::updates::reovim_update_changes(
                        buffer(),
                        (*cursor()).line,
                        1,
                        1,
                        (*changes.views()).updates().cast(),
                    );
                }
                if flags & 32 != 0 {
                    *cursor() = visual_boundary(crate::input::register::retired::BUF_VISUAL_END);
                    direction = 1;
                }
                *start() = *cursor();
                *end() = *cursor();
            }
            if flags & 8 != 0 {
                motion = 1;
            }
            if size == 0 || array.is_null() {
                empty_register(name);
                break 'body;
            }
            if motion == 2 {
                let bottom = ((*cursor()).line + size as i32 + 1).min(lines() + 1);
                if !save(h, (*cursor()).line - 1, bottom) {
                    break 'body;
                }
            } else if motion == 1 {
                let mut number = (*cursor()).line;
                if direction == -1 {
                    fold(window(), number, &mut number, ptr::null_mut());
                } else {
                    fold(window(), number, ptr::null_mut(), &mut number);
                }
                if direction == 1 {
                    number += 1;
                }
                if !if crate::storage::buffer::reovim_buffer_empty(
                    buffer(),
                    changes.buffer().cast(),
                ) {
                    save(h, 0, 2)
                } else {
                    save(h, number - 1, number)
                } {
                    break 'body;
                }
                (*cursor()).line = if direction == 1 { number - 1 } else { number };
                *start() = *cursor();
            } else if !save_cursor(h) {
                break 'body;
            }
            if ve == 4 && motion == 0 {
                if character() == 9 {
                    let virtual_col = crate::cursor::retired::entry_getviscol();
                    let ts = *buffer()
                        .cast::<u8>()
                        .add(crate::value::indent::retired::B_P_TS)
                        .cast::<i64>();
                    let vts = *buffer()
                        .cast::<u8>()
                        .add(crate::value::indent::retired::B_P_VTS_ARRAY)
                        .cast::<*mut i32>();
                    if if direction == 1 {
                        crate::render::reovim_tabstop_padding(virtual_col, ts, vts) != 1
                    } else {
                        (*cursor()).extra > 0
                    } {
                        crate::cursor::retired::entry_coladvance_force(virtual_col);
                    } else {
                        (*cursor()).extra = 0;
                    }
                } else if (*cursor()).extra > 0 || character() == 0 {
                    crate::cursor::retired::entry_coladvance_force(
                        crate::cursor::retired::entry_getviscol() + i32::from(direction == 1),
                    );
                }
            }
            let mut number = (*cursor()).line;
            let first_line = number;
            let mut col = (*cursor()).col;
            if motion == 2 {
                let mut increment = 0;
                let mut text_col = 0;
                let ch = character();
                let mut end_col = 0;
                if direction == 1 && ch != 0 {
                    if ve == 4 {
                        visual_position(h, &mut col, ptr::null_mut(), &mut end_col);
                    } else {
                        visual_position(h, ptr::null_mut(), ptr::null_mut(), &mut col);
                    }
                    (*cursor()).col += cluster(h, cursor_text());
                    col += 1;
                } else {
                    visual_position(h, &mut col, ptr::null_mut(), &mut end_col);
                }
                col += (*cursor()).extra;
                if ve == 4 && ((*cursor()).extra > 0 || end_col == (*cursor()).col) {
                    if direction == 1 && ch == 0 {
                        col += 1;
                    }
                    if direction != 1 && ch != 0 && (*cursor()).extra > 0 {
                        (*cursor()).col += 1;
                    }
                    if ch == 9 {
                        if direction == -1 && (*cursor()).col != 0 {
                            (*cursor()).col -= 1;
                        }
                        if direction == 1 && col - 1 == end_col {
                            (*cursor()).col += 1;
                        }
                    }
                }
                (*cursor()).extra = 0;
                for index in 0..size {
                    let mut appended = 0;
                    if (*cursor()).line > lines() {
                        if append(lines(), c"".as_ptr().cast_mut().cast(), 1) == 0 {
                            break;
                        }
                        added += 1;
                        appended = 1;
                    }
                    let old = current_text();
                    let old_length = length((*cursor()).line);
                    // Native init_size initializes every field read by char_size, including
                    // the iterator when inline text is present. Never form a Rust value.
                    let mut context =
                        core::mem::MaybeUninit::<edit::text::CharacterSizeContext>::uninit();
                    let raw = context.as_mut_ptr().cast();
                    let sizes = &crate::cursor::retired::reovim_cursor_host;
                    let mut info = crate::render::char_info(old);
                    let mut virtual_col = 0;
                    if col > 0 && *info.ptr != 0 {
                        let typ = sizes.init_size(raw, window(), (*cursor()).line, old);
                        while virtual_col < col && *info.ptr != 0 {
                            // Fast non-tab ASCII width is the live chartab value; regular
                            // decoration/wrap, tabs and Unicode stay with the Native service.
                            increment = if typ && *info.ptr < 128 && *info.ptr != 9 {
                                i32::from(*(*((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>())).chartab().add(*info.ptr as usize) & 7)
                            } else {
                                sizes
                                    .char_size(typ, virtual_col, info.ptr, info.chr.value, raw)
                                    .width
                            };
                            virtual_col += increment;
                            info = next(info);
                        }
                    }
                    let p = info.ptr;
                    text_col = p.offset_from(old) as i32;
                    let short = virtual_col < col || (virtual_col == col && *p == 0);
                    let mut before = 0;
                    let mut after = 0;
                    let mut deleted = 0;
                    if virtual_col < col {
                        before = col - virtual_col;
                    } else if virtual_col > col {
                        after = virtual_col - col;
                        before = increment - after;
                        text_col -= 1;
                        deleted = 1;
                        text_col -= head(h, old, old.add(text_col as usize));
                        if *old.add(text_col as usize) != 9 {
                            deleted = 0;
                            after = 0;
                        }
                    }
                    let bytes = *array.add(index);
                    let yank_length = bytes.size as i32;
                    let mut padding = 0;
                    if flags & 64 == 0 {
                        padding = width + 1;
                        let mut info = crate::render::char_info(bytes.data);
                        if *info.ptr != 0 {
                            let typ = sizes.init_size(raw, window(), 0, bytes.data);
                            while *info.ptr != 0 {
                                padding -= if typ && *info.ptr < 128 && *info.ptr != 9 {
                                    i32::from(*(*((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>())).chartab().add(*info.ptr as usize) & 7)
                                } else {
                                    sizes.char_size(typ, 0, info.ptr, info.chr.value, raw).width
                                };
                                info = next(info);
                            }
                        }
                        padding = padding.max(0);
                    }
                    if yank_length + padding != 0
                        && count > (i32::MAX - (before + after)) / (yank_length + padding)
                    {
                        too_long();
                        break;
                    }
                    total = count as usize * (yank_length + padding) as usize
                        + before as usize
                        + after as usize;
                    let new = allocate(total + old_length as usize + 1);
                    ptr::copy(old, new, text_col as usize);
                    let mut out = new.add(text_col as usize);
                    ptr::write_bytes(out, 32, before as usize);
                    out = out.add(before as usize);
                    for repeat in 0..count {
                        ptr::copy(bytes.data, out, yank_length as usize);
                        out = out.add(yank_length as usize);
                        if (repeat < count - 1 || !short) && padding > 0 {
                            ptr::write_bytes(out, 32, padding as usize);
                            out = out.add(padding as usize);
                        } else {
                            total -= padding as usize;
                        }
                    }
                    ptr::write_bytes(out, 32, after as usize);
                    out = out.add(after as usize);
                    let rest = old_length - text_col - deleted + 1;
                    debug_assert!(rest >= 0);
                    ptr::copy(old.add((text_col + deleted) as usize), out, rest as usize);
                    replace((*cursor()).line, new);
                    splice_columns(
                        h,
                        (*cursor()).line - 1,
                        text_col,
                        deleted,
                        total as i32 + appended,
                    );
                    (*cursor()).line += 1;
                    if index == 0 {
                        (*cursor()).col += before;
                    }
                }
                changed_lines(
                    h,
                    first_line,
                    0,
                    (*start()).line + size as i32 - added,
                    added,
                );
                *start() = *cursor();
                (*start()).line = first_line;
                (*end()).line = (*cursor()).line - 1;
                (*end()).col = (text_col + total as i32 - 1).max(0);
                (*end()).extra = 0;
                if flags & 2 != 0 {
                    *cursor() = *end();
                    (*cursor()).col += 1;
                    (*cursor()).col = (*cursor()).col.min(length((*cursor()).line));
                } else {
                    (*cursor()).line = first_line;
                }
            } else {
                let yank_length = (*array).size as i32;
                if motion == 0 {
                    if direction == 1 && character() != 0 {
                        let bytes = cluster(h, cursor_text());
                        col += bytes;
                        if yank_length != 0 {
                            (*cursor()).col += bytes;
                            (*end()).col += bytes;
                        }
                    }
                    *start() = *cursor();
                } else if direction == -1 {
                    number -= 1;
                }
                let new_cursor = *cursor();
                if motion == 0 && size == 1 {
                    let starting = number;
                    let mut last = 0;
                    let mut head_offset = 0;
                    if *crate::input::buffer::buffer_hf::visual_active() {
                        last = visual_boundary(crate::input::register::retired::BUF_VISUAL_END)
                            .line
                            .max(
                                visual_boundary(crate::input::register::retired::BUF_VISUAL_START)
                                    .line,
                            );
                        if last > starting {
                            let mut pos = Position {
                                line: number,
                                col,
                                extra: 0,
                            };
                            crate::cursor::plines::retired::entry_getvcol(
                                window(),
                                &mut pos,
                                ptr::null_mut(),
                                &mut vcol,
                                ptr::null_mut(),
                            );
                        }
                    }
                    if count == 0 || yank_length == 0 {
                    } else if count > i32::MAX / yank_length {
                        too_long();
                    } else {
                        total = count as usize * yank_length as usize;
                        loop {
                            let old = line(number);
                            let old_length = length(number);
                            if number > starting {
                                let mut pos = Position {
                                    line: number,
                                    col: 0,
                                    extra: 0,
                                };
                                col = if virtual_position(window(), &mut pos, vcol) != 0 {
                                    pos.col
                                } else {
                                    i32::MAX
                                };
                            }
                            if *crate::input::buffer::buffer_hf::visual_active() && col > old_length
                            {
                                number += 1;
                                if number <= last {
                                    continue;
                                }
                                break;
                            }
                            let new = allocate(total + old_length as usize + 1);
                            ptr::copy(old, new, col as usize);
                            let mut out = new.add(col as usize);
                            for _ in 0..count {
                                ptr::copy((*array).data, out, yank_length as usize);
                                out = out.add(yank_length as usize);
                            }
                            ptr::copy(old.add(col as usize), out, (old_length - col + 1) as usize);
                            replace(number, new);
                            head_offset = head(h, new, out.sub(1));
                            if number == (*cursor()).line {
                                before_cursor(window());
                                invalidate_bottom(window());
                                (*cursor()).col += total as i32 - 1;
                            }
                            change::views::reovim_change_bytes(number, col, changes.views());
                            splice_columns(h, number - 1, col, 0, total as i32);
                            if *crate::input::buffer::buffer_hf::visual_active() {
                                number += 1;
                            }
                            if !*crate::input::buffer::buffer_hf::visual_active() || number > last {
                                break;
                            }
                        }
                    }
                    *end() = *cursor();
                    (*end()).col -= head_offset;
                    if total != 0 && (*super::reg_hf::restart_edit() != 0 || flags & 2 != 0) {
                        (*cursor()).col += 1;
                    } else {
                        (*cursor()).col -= head_offset;
                    }
                } else {
                    let mut new_line = new_cursor.line;
                    let mut original_indent = 0;
                    let mut indent_diff = 0;
                    let mut first_indent = true;
                    let mut length_diff = 0;
                    if flags & 1 != 0 {
                        original_indent = get_indent();
                    }
                    'copies: for repeat in 1..=count {
                        let mut index = 0;
                        if motion == 0 {
                            number = new_cursor.line;
                            let p = line(number).add(col as usize);
                            let remaining = length(number) - col;
                            total = (*array.add(size - 1)).size;
                            let new = allocate(remaining as usize + total + 1);
                            let suffix = CStr::from_ptr(p.cast()).to_bytes_with_nul();
                            let last = CStr::from_ptr((*array.add(size - 1)).data.cast())
                                .to_bytes_with_nul();
                            ptr::copy(last.as_ptr(), new, last.len());
                            ptr::copy(suffix.as_ptr(), new.add(total), suffix.len());
                            append(number, new, 0);
                            new_line += 1;
                            free(new);
                            let old = line(number);
                            let new = allocate(col as usize + yank_length as usize + 1);
                            ptr::copy(old, new, col as usize);
                            ptr::copy(
                                (*array).data,
                                new.add(col as usize),
                                yank_length as usize + 1,
                            );
                            replace(number, new);
                            (*cursor()).line = number;
                            index = 1;
                        }
                        if flags & 1 == 0 && index < size {
                            let end_idx = if motion != 0 { size } else { size - 1 };
                            if end_idx > index {
                                let mut bulk: Vec<(*mut u8, i32)> =
                                    Vec::with_capacity(end_idx - index);
                                for j in index..end_idx {
                                    let entry = *array.add(j);
                                    bulk.push((entry.data, (entry.size + 1) as i32));
                                }
                                let inserted = memline::reovim_ml_append_bulk_ptrs(
                                    buffer(),
                                    number,
                                    &bulk,
                                    0,
                                    crate::host_tables::memline(),
                                );
                                new_line += inserted as i32;
                                number += inserted as i32;
                                added += inserted as i32;
                                index += inserted;
                                if inserted < bulk.len() {
                                    break 'copies;
                                }
                            }
                            if motion == 0 && index == size - 1 {
                                number += 1;
                                added += 1;
                                index += 1;
                            }
                        }
                        while index < size {
                            if motion != 0 || index < size - 1 {
                                let entry = *array.add(index);
                                if append(number, entry.data, (entry.size + 1) as i32) == 0 {
                                    break 'copies;
                                }
                                new_line += 1;
                            }
                            number += 1;
                            added += 1;
                            if flags & 1 != 0 {
                                let old_pos = *cursor();
                                (*cursor()).line = number;
                                let text = line(number);
                                if repeat == count && index == size - 1 {
                                    length_diff = length(number);
                                }
                                let indent = if (*text == b'#' && preprocessor_left()) || *text == 0
                                {
                                    0
                                } else if first_indent {
                                    indent_diff = original_indent - get_indent();
                                    first_indent = false;
                                    original_indent
                                } else {
                                    (get_indent() + indent_diff).max(0)
                                };
                                indent::reovim_set_indent(indent, 8, (&raw const crate::value::indent::retired::reovim_indent_edit_host).cast::<crate::value::indent::IndentEditHost>());
                                *cursor() = old_pos;
                                if repeat == count && index == size - 1 {
                                    length_diff -= length(number);
                                }
                            }
                            index += 1;
                        }
                        let mut bytes = 0isize;
                        let mut last_size = 0;
                        if motion == 0 || (motion == 1 && flags & 16 != 0) {
                            for index in 0..size - 1 {
                                bytes += (*array.add(index)).size as isize + 1;
                            }
                            last_size = (*array.add(size - 1)).size as i32;
                            bytes += last_size as isize;
                        }
                        if motion == 0 {
                            splice(
                                buffer(),
                                new_cursor.line - 1,
                                col,
                                0,
                                0,
                                0,
                                size as i32 - 1,
                                last_size,
                                bytes,
                                1,
                            );
                        } else if motion == 1 && flags & 16 != 0 {
                            splice(
                                buffer(),
                                new_cursor.line - 1,
                                split,
                                0,
                                0,
                                0,
                                size as i32 + 1,
                                0,
                                bytes + 2,
                                1,
                            );
                        }
                        if repeat == 1 {
                            new_line = number;
                        }
                    }
                    if motion == 1 {
                        (*start()).col = 0;
                        if direction == 1 {
                            (*start()).line += 1;
                        }
                    }
                    let mode = if motion == 1 && flags & 16 == 0 { 1 } else { 0 };
                    crate::value::marks::reovim_mark_adjust_buf(
                        buffer(),
                        (*start()).line + i32::from(motion == 0),
                        i32::MAX,
                        added,
                        0,
                        true,
                        0,
                        mode,
                        (&raw const crate::value::marks::retired::reovim_mark_host)
                            .cast::<crate::value::marks::MarkHost>(),
                    );
                    if motion == 0 {
                        changed_lines(h, (*cursor()).line, col, (*cursor()).line + 1, added);
                    } else {
                        changed_lines(h, (*start()).line, 0, (*start()).line, added);
                    }
                    (*end()).line = new_line;
                    col = ((*array.add(size - 1)).size as i32 - length_diff).max(0);
                    (*end()).col = if col > 1 {
                        let mut value = col - 1;
                        if (*array.add(size - 1)).size > 0 {
                            value -= head(
                                h,
                                (*array.add(size - 1)).data,
                                (*array.add(size - 1))
                                    .data
                                    .add((*array.add(size - 1)).size - 1),
                            );
                        }
                        value
                    } else {
                        0
                    };
                    let motion_host =
                        (&raw const crate::input::edit::retired::reovim_insert_motion_host);
                    if flags & 4 != 0 {
                        (*cursor()).line = number;
                        edit::motion::reovim_beginline(5, motion_host);
                    } else if flags & 2 != 0 {
                        if motion == 1 {
                            (*cursor()).line = if number >= lines() {
                                lines()
                            } else {
                                number + 1
                            };
                            (*cursor()).col = 0;
                        } else {
                            (*cursor()).line = new_line;
                            (*cursor()).col = col;
                            *end() = *cursor();
                            if col > 1 {
                                (*end()).col = col - 1;
                            }
                        }
                    } else if motion == 1 {
                        (*cursor()).col = 0;
                        if direction == 1 {
                            (*cursor()).line += 1;
                        }
                        edit::motion::reovim_beginline(5, motion_host);
                    } else {
                        *cursor() = new_cursor;
                    }
                }
            }
            more_lines(added);
            *window()
                .cast::<u8>()
                .add(crate::cursor::WIN_SET_CURSWANT)
                .cast::<bool>() = true;
            let len = length((*cursor()).line);
            if (*cursor()).col > len {
                if ve == 4 {
                    (*cursor()).extra = (*cursor()).col - len;
                }
                (*cursor()).col = len;
            }
        }
        if *(&raw const crate::startup::globals_retired::cmdmod).cast::<i32>() & 0x800 != 0 {
            *start() = original_start;
            *end() = original_end;
        }
        if allocated {
            free(special.data);
        }
        if name == 61 {
            free(array.cast());
        }
        if !is_terminal() {
            *crate::input::buffer::buffer_hf::visual_active() = false;
        }
        adjust_eol();
    }
}

pub(crate) unsafe fn virtual_position(a0: *mut c_void, a1: *mut Position, a2: i32) -> i32 {
    unsafe {
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        crate::cursor::reovim_getvpos(
            a0,
            a1,
            a2,
            scratch.as_mut_ptr().cast(),
            crate::cursor::hosts::cursor(),
        )
    }
}
#[inline]
pub(crate) unsafe fn before_cursor(a0: *mut c_void) {
    unsafe {
        let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        crate::cursor::viewport::reovim_changed_cline_bef_curs(a0, v)
    }
}
#[inline]
pub(crate) unsafe fn invalidate_bottom(a0: *mut c_void) {
    unsafe {
        let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        crate::cursor::viewport::reovim_invalidate_botline_win(a0, v)
    }
}
