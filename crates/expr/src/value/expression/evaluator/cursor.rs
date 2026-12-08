//! Position builtin state handling uses Rust position conversion directly.
use super::*;
use crate::value::window::{BUF_NUMBER, WIN_DIFF};

/// `offsetof(win_T, w_cursor)`.
const WIN_CURSOR_OFFSET: usize = 136;
/// `offsetof(win_T, w_curswant)`.
const WIN_CURSWANT_OFFSET: usize = 148;
/// `offsetof(win_T, w_set_curswant)`.
const WIN_SET_CURSWANT_OFFSET: usize = 152;
/// `offsetof(win_T, w_virtcol)`.
const WIN_VIRTCOL_OFFSET: usize = 596;
/// `offsetof(win_T, w_valid)`.
const WIN_VALID_OFFSET: usize = 540;
/// `offsetof(tabpage_T, tp_firstwin)`.
const TAB_FIRSTWIN_OFFSET: usize = 40;
/// `offsetof(win_T, w_next)`.
const WIN_NEXT_OFFSET: usize = 112;
/// `VALID_VIRTCOL` bit of `win_T.w_valid` (formerly `CursorHost::virtual_valid`).
const VALID_VIRTCOL: i32 = 4;
/// `offsetof(buf_T, b_visual_mode_eval)` (formerly `CursorHost::visual_mode`).
const BUFFER_VISUAL_MODE_EVAL: usize = 1456;

#[inline]
unsafe fn win_field<T>(window: *mut u8, offset: usize) -> *mut T {
    // SAFETY: Caller guarantees `window` is a live `win_T*` and `offset` matches the field layout.
    unsafe { window.add(offset).cast() }
}

#[inline(always)]
fn position() -> *const position::PositionHost {
    &raw const funcs_retired::native::reovim_position_host
}
#[inline(always)]
fn current() -> *const *mut u8 {
    funcs_retired::native::curwin.get().cast_const().cast()
}
#[inline(always)]
fn current_buffer() -> *const *mut c_void {
    funcs_retired::native::curbuf.get().cast_const().cast()
}
#[inline(always)]
fn split_keep() -> *const *const u8 {
    funcs_retired::native::p_spk.get().cast_const().cast()
}
#[inline(always)]
fn current_tab() -> *const *mut c_void {
    funcs_retired::native::curtab.get().cast_const().cast()
}
#[inline(always)]
fn first_window() -> *const *mut u8 {
    funcs_retired::native::firstwin.get().cast_const().cast()
}

pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant as update_wanted;

#[inline]
pub(crate) fn find_tab(a0: i32) -> *mut u8 {
    crate::value::window::reovim_find_tabpage(a0).cast()
}

/// Parsed target for `setpos()` / `setcharpos()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PositionTarget {
    Cursor,
    Mark(u8),
}

/// Pure Safe Rust parser for `setpos()` / `setcharpos()` target names (`"."` or `"'X"`).
#[inline]
pub(crate) fn parse_position_target(name: &[u8]) -> Option<PositionTarget> {
    match name {
        b"." => Some(PositionTarget::Cursor),
        [b'\'', mark] => Some(PositionTarget::Mark(*mark)),
        _ => None,
    }
}

/// Pure Safe Rust parser for `settagstack()` action strings (`"r"`, `"a"`, `"t"`).
#[inline]
pub(crate) fn parse_tagstack_action(action: &[u8]) -> Option<u8> {
    match action {
        [b @ (b'r' | b'a' | b't')] => Some(*b),
        _ => None,
    }
}

/// Pure Safe Rust blank-line predicate (`' '` and `'\t'` only).
#[inline]
pub(crate) fn is_blank_bytes(line: &[u8]) -> bool {
    line.iter().all(|&b| matches!(b, b' ' | b'\t'))
}

/// Pure Safe Rust conversion from 0-based column (or `i32::MAX` sentinel) to 1-based Vimscript column.
#[inline]
pub(crate) const fn format_one_based_col(col: i32) -> i64 {
    if col == i32::MAX {
        i32::MAX as i64
    } else {
        (col + 1) as i64
    }
}

/// Pure Safe Rust conversion from 1-based Vimscript column (or `i32::MAX` sentinel) to clamped 0-based column.
#[inline]
pub(crate) const fn clamp_one_based_col(col: i32) -> i32 {
    if col == i32::MAX {
        i32::MAX
    } else if col <= 1 {
        0
    } else {
        col - 1
    }
}

/// Pure Safe Rust bounds check for `line2byte(line)` against buffer line count.
#[inline]
pub(crate) const fn is_valid_line_for_byte(line: i32, line_count: i32) -> bool {
    line >= 1 && line <= line_count + 1
}

fn getpos_both(arg0: &mut Value, ret: &mut Value, current_only: bool, charcol: bool) {
    // SAFETY: `arg0` and `ret` are valid Values; `current()` window is live on the main thread.
    unsafe {
        let mut fp = ptr::null_mut();
        let mut pos;
        let mut window = *current();
        let mut number = -1;
        if current_only {
            if arg0.kind != UNKNOWN {
                window = funcs_retired::native::find_win_by_nr_or_id(arg0);
                if !window.is_null() {
                    fp = win_field::<Position>(window, WIN_CURSOR_OFFSET);
                }
            } else {
                fp = win_field::<Position>(*current(), WIN_CURSOR_OFFSET);
            }
            if !fp.is_null() && charcol {
                pos = *fp;
                let buffer = *window.add(position::OFFSETS[0]).cast::<*mut c_void>();
                pos.column =
                    parser::reovim_buf_byteidx_to_charidx(buffer, (*fp).line, (*fp).column);
                fp = &mut pos;
            }
        } else {
            fp = position::reovim_var2fpos(arg0, true, &mut number, charcol, *current());
        }
        let list = crate::value::reovim_tv_list_alloc_ret(ret, 4 + isize::from(current_only));
        crate::value::reovim_tv_list_append_number(
            list,
            if number != -1 { i64::from(number) } else { 0 },
        );
        crate::value::reovim_tv_list_append_number(
            list,
            if fp.is_null() {
                0
            } else {
                i64::from((*fp).line)
            },
        );
        crate::value::reovim_tv_list_append_number(
            list,
            if fp.is_null() {
                0
            } else {
                format_one_based_col((*fp).column)
            },
        );
        crate::value::reovim_tv_list_append_number(
            list,
            if fp.is_null() {
                0
            } else {
                i64::from((*fp).added)
            },
        );
        if current_only {
            let cw = *current();
            let saved_set = *win_field::<bool>(cw, WIN_SET_CURSWANT_OFFSET);
            let saved_wanted = *win_field::<i32>(cw, WIN_CURSWANT_OFFSET);
            let saved_virtual = *win_field::<i32>(cw, WIN_VIRTCOL_OFFSET);
            if window == *current() {
                update_wanted();
            }
            crate::value::reovim_tv_list_append_number(
                list,
                if window.is_null() {
                    0
                } else {
                    format_one_based_col(*win_field::<i32>(window, WIN_CURSWANT_OFFSET))
                },
            );
            if window == *current() && saved_set {
                let cw = *current();
                *win_field::<bool>(cw, WIN_SET_CURSWANT_OFFSET) = saved_set;
                *win_field::<i32>(cw, WIN_CURSWANT_OFFSET) = saved_wanted;
                *win_field::<i32>(cw, WIN_VIRTCOL_OFFSET) = saved_virtual;
                *win_field::<i32>(cw, WIN_VALID_OFFSET) &= !VALID_VIRTCOL;
            }
        }
    }
}

fn set_position(args: &mut [Value; 2], ret: &mut Value, charpos: bool) {
    // SAFETY: `args` and `ret` are valid Values; `current()` window is live on the main thread.
    unsafe {
        let mut wanted = -1;
        ret.data.number = -1;
        let mut buf = [0u8; 65];
        let name = crate::value::reovim_tv_get_string_buf_chk(&args[0], buf.as_mut_ptr());
        if name.is_null() {
            return;
        }
        let mut pos = Position::default();
        let mut number = 0;
        if reovim_list2fpos(&mut args[1], &mut pos, &mut number, &mut wanted, charpos) != 1 {
            return;
        }
        pos.column = clamp_one_based_col(pos.column);
        let name_bytes = core::ffi::CStr::from_ptr(name.cast()).to_bytes();
        match parse_position_target(name_bytes) {
            Some(PositionTarget::Cursor) => {
                let cw = *current();
                win_field::<Position>(cw, WIN_CURSOR_OFFSET).write(pos);
                if wanted >= 0 {
                    *win_field::<i32>(*current(), WIN_CURSWANT_OFFSET) = wanted - 1;
                    *win_field::<bool>(*current(), WIN_SET_CURSWANT_OFFSET) = false;
                }
                check_cursor((*current()).cast());
                ret.data.number = 0;
            }
            Some(PositionTarget::Mark(mark)) => {
                if cursor_funcs_retired::set_mark(i32::from(mark), &mut pos, number) == 1 {
                    ret.data.number = 0;
                }
            }
            None => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E474: Invalid argument".as_ptr().cast(),
                );
            }
        }
    }
}

pub(crate) unsafe fn reovim_f_getcharpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe { getpos_both(&mut *args, &mut *ret, false, true) }
}

pub(crate) unsafe fn reovim_f_getcurpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe { getpos_both(&mut *args, &mut *ret, true, false) }
}

pub(crate) unsafe fn reovim_f_getcursorcharpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe { getpos_both(&mut *args, &mut *ret, true, true) }
}

pub(crate) unsafe fn reovim_f_getpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe { getpos_both(&mut *args, &mut *ret, false, false) }
}

pub(crate) unsafe fn reovim_f_setcharpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 2-slot `args` array and mutable `ret` Value.
    unsafe { set_position(&mut *args.cast::<[Value; 2]>(), &mut *ret, true) }
}

pub(crate) unsafe fn reovim_f_setpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 2-slot `args` array and mutable `ret` Value.
    unsafe { set_position(&mut *args.cast::<[Value; 2]>(), &mut *ret, false) }
}

fn set_cursorpos(args: &mut [Value; 3], ret: &mut Value, charcol: bool) {
    // SAFETY: `args` and `ret` are valid Values; `current()` window and buffer are live.
    unsafe {
        let mut added = 0;
        let mut set_wanted = true;
        ret.data.number = -1;
        let mut line;
        let mut column;
        if args[0].kind == LIST {
            let mut pos = Position::default();
            let mut wanted = -1;
            if reovim_list2fpos(
                &mut args[0],
                &mut pos,
                ptr::null_mut(),
                &mut wanted,
                charcol,
            ) == 0
            {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E474: Invalid argument".as_ptr().cast(),
                );
                return;
            }
            line = pos.line;
            column = pos.column;
            added = pos.added;
            if wanted >= 0 {
                *win_field::<i32>(*current(), WIN_CURSWANT_OFFSET) = wanted - 1;
                set_wanted = false;
            }
        } else if matches!(args[0].kind, NUMBER | STRING) && matches!(args[1].kind, NUMBER | STRING)
        {
            line = crate::value::expression::reovim_tv_get_lnum(&args[0]);
            if line < 0 {
                let mut buf = [0u8; 65];
                let p = crate::value::reovim_tv_get_string_buf_chk(&args[0], buf.as_mut_ptr());
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    if p.is_null() {
                        crate::value::host::empty()
                    } else {
                        p
                    },
                );
            } else if line == 0 {
                line = (*win_field::<Position>(*current(), WIN_CURSOR_OFFSET)).line;
            }
            column = crate::value::reovim_tv_get_number_chk(&args[1], ptr::null_mut()) as i32;
            if charcol {
                column = parser::reovim_buf_charidx_to_byteidx(*current_buffer(), line, column) + 1;
            }
            if args[2].kind != UNKNOWN {
                added = crate::value::reovim_tv_get_number_chk(&args[2], ptr::null_mut()) as i32;
            }
        } else {
            (crate::value::typval_retired::reovim_value_message)(
                c"E474: Invalid argument".as_ptr().cast(),
            );
            return;
        }
        if line < 0 || column < 0 || added < 0 {
            return;
        }
        if line > 0 {
            (*win_field::<Position>(*current(), WIN_CURSOR_OFFSET)).line = line;
        }
        column = clamp_one_based_col(column);
        (*win_field::<Position>(*current(), WIN_CURSOR_OFFSET)).column = column;
        (*win_field::<Position>(*current(), WIN_CURSOR_OFFSET)).added = added;
        check_cursor((*current()).cast());
        funcs_retired::native::mb_adjust_cursor();
        *win_field::<bool>(*current(), WIN_SET_CURSWANT_OFFSET) = set_wanted;
        ret.data.number = 0;
    }
}

pub(crate) unsafe fn reovim_f_cursor(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 3-slot `args` array and mutable `ret` Value.
    unsafe { set_cursorpos(&mut *args.cast::<[Value; 3]>(), &mut *ret, false) }
}

pub(crate) unsafe fn reovim_f_setcursorcharpos(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 3-slot `args` array and mutable `ret` Value.
    unsafe { set_cursorpos(&mut *args.cast::<[Value; 3]>(), &mut *ret, true) }
}

fn get_col(args: &mut [Value; 2], ret: &mut Value, charcol: bool) {
    // SAFETY: `args` and `ret` are valid Values; `current()` window is live on the main thread.
    unsafe {
        if crate::value::expression::reovim_tv_check_for_string_or_list_arg(args.as_mut_ptr(), 0)
            == 0
            || (args[1].kind != UNKNOWN
                && crate::value::expression::reovim_tv_check_for_number_arg(args.as_mut_ptr(), 1)
                    == 0)
        {
            return;
        }
        let mut window = *current();
        if args[1].kind != UNKNOWN {
            let mut tab = ptr::null_mut();
            window = funcs_retired::native::win_id2wp_tp(
                crate::value::reovim_tv_get_number_chk(&args[1], ptr::null_mut()) as i32,
                &mut tab,
            );
            if window.is_null() || tab.is_null() {
                return;
            }
            check_cursor(window.cast());
        }
        let buffer = *window.add(position::OFFSETS[0]).cast::<*mut u8>();
        let mut col = 0;
        let mut number = *buffer.add(BUF_NUMBER).cast::<i32>();
        let fp = position::reovim_var2fpos(&args[0], false, &mut number, charcol, window);
        if !fp.is_null() && number == *buffer.add(BUF_NUMBER).cast::<i32>() {
            if (*fp).column == i32::MAX {
                if (*fp).line <= *buffer.add(position::OFFSETS[4]).cast::<i32>() {
                    col =
                        crate::storage::memline::native::ml_get_buf_len(buffer.cast(), (*fp).line)
                            + 1;
                } else {
                    col = i32::MAX;
                }
            } else {
                col = (*fp).column + 1;
                let cursor = win_field::<Position>(window, WIN_CURSOR_OFFSET);
                if funcs_retired::native::virtual_active(window.cast()) && fp == cursor {
                    let text =
                        crate::storage::memline::native::ml_get_buf(buffer.cast(), (*cursor).line)
                            .offset((*cursor).column as isize);
                    let virtcol = *win_field::<i32>(window, WIN_VIRTCOL_OFFSET);
                    if (*cursor).added
                        >= crate::upcalls_l5_cursor::reovim_upcall_l5c_win_chartabsize(
                            window.cast(),
                            text,
                            virtcol - (*cursor).added,
                        )
                        && *text != 0
                    {
                        let length = funcs_retired::native::utfc_ptr2len(text);
                        if *text.offset(length as isize) == 0 {
                            col += length;
                        }
                    }
                }
            }
        }
        ret.data.number = i64::from(col);
    }
}

/// # Safety
/// Native window layouts and builtin `args` array satisfy `index` bounds.
pub unsafe extern "C" fn reovim_get_optional_window(args: *mut Value, index: i32) -> *mut u8 {
    // SAFETY: Caller supplies valid builtin `args` array with at least `index + 1` elements.
    unsafe {
        let arg = args.offset(index as isize);
        if (*arg).kind == UNKNOWN {
            return *current();
        }
        let window = funcs_retired::native::find_win_by_nr_or_id(arg);
        if window.is_null() {
            (crate::value::typval_retired::reovim_value_message)(
                c"E957: Invalid window number".as_ptr().cast(),
            );
            return ptr::null_mut();
        }
        window
    }
}

pub(crate) unsafe fn reovim_f_line(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut number = 0;
        let mut fp = ptr::null_mut();
        if (*args.add(1)).kind != UNKNOWN {
            let id = crate::value::reovim_tv_get_number_chk(args.add(1), ptr::null_mut()) as i32;
            let mut tab = ptr::null_mut();
            let window = funcs_retired::native::win_id2wp_tp(id, &mut tab);
            if !window.is_null() && !tab.is_null() {
                if **split_keep() != b'c'
                    || (*window.add(WIN_DIFF).cast::<i32>() != 0
                        && *(*current()).add(WIN_DIFF).cast::<i32>() != 0)
                {
                    reovim_base::editor_globals::set_skip_update_topline(true);
                }
                check_cursor(window.cast());
                fp = position::reovim_var2fpos(args, true, &mut number, false, window);
                reovim_base::editor_globals::set_skip_update_topline(false);
            }
        } else {
            fp = position::reovim_var2fpos(args, true, &mut number, false, *current());
        }
        (*ret).data.number = if fp.is_null() {
            0
        } else {
            i64::from((*fp).line)
        };
    }
}

pub(crate) unsafe fn reovim_f_line2byte(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let line = crate::value::expression::reovim_tv_get_lnum(args);
        let buffer = (*current_buffer()).cast::<u8>();
        let line_count = *buffer.add(position::OFFSETS[4]).cast::<i32>();
        (*ret).data.number = if !is_valid_line_for_byte(line, line_count) {
            -1
        } else {
            i64::from(funcs_retired::native::ml_find_line_or_offset(
                buffer.cast(),
                line,
                ptr::null_mut(),
                false,
            ))
        };
        if (*ret).data.number >= 0 {
            (*ret).data.number += 1;
        }
    }
}

pub(crate) unsafe fn reovim_f_byte2line(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut offset =
            (crate::value::reovim_tv_get_number_chk(args, ptr::null_mut()) as i32).wrapping_sub(1);
        (*ret).data.number = if offset < 0 {
            -1
        } else {
            i64::from(funcs_retired::native::ml_find_line_or_offset(
                *current_buffer(),
                0,
                &mut offset,
                false,
            ))
        };
    }
}

pub(crate) unsafe fn reovim_f_charcol(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 2-slot `args` array and mutable `ret` Value.
    unsafe { get_col(&mut *args.cast::<[Value; 2]>(), &mut *ret, true) }
}

pub(crate) unsafe fn reovim_f_col(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid 2-slot `args` array and mutable `ret` Value.
    unsafe { get_col(&mut *args.cast::<[Value; 2]>(), &mut *ret, false) }
}

fn blank_line(line: i32) -> bool {
    // SAFETY: `line` is within the current buffer's line range and `ml_get_buf` returns a NUL-terminated C string.
    unsafe {
        let p = crate::storage::memline::native::ml_get_buf(*current_buffer(), line);
        is_blank_bytes(core::ffi::CStr::from_ptr(p.cast()).to_bytes())
    }
}

pub(crate) unsafe fn reovim_f_nextnonblank(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut line = crate::value::expression::reovim_tv_get_lnum(args);
        loop {
            let count = *(*current_buffer())
                .cast::<u8>()
                .add(position::OFFSETS[4])
                .cast::<i32>();
            if line < 0 || line > count {
                line = 0;
                break;
            }
            if !blank_line(line) {
                break;
            }
            line += 1;
        }
        (*ret).data.number = i64::from(line);
    }
}

pub(crate) unsafe fn reovim_f_prevnonblank(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut line = crate::value::expression::reovim_tv_get_lnum(args);
        let count = *(*current_buffer())
            .cast::<u8>()
            .add(position::OFFSETS[4])
            .cast::<i32>();
        if line < 1 || line > count {
            line = 0;
        } else {
            while line >= 1 && blank_line(line) {
                line -= 1;
            }
        }
        (*ret).data.number = i64::from(line);
    }
}

pub(crate) unsafe fn reovim_f_gettagstack(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut window = *current();
        crate::value::reovim_tv_dict_alloc_ret(ret);
        if (*args).kind != UNKNOWN {
            window = funcs_retired::native::find_win_by_nr_or_id(args);
            if window.is_null() {
                return;
            }
        }
        funcs_retired::native::get_tagstack(window.cast(), (*ret).data.dict.cast());
    }
}

pub(crate) unsafe fn reovim_f_settagstack(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut action = b'r';
        (*ret).data.number = -1;
        let window = funcs_retired::native::find_win_by_nr_or_id(args);
        if window.is_null() {
            return;
        }
        if crate::value::expression::reovim_tv_check_for_dict_arg(args, 1) == 0 {
            return;
        }
        let d = (*args.add(1)).data.dict;
        if d.is_null() {
            return;
        }
        if (*args.add(2)).kind != UNKNOWN {
            if crate::value::expression::reovim_tv_check_for_string_arg(args, 2) == 0 {
                return;
            }
            let mut buf = [0u8; 65];
            let text = crate::value::reovim_tv_get_string_buf_chk(args.add(2), buf.as_mut_ptr());
            if text.is_null() {
                return;
            }
            if let Some(parsed) =
                parse_tagstack_action(core::ffi::CStr::from_ptr(text.cast()).to_bytes())
            {
                action = parsed;
            } else {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E962: Invalid action: '%s'".as_ptr().cast(),
                    text,
                );
                return;
            }
        }
        if funcs_retired::native::set_tagstack(window.cast(), d.cast(), i32::from(action)) == 1 {
            (*ret).data.number = 0;
        }
    }
}

pub(crate) unsafe fn reovim_f_tabpagebuflist(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mut window = ptr::null_mut();
        if (*args).kind == UNKNOWN {
            window = *first_window();
        } else {
            let tab =
                find_tab(crate::value::reovim_tv_get_number_chk(args, ptr::null_mut()) as i32);
            if !tab.is_null() {
                window = if tab.cast::<c_void>() == *current_tab() {
                    *first_window()
                } else {
                    *tab.add(TAB_FIRSTWIN_OFFSET).cast::<*mut u8>()
                };
            }
        }
        if !window.is_null() {
            crate::value::reovim_tv_list_alloc_ret(ret, -3);
            while !window.is_null() {
                let buffer = *window.add(position::OFFSETS[0]).cast::<*mut u8>();
                crate::value::reovim_tv_list_append_number(
                    (*ret).data.list,
                    i64::from(*buffer.add(BUF_NUMBER).cast::<i32>()),
                );
                window = *window.add(WIN_NEXT_OFFSET).cast::<*mut u8>();
            }
        }
    }
}

pub(crate) unsafe fn reovim_f_visualmode(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        let mode = *(*current_buffer())
            .cast::<u8>()
            .add(BUFFER_VISUAL_MODE_EVAL)
            .cast::<i32>() as u8;
        let buf = [mode];
        let len = usize::from(mode != 0);
        (*ret).kind = STRING;
        (*ret).data.string = crate::allocation::reovim_xmemdupz(buf.as_ptr().cast(), len).cast();
        if crate::value::expression::reovim_non_zero_arg(args) {
            *(*current_buffer())
                .cast::<u8>()
                .add(BUFFER_VISUAL_MODE_EVAL)
                .cast::<i32>() = 0;
        }
    }
}

pub(crate) unsafe fn reovim_f_shiftwidth(args: *mut Value, ret: *mut Value) {
    // SAFETY: Builtin caller supplies valid `args` array and mutable `ret` Value.
    unsafe {
        (*ret).data.number = 0;
        if (*args).kind != UNKNOWN {
            let col = crate::value::reovim_tv_get_number_chk(args, ptr::null_mut()) as i32;
            if col < 0 {
                return;
            }
            (*ret).data.number = i64::from(funcs_retired::native::get_sw_value_col(
                *current_buffer(),
                col,
                false,
            ));
            return;
        }
        (*ret).data.number = i64::from(funcs_retired::native::get_sw_value(*current_buffer()));
    }
}

#[path = "cursor_funcs_retired.rs"]
pub mod cursor_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        PositionTarget, clamp_one_based_col, format_one_based_col, is_blank_bytes,
        is_valid_line_for_byte, parse_position_target, parse_tagstack_action,
    };

    #[test]
    fn position_target_parses_cursor_and_single_byte_marks() {
        assert_eq!(parse_position_target(b"."), Some(PositionTarget::Cursor));
        assert_eq!(
            parse_position_target(b"'a"),
            Some(PositionTarget::Mark(b'a'))
        );
        assert_eq!(
            parse_position_target(b"'<"),
            Some(PositionTarget::Mark(b'<'))
        );
        assert_eq!(parse_position_target(b""), None);
        assert_eq!(parse_position_target(b".."), None);
        assert_eq!(parse_position_target(b"'"), None);
        assert_eq!(parse_position_target(b"'ab"), None);
    }

    #[test]
    fn tagstack_action_and_blank_line_helpers() {
        assert_eq!(parse_tagstack_action(b"r"), Some(b'r'));
        assert_eq!(parse_tagstack_action(b"a"), Some(b'a'));
        assert_eq!(parse_tagstack_action(b"t"), Some(b't'));
        assert_eq!(parse_tagstack_action(b""), None);
        assert_eq!(parse_tagstack_action(b"x"), None);
        assert_eq!(parse_tagstack_action(b"ra"), None);

        assert!(is_blank_bytes(b""));
        assert!(is_blank_bytes(b" \t  \t"));
        assert!(!is_blank_bytes(b"  a"));
        assert!(!is_blank_bytes(b"\n"));
    }

    #[test]
    fn one_based_column_and_line_bounds_helpers() {
        assert_eq!(format_one_based_col(0), 1);
        assert_eq!(format_one_based_col(41), 42);
        assert_eq!(format_one_based_col(i32::MAX), i64::from(i32::MAX));

        assert_eq!(clamp_one_based_col(i32::MAX), i32::MAX);
        assert_eq!(clamp_one_based_col(1), 0);
        assert_eq!(clamp_one_based_col(0), 0);
        assert_eq!(clamp_one_based_col(-5), 0);
        assert_eq!(clamp_one_based_col(10), 9);

        assert!(!is_valid_line_for_byte(0, 10));
        assert!(is_valid_line_for_byte(1, 10));
        assert!(is_valid_line_for_byte(11, 10));
        assert!(!is_valid_line_for_byte(12, 10));
    }
}
