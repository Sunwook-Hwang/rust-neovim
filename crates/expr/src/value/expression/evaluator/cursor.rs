//! Position builtin state handling uses Rust position conversion directly.
use super::*;
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowIter, WindowRef, buf, tab, win};

/// `VALID_VIRTCOL` bit of `win_T.w_valid` (formerly `CursorHost::virtual_valid`).
const VALID_VIRTCOL: i32 = 4;
/// `offsetof(buf_T, b_visual_mode_eval)` (formerly `CursorHost::visual_mode`).
const BUFFER_VISUAL_MODE_EVAL: usize = 1456;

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

fn getpos_both(args: &mut [Value], ret: &mut Value, current_only: bool, charcol: bool) {
    // SAFETY: `args` is a valid slice and `current()` window is live on the main thread.
    let (number, line, col, added, curswant) = unsafe {
        let mut fp = ptr::null_mut();
        let mut pos;
        let mut window = *current();
        let mut number = -1;
        if current_only {
            if let Some(arg0) = args.first_mut() {
                window = funcs_retired::native::find_win_by_nr_or_id(arg0);
                if !window.is_null() {
                    fp = WindowRef::from_raw_unchecked(window.cast())
                        .field(win::CURSOR)
                        .cast::<Position>();
                }
            } else {
                fp = WindowRef::from_raw_unchecked((*current()).cast())
                    .field(win::CURSOR)
                    .cast::<Position>();
            }
            if !fp.is_null() && charcol {
                pos = *fp;
                let buffer = WindowRef::from_raw_unchecked(window.cast()).read(win::BUFFER);
                pos.column =
                    parser::reovim_buf_byteidx_to_charidx(buffer, (*fp).line, (*fp).column);
                fp = &mut pos;
            }
        } else {
            fp = position::reovim_var2fpos(&args[0], true, &mut number, charcol, *current());
        }
        let (line, col, added) = if fp.is_null() {
            (0, 0, 0)
        } else {
            (
                i64::from((*fp).line),
                format_one_based_col((*fp).column),
                i64::from((*fp).added),
            )
        };
        let curswant = if current_only {
            let cw = WindowRef::from_raw_unchecked((*current()).cast());
            let saved_set = cw.read(win::SET_CURSWANT);
            let saved_wanted = cw.read(win::CURSWANT);
            let saved_virtual = cw.read(win::VIRTUAL_COLUMN);
            if window == *current() {
                update_wanted();
            }
            let val = if window.is_null() {
                0
            } else {
                format_one_based_col(
                    WindowRef::from_raw_unchecked(window.cast()).read(win::CURSWANT),
                )
            };
            if window == *current() && saved_set != 0 {
                let cw = WindowRef::from_raw_unchecked((*current()).cast());
                cw.write(win::SET_CURSWANT, saved_set);
                cw.write(win::CURSWANT, saved_wanted);
                cw.write(win::VIRTUAL_COLUMN, saved_virtual);
                cw.write(win::VALID, cw.read(win::VALID) & !VALID_VIRTCOL);
            }
            Some(val)
        } else {
            None
        };
        (
            if number != -1 { i64::from(number) } else { 0 },
            line,
            col,
            added,
            curswant,
        )
    };
    let mut list = safe_tv::ListOut::alloc_ret(ret, 4 + isize::from(current_only));
    list.push_number(number);
    list.push_number(line);
    list.push_number(col);
    list.push_number(added);
    if let Some(val) = curswant {
        list.push_number(val);
    }
}

fn set_position(args: &mut [Value], ret: &mut Value, charpos: bool) {
    safe_tv::set_number(ret, -1);
    let [arg0, arg1, ..] = args else {
        return;
    };
    let mut buf = [0u8; 65];
    let Some(name) = safe_tv::get_string_buf(arg0, &mut buf) else {
        return;
    };
    let mut pos = Position::default();
    let mut number = 0;
    let mut wanted = -1;
    // SAFETY: `arg1` is a valid `Value` reference on the editor main thread.
    let ok = unsafe { reovim_list2fpos(arg1, &mut pos, &mut number, &mut wanted, charpos) == 1 };
    if !ok {
        return;
    }
    pos.column = clamp_one_based_col(pos.column);
    match parse_position_target(name.to_bytes()) {
        Some(PositionTarget::Cursor) => {
            // SAFETY: `current()` window is live on the editor main thread.
            unsafe {
                let cw = WindowRef::from_raw_unchecked((*current()).cast());
                cw.field(win::CURSOR).cast::<Position>().write(pos);
                if wanted >= 0 {
                    cw.write(win::CURSWANT, wanted - 1);
                    cw.write(win::SET_CURSWANT, 0);
                }
                check_cursor((*current()).cast());
            }
            safe_tv::set_number(ret, 0);
        }
        Some(PositionTarget::Mark(mark)) => {
            if cursor_funcs_retired::set_mark(i32::from(mark), &mut pos, number) == 1 {
                safe_tv::set_number(ret, 0);
            }
        }
        None => safe_tv::emit_error(c"E474: Invalid argument"),
    }
}

pub(crate) fn reovim_f_getcharpos(args: &mut [Value], ret: &mut Value) {
    getpos_both(args, ret, false, true);
}

pub(crate) fn reovim_f_getcurpos(args: &mut [Value], ret: &mut Value) {
    getpos_both(args, ret, true, false);
}

pub(crate) fn reovim_f_getcursorcharpos(args: &mut [Value], ret: &mut Value) {
    getpos_both(args, ret, true, true);
}

pub(crate) fn reovim_f_getpos(args: &mut [Value], ret: &mut Value) {
    getpos_both(args, ret, false, false);
}

pub(crate) fn reovim_f_setcharpos(args: &mut [Value], ret: &mut Value) {
    set_position(args, ret, true);
}

pub(crate) fn reovim_f_setpos(args: &mut [Value], ret: &mut Value) {
    set_position(args, ret, false);
}

fn set_cursorpos(args: &mut [Value], ret: &mut Value, charcol: bool) {
    safe_tv::set_number(ret, -1);
    let mut added = 0;
    let mut set_wanted = true;
    let mut line;
    let mut column;
    // SAFETY: `args` is a valid slice and `current()` window/buffer are live on the main thread.
    unsafe {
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
                safe_tv::emit_error(c"E474: Invalid argument");
                return;
            }
            line = pos.line;
            column = pos.column;
            added = pos.added;
            if wanted >= 0 {
                WindowRef::from_raw_unchecked((*current()).cast()).write(win::CURSWANT, wanted - 1);
                set_wanted = false;
            }
        } else if args.len() >= 2
            && matches!(args[0].kind, NUMBER | STRING)
            && matches!(args[1].kind, NUMBER | STRING)
        {
            line = crate::value::expression::reovim_tv_get_lnum(&args[0]);
            if line < 0 {
                let mut buf = [0u8; 65];
                let text = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
                safe_tv::emit_string_error(c"E475: Invalid argument: %s", text);
            } else if line == 0 {
                line = WindowRef::from_raw_unchecked((*current()).cast())
                    .read(win::CURSOR)
                    .line;
            }
            column = safe_tv::get_number(&args[1]) as i32;
            if charcol {
                column = parser::reovim_buf_charidx_to_byteidx(*current_buffer(), line, column) + 1;
            }
            if let Some(arg2) = args.get(2) {
                added = safe_tv::get_number(arg2) as i32;
            }
        } else {
            safe_tv::emit_error(c"E474: Invalid argument");
            return;
        }
        if line < 0 || column < 0 || added < 0 {
            return;
        }
        let cw = WindowRef::from_raw_unchecked((*current()).cast());
        let cursor = cw.field(win::CURSOR).cast::<Position>();
        if line > 0 {
            (*cursor).line = line;
        }
        column = clamp_one_based_col(column);
        (*cursor).column = column;
        (*cursor).added = added;
        check_cursor((*current()).cast());
        funcs_retired::native::mb_adjust_cursor();
        WindowRef::from_raw_unchecked((*current()).cast())
            .write(win::SET_CURSWANT, i32::from(set_wanted));
    }
    safe_tv::set_number(ret, 0);
}

pub(crate) fn reovim_f_cursor(args: &mut [Value], ret: &mut Value) {
    set_cursorpos(args, ret, false);
}

pub(crate) fn reovim_f_setcursorcharpos(args: &mut [Value], ret: &mut Value) {
    set_cursorpos(args, ret, true);
}

fn get_col(args: &mut [Value], ret: &mut Value, charcol: bool) {
    // SAFETY: `args` is a valid slice and `current()` window is live on the main thread.
    let col = unsafe {
        if crate::value::expression::reovim_tv_check_for_string_or_list_arg(args.as_mut_ptr(), 0)
            == 0
            || (args.len() >= 2 && !safe_tv::check_number_arg(args, 1))
        {
            return;
        }
        let mut window = *current();
        if let Some(arg1) = args.get(1) {
            let mut tab = ptr::null_mut();
            window =
                funcs_retired::native::win_id2wp_tp(safe_tv::get_number(arg1) as i32, &mut tab);
            if window.is_null() || tab.is_null() {
                return;
            }
            check_cursor(window.cast());
        }
        let win_ref = WindowRef::from_raw_unchecked(window.cast());
        let buffer = win_ref.read(win::BUFFER);
        let buf_ref = BufferRef::from_raw_unchecked(buffer);
        let mut col = 0;
        let mut number = buf_ref.read(buf::NUMBER);
        let fp = position::reovim_var2fpos(&args[0], false, &mut number, charcol, window);
        if !fp.is_null() && number == buf_ref.read(buf::NUMBER) {
            if (*fp).column == i32::MAX {
                if (*fp).line <= buf_ref.read(buf::LINES) {
                    col = crate::storage::memline::native::ml_get_buf_len(buffer, (*fp).line) + 1;
                } else {
                    col = i32::MAX;
                }
            } else {
                col = (*fp).column + 1;
                let cursor = win_ref.field(win::CURSOR).cast::<Position>();
                if funcs_retired::native::virtual_active(window.cast()) && fp == cursor {
                    let text = crate::storage::memline::native::ml_get_buf(buffer, (*cursor).line)
                        .offset((*cursor).column as isize);
                    let virtcol = win_ref.read(win::VIRTUAL_COLUMN);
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
        col
    };
    safe_tv::set_number(ret, i64::from(col));
}

/// # Safety
/// Native window layouts and builtin `args` array satisfy `index` bounds.
pub unsafe extern "C" fn reovim_get_optional_window(args: *mut Value, index: i32) -> *mut u8 {
    // SAFETY: Caller supplies valid builtin `args` array with at least `index + 1` elements.
    let window = unsafe {
        let arg = args.offset(index as isize);
        if (*arg).kind == UNKNOWN {
            return *current();
        }
        funcs_retired::native::find_win_by_nr_or_id(arg)
    };
    if window.is_null() {
        safe_tv::emit_error(c"E957: Invalid window number");
        return ptr::null_mut();
    }
    window
}

pub(crate) fn reovim_f_line(args: &mut [Value], ret: &mut Value) {
    let win_id = args.get(1).map(|arg1| safe_tv::get_number(arg1) as i32);
    // SAFETY: `args` is a valid slice and `current()` window is live on the main thread.
    let line = unsafe {
        let mut number = 0;
        let mut fp = ptr::null_mut();
        if let Some(id) = win_id {
            let mut tab = ptr::null_mut();
            let window = funcs_retired::native::win_id2wp_tp(id, &mut tab);
            if !window.is_null() && !tab.is_null() {
                if **split_keep() != b'c'
                    || (WindowRef::from_raw_unchecked(window.cast()).read(win::DIFF) != 0
                        && WindowRef::from_raw_unchecked((*current()).cast()).read(win::DIFF) != 0)
                {
                    reovim_base::editor_globals::set_skip_update_topline(true);
                }
                check_cursor(window.cast());
                fp = position::reovim_var2fpos(&args[0], true, &mut number, false, window);
                reovim_base::editor_globals::set_skip_update_topline(false);
            }
        } else {
            fp = position::reovim_var2fpos(&args[0], true, &mut number, false, *current());
        }
        if fp.is_null() { 0 } else { (*fp).line }
    };
    safe_tv::set_number(ret, i64::from(line));
}

pub(crate) fn reovim_f_line2byte(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args[0]` is a valid `Value` and `current_buffer()` is a live `buf_T*` on the main thread.
    let mut byte_off = unsafe {
        let line = crate::value::expression::reovim_tv_get_lnum(&args[0]);
        let buffer = *current_buffer();
        let line_count = BufferRef::from_raw_unchecked(buffer).read(buf::LINES);
        if !is_valid_line_for_byte(line, line_count) {
            -1
        } else {
            i64::from(funcs_retired::native::ml_find_line_or_offset(
                buffer,
                line,
                ptr::null_mut(),
                false,
            ))
        }
    };
    if byte_off >= 0 {
        byte_off += 1;
    }
    safe_tv::set_number(ret, byte_off);
}

pub(crate) fn reovim_f_byte2line(args: &mut [Value], ret: &mut Value) {
    let mut offset = (safe_tv::get_number(&args[0]) as i32).wrapping_sub(1);
    let line = if offset < 0 {
        -1
    } else {
        // SAFETY: `current_buffer()` is a live `buf_T*` and `offset` is writable.
        unsafe {
            funcs_retired::native::ml_find_line_or_offset(*current_buffer(), 0, &mut offset, false)
        }
    };
    safe_tv::set_number(ret, i64::from(line));
}

pub(crate) fn reovim_f_charcol(args: &mut [Value], ret: &mut Value) {
    get_col(args, ret, true);
}

pub(crate) fn reovim_f_col(args: &mut [Value], ret: &mut Value) {
    get_col(args, ret, false);
}

fn blank_line(line: i32) -> bool {
    // SAFETY: `line` is within the current buffer's line range and `ml_get_buf` returns a NUL-terminated C string.
    unsafe {
        let p = crate::storage::memline::native::ml_get_buf(*current_buffer(), line);
        is_blank_bytes(core::ffi::CStr::from_ptr(p.cast()).to_bytes())
    }
}

fn scan_nonblank_line(arg: &Value, forward: bool) -> i32 {
    // SAFETY: `arg` is a valid `Value` and `current_buffer()` is a live `buf_T*` on the main thread.
    let (mut line, count) = unsafe {
        (
            crate::value::expression::reovim_tv_get_lnum(arg),
            BufferRef::from_raw_unchecked(*current_buffer()).read(buf::LINES),
        )
    };
    if forward {
        while line >= 0 && line <= count {
            if !blank_line(line) {
                return line;
            }
            line += 1;
        }
    } else if line >= 1 && line <= count {
        while line >= 1 {
            if !blank_line(line) {
                return line;
            }
            line -= 1;
        }
    }
    0
}

pub(crate) fn reovim_f_nextnonblank(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, i64::from(scan_nonblank_line(&args[0], true)));
}

pub(crate) fn reovim_f_prevnonblank(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, i64::from(scan_nonblank_line(&args[0], false)));
}

pub(crate) fn reovim_f_gettagstack(args: &mut [Value], ret: &mut Value) {
    // SAFETY: `args` and `ret` are valid references on the editor main thread.
    unsafe {
        let mut window = *current();
        crate::value::reovim_tv_dict_alloc_ret(ret);
        if let Some(arg0) = args.first_mut() {
            window = funcs_retired::native::find_win_by_nr_or_id(arg0);
            if window.is_null() {
                return;
            }
        }
        funcs_retired::native::get_tagstack(window.cast(), ret.data.dict.cast());
    }
}

pub(crate) fn reovim_f_settagstack(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, -1);
    // SAFETY: `args[0]` is a valid `Value` reference on the editor main thread.
    let window = unsafe { funcs_retired::native::find_win_by_nr_or_id(&mut args[0]) };
    if window.is_null() || !safe_tv::check_dict_arg(args, 1) {
        return;
    }
    let Some(d) = TypvalRef::from_ref(&args[1]).as_dict_ptr() else {
        return;
    };
    let mut action = b'r';
    if args.len() >= 3 {
        if !safe_tv::check_string_arg(args, 2) {
            return;
        }
        let mut buf = [0u8; 65];
        let Some(text) = safe_tv::get_string_buf(&args[2], &mut buf) else {
            return;
        };
        if let Some(parsed) = parse_tagstack_action(text.to_bytes()) {
            action = parsed;
        } else {
            safe_tv::emit_string_error(c"E962: Invalid action: '%s'", text);
            return;
        }
    }
    // SAFETY: `window` and `d` are live non-null window/dict pointers on the editor main thread.
    if unsafe { funcs_retired::native::set_tagstack(window.cast(), d.cast(), i32::from(action)) }
        == 1
    {
        safe_tv::set_number(ret, 0);
    }
}

pub(crate) fn reovim_f_tabpagebuflist(args: &mut [Value], ret: &mut Value) {
    let tab = args
        .first()
        .map(|arg0| find_tab(safe_tv::get_number(arg0) as i32));
    // SAFETY: `current_tab()`, `first_window()`, and non-null `TabpageRef`/`WindowIter`/`BufferRef` are live.
    let buf_nums: Option<Vec<i64>> = unsafe {
        let first_win = match tab {
            Some(tab_ptr) if !tab_ptr.is_null() => {
                if tab_ptr.cast::<c_void>() == *current_tab() {
                    *first_window()
                } else {
                    TabpageRef::from_raw_unchecked(tab_ptr.cast())
                        .read(tab::FIRST)
                        .cast::<u8>()
                }
            }
            Some(_) => ptr::null_mut(),
            None => *first_window(),
        };
        if first_win.is_null() {
            None
        } else {
            let mut nums = Vec::new();
            for win_ref in WindowIter::from_raw(first_win.cast()) {
                let buffer = win_ref.as_live().read(win::BUFFER);
                let num = BufferRef::from_raw_unchecked(buffer).read(buf::NUMBER);
                nums.push(i64::from(num));
            }
            Some(nums)
        }
    };
    if let Some(nums) = buf_nums {
        let mut out = safe_tv::ListOut::alloc_ret(ret, -3);
        for num in nums {
            out.push_number(num);
        }
    }
}

pub(crate) fn reovim_f_visualmode(args: &mut [Value], ret: &mut Value) {
    let clear = args.first().is_some_and(safe_tv::is_non_zero);
    // SAFETY: `current_buffer()` is a live `buf_T*` on the main thread; `BUFFER_VISUAL_MODE_EVAL` is its `i32` field.
    let mode = unsafe {
        let slot = (*current_buffer())
            .cast::<u8>()
            .add(BUFFER_VISUAL_MODE_EVAL)
            .cast::<i32>();
        let mode = *slot as u8;
        if clear {
            *slot = 0;
        }
        mode
    };
    let buf = [mode];
    let len = usize::from(mode != 0);
    safe_tv::set_string_bytes(ret, &buf[..len]);
}

pub(crate) fn reovim_f_shiftwidth(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, 0);
    let col = args.first().map(|arg0| safe_tv::get_number(arg0) as i32);
    if let Some(c) = col
        && c < 0
    {
        return;
    }
    // SAFETY: `current_buffer()` is a live `buf_T*` on the editor main thread.
    let sw = unsafe {
        match col {
            Some(c) => funcs_retired::native::get_sw_value_col(*current_buffer(), c, false),
            None => funcs_retired::native::get_sw_value(*current_buffer()),
        }
    };
    safe_tv::set_number(ret, i64::from(sw));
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
