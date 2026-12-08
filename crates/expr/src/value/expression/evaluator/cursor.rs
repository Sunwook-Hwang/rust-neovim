//! Position builtin state handling uses Rust position conversion directly.
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveBuffer, LiveTabpage, LiveWindow, buf, win,
};

/// `VALID_VIRTCOL` bit of `win_T.w_valid` (formerly `CursorHost::virtual_valid`).
const VALID_VIRTCOL: i32 = 4;
/// `offsetof(buf_T, b_visual_mode_eval)` (formerly `CursorHost::visual_mode`).
const BUFFER_VISUAL_MODE_EVAL: usize = 1456;
const VISUAL_MODE_EVAL: FieldOffset<BufferTag, i32> = FieldOffset::new(BUFFER_VISUAL_MODE_EVAL);

#[inline(always)]
fn split_keep() -> *const *const u8 {
    funcs_retired::native::p_spk.get().cast_const().cast()
}

pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
pub(crate) use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant as update_wanted;

#[derive(Clone, Copy)]
enum BufIndexConv {
    ByteToChar,
    CharToByte,
}

fn first_win_in_tab<'a>(tp: LiveTabpage<'a>) -> Option<LiveWindow<'a>> {
    if crate::value::window::host::curtab_live() == Some(tp) {
        crate::value::window::host::firstwin_live()
    } else {
        tp.first_win()
    }
}

fn find_tab_live<'a>(n: i32) -> Option<LiveTabpage<'a>> {
    if n == 0 {
        return crate::value::window::host::curtab_live();
    }
    if n < 0 {
        return None;
    }
    crate::value::window::host::tabpages_live_iter().nth((n - 1) as usize)
}

fn find_win_live<'a>(arg: &Value) -> Option<LiveWindow<'a>> {
    let val = crate::value::ValueRef::from_value(arg);
    let nr = val.number_strict() as i32;
    if nr >= 1000 {
        return win_by_id_live(val.number_or_zero() as i32);
    }
    if nr < 0 {
        return None;
    }
    if nr == 0 {
        return crate::value::window::host::curwin_live();
    }
    crate::value::window::host::curtab_live()?;
    crate::value::window::host::windows_live_iter().nth((nr - 1) as usize)
}

fn win_by_id_live<'a>(id: i32) -> Option<LiveWindow<'a>> {
    crate::value::window::host::tabpages_live_iter()
        .flat_map(|tab| core::iter::successors(first_win_in_tab(tab), |w| w.next()))
        .find(|w| w.handle() == id)
}

fn find_buf_live<'a>(buf_nr: i32) -> Option<LiveBuffer<'a>> {
    let lookup = if buf_nr == 0 {
        crate::value::window::host::curwin_live().map_or(0, |w| w.read(win::ALT_FNUM))
    } else {
        buf_nr
    };
    (lookup > 0)
        .then(|| crate::value::window::host::buffers_live_iter().find(|b| b.number() == lookup))
        .flatten()
}

#[inline]
fn tv_get_lnum(arg: &Value) -> i32 {
    // SAFETY: `arg` is a live `Value` reference on the editor main thread.
    unsafe { crate::value::expression::reovim_tv_get_lnum(arg) }
}

fn list2fpos(
    arg: &Value,
    pos: &mut Position,
    number: Option<&mut i32>,
    wanted: &mut i32,
    charcol: bool,
) -> bool {
    let curbuf_nr = crate::value::window::host::curbuf_live().map_or(0, |b| b.number());
    let resolve = |buf_nr: i32, line: i32, column: i32| -> Option<i32> {
        let buf = find_buf_live(buf_nr)?;
        if buf.read(buf::MEMFILE).is_null() {
            return None;
        }
        let target_line = if line == 0 {
            super::eval_host::cursor_line()
        } else {
            line
        };
        Some(buf_convert_idx(buf, target_line, column, BufIndexConv::CharToByte).wrapping_add(1))
    };
    super::list2fpos_val(
        arg,
        pos,
        number,
        Some(wanted),
        curbuf_nr,
        charcol.then_some(&resolve as &dyn Fn(i32, i32, i32) -> Option<i32>),
    )
}

#[inline]
fn check_cursor_win(win: LiveWindow<'_>) {
    // SAFETY: `win` is a live `win_T*` on the editor main thread.
    unsafe { check_cursor(win.as_ptr()) };
}

fn var2fpos_win(
    arg: &Value,
    lnum: bool,
    number: &mut i32,
    charcol: bool,
    win: LiveWindow<'_>,
) -> Option<(Position, bool)> {
    // SAFETY: `arg` is a live `Value`, `win` is live, and non-null `fp` points to a live `Position`.
    unsafe {
        let fp = position::reovim_var2fpos(arg, lnum, number, charcol, win.as_ptr().cast());
        if fp.is_null() {
            None
        } else {
            Some((
                *fp,
                fp.cast::<reovim_base::Position>() == win.field_ptr(win::CURSOR),
            ))
        }
    }
}

fn ml_find_line_or_offset_buf(buf: LiveBuffer<'_>, line: i32, offset: Option<&mut i32>) -> i32 {
    let off_ptr = offset.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `buf` is a live `buf_T*` on the editor main thread.
    unsafe { funcs_retired::native::ml_find_line_or_offset(buf.as_ptr(), line, off_ptr, false) }
}

/// Pure Safe Rust grapheme cluster length at the start of `bytes` (`utfc_ptr2len` equivalent).
#[inline]
fn cluster_len_bytes(bytes: &[u8], arabic: bool) -> usize {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    if first < 0x80 && bytes.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    reovim_base::grapheme::cluster_len_slice::<true>(bytes, arabic, |a, b, state| {
        reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
    .min(bytes.len())
    .max(1)
}

fn buf_convert_idx(buf: LiveBuffer<'_>, line: i32, col: i32, conv: BufIndexConv) -> i32 {
    if buf.read(buf::MEMFILE).is_null() {
        return -1;
    }
    let arabic = crate::value::mbyte::arabic_shaping();
    let clamped_line = line.min(buf.line_count());
    crate::storage::memline::native::with_buf_line(buf, clamped_line, |bytes| match conv {
        BufIndexConv::ByteToChar => {
            parser::byteidx_to_charidx_bytes(bytes, col, |rest| cluster_len_bytes(rest, arabic))
        }
        BufIndexConv::CharToByte => {
            parser::charidx_to_byteidx_bytes(bytes, col, |rest| cluster_len_bytes(rest, arabic))
        }
    })
}

fn virtual_col_extra(win: LiveWindow<'_>, buf: LiveBuffer<'_>, pos: Position) -> i32 {
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::storage::memline::native::with_buf_line(buf, pos.line, |line| {
        let Some(tail) = line.get(pos.column as usize..) else {
            return 0;
        };
        if tail.is_empty() {
            return 0;
        }
        let virtcol = win.read(win::VIRTUAL_COLUMN);
        // SAFETY: `win` is live and `tail` is within `ml_get_buf`'s NUL-terminated line buffer.
        let tab_size = unsafe {
            if !funcs_retired::native::virtual_active(win.as_ptr()) {
                return 0;
            }
            crate::upcalls_l5_cursor::reovim_upcall_l5c_win_chartabsize(
                win.as_ptr(),
                tail.as_ptr().cast_mut(),
                virtcol - pos.added,
            )
        };
        if pos.added < tab_size {
            return 0;
        }
        let length = cluster_len_bytes(tail, arabic);
        if tail.len() == length {
            length as i32
        } else {
            0
        }
    })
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
    let curwin = crate::value::window::host::curwin_live();
    let mut window = curwin;
    let mut number = -1;
    let resolved_pos = if current_only {
        window = match args.first() {
            Some(arg0) => find_win_live(arg0),
            None => curwin,
        };
        window.map(|w| {
            let cur = w.read(win::CURSOR);
            let mut pos = Position {
                line: cur.line,
                column: cur.col,
                added: cur.extra,
            };
            if charcol && let Some(buf) = w.buffer() {
                pos.column = buf_convert_idx(buf, pos.line, pos.column, BufIndexConv::ByteToChar);
            }
            pos
        })
    } else {
        curwin.and_then(|cw| var2fpos_win(&args[0], true, &mut number, charcol, cw).map(|(p, _)| p))
    };

    let (line, col, added) = match resolved_pos {
        None => (0, 0, 0),
        Some(pos) => (
            i64::from(pos.line),
            format_one_based_col(pos.column),
            i64::from(pos.added),
        ),
    };

    let curswant = if current_only {
        let is_curwin = window.is_some() && window == curwin;
        let saved = curwin.map(|cw| {
            (
                cw.read(win::SET_CURSWANT),
                cw.read(win::CURSWANT),
                cw.read(win::VIRTUAL_COLUMN),
            )
        });
        if is_curwin {
            // SAFETY: Updates `curwin->w_curswant` on the editor main thread.
            unsafe { update_wanted() };
        }
        let val = window.map_or(0, |w| format_one_based_col(w.read(win::CURSWANT)));
        if is_curwin
            && let Some((saved_set, saved_wanted, saved_virtual)) = saved
            && saved_set != 0
            && let Some(mut cw) = crate::value::window::host::curwin_live_mut()
        {
            cw.write(win::SET_CURSWANT, saved_set);
            cw.write(win::CURSWANT, saved_wanted);
            cw.write(win::VIRTUAL_COLUMN, saved_virtual);
            let valid = cw.read(win::VALID);
            cw.write(win::VALID, valid & !VALID_VIRTCOL);
        }
        Some(val)
    } else {
        None
    };

    let mut list = safe_tv::ListOut::alloc_ret(ret, 4 + isize::from(current_only));
    list.push_number(if number != -1 { i64::from(number) } else { 0 });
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
    if !list2fpos(arg1, &mut pos, Some(&mut number), &mut wanted, charpos) {
        return;
    }
    pos.column = clamp_one_based_col(pos.column);
    match parse_position_target(name.to_bytes()) {
        Some(PositionTarget::Cursor) => {
            if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
                cw.write(
                    win::CURSOR,
                    reovim_base::Position {
                        line: pos.line,
                        col: pos.column,
                        extra: pos.added,
                    },
                );
                if wanted >= 0 {
                    cw.write(win::CURSWANT, wanted - 1);
                    cw.write(win::SET_CURSWANT, 0);
                }
                check_cursor_win(cw.as_ref());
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
    if args[0].kind == LIST {
        let mut pos = Position::default();
        let mut wanted = -1;
        if !list2fpos(&args[0], &mut pos, None, &mut wanted, charcol) {
            safe_tv::emit_error(c"E474: Invalid argument");
            return;
        }
        line = pos.line;
        column = pos.column;
        added = pos.added;
        if wanted >= 0 {
            if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
                cw.write(win::CURSWANT, wanted - 1);
            }
            set_wanted = false;
        }
    } else if args.len() >= 2
        && matches!(args[0].kind, NUMBER | STRING)
        && matches!(args[1].kind, NUMBER | STRING)
    {
        line = tv_get_lnum(&args[0]);
        if line < 0 {
            let mut buf = [0u8; 65];
            let text = safe_tv::get_string_buf(&args[0], &mut buf).unwrap_or(c"");
            safe_tv::emit_string_error(c"E475: Invalid argument: %s", text);
        } else if line == 0 {
            line =
                crate::value::window::host::curwin_live().map_or(0, |cw| cw.read(win::CURSOR).line);
        }
        column = safe_tv::get_number(&args[1]) as i32;
        if charcol && let Some(cb) = crate::value::window::host::curbuf_live() {
            column = buf_convert_idx(cb, line, column, BufIndexConv::CharToByte) + 1;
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
    if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
        let mut cursor = cw.read(win::CURSOR);
        if line > 0 {
            cursor.line = line;
        }
        cursor.col = clamp_one_based_col(column);
        cursor.extra = added;
        cw.write(win::CURSOR, cursor);
        check_cursor_win(cw.as_ref());
        // SAFETY: Adjusts cursor onto a multi-byte character boundary in `curwin` on the main thread.
        unsafe { funcs_retired::native::mb_adjust_cursor() };
        cw.write(win::SET_CURSWANT, i32::from(set_wanted));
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
    if !matches!(args[0].kind, STRING | LIST) {
        safe_tv::emit_arg_error(c"E1222: String or List required for argument %d", 1);
        return;
    }
    if args.len() >= 2 && !safe_tv::check_number_arg(args, 1) {
        return;
    }
    let window = if let Some(arg1) = args.get(1) {
        let Some(win) = win_by_id_live(safe_tv::get_number(arg1) as i32) else {
            return;
        };
        check_cursor_win(win);
        win
    } else {
        let Some(win) = crate::value::window::host::curwin_live() else {
            return;
        };
        win
    };
    let Some(buf) = window.buffer() else {
        return;
    };
    let buf_num = buf.number();
    let mut number = buf_num;
    let mut col = 0;
    if let Some((pos, is_cursor)) = var2fpos_win(&args[0], false, &mut number, charcol, window)
        && number == buf_num
    {
        if pos.column == i32::MAX {
            col = if pos.line <= buf.line_count() {
                crate::storage::memline::native::with_buf_line(buf, pos.line, |line| {
                    line.len() as i32 + 1
                })
            } else {
                i32::MAX
            };
        } else {
            col = pos.column + 1;
            if is_cursor {
                col += virtual_col_extra(window, buf, pos);
            }
        }
    }
    safe_tv::set_number(ret, i64::from(col));
}

/// # Safety
/// Native window layouts and builtin `args` array satisfy `index` bounds.
pub unsafe extern "C" fn reovim_get_optional_window(args: *mut Value, index: i32) -> *mut u8 {
    // SAFETY: Caller supplies valid builtin `args` array with at least `index + 1` elements.
    let arg = unsafe { &*args.offset(index as isize) };
    if arg.kind == UNKNOWN {
        return crate::value::window::host::curwin_live()
            .map_or(ptr::null_mut(), |w| w.as_ptr().cast());
    }
    let Some(win) = find_win_live(arg) else {
        safe_tv::emit_error(c"E957: Invalid window number");
        return ptr::null_mut();
    };
    win.as_ptr().cast()
}

pub(crate) fn reovim_f_line(args: &mut [Value], ret: &mut Value) {
    let curwin = crate::value::window::host::curwin_live();
    let win_id = args.get(1).map(|arg1| safe_tv::get_number(arg1) as i32);
    let mut number = 0;
    let line = if let Some(id) = win_id {
        if let Some(win) = win_by_id_live(id) {
            // SAFETY: `p_spk` is a live NUL-terminated option string on the editor main thread.
            let split_keep_not_cursor = unsafe { **split_keep() != b'c' };
            if split_keep_not_cursor
                || (win.read(win::DIFF) != 0 && curwin.is_some_and(|cw| cw.read(win::DIFF) != 0))
            {
                reovim_base::editor_globals::set_skip_update_topline(true);
            }
            check_cursor_win(win);
            let lnum =
                var2fpos_win(&args[0], true, &mut number, false, win).map_or(0, |(p, _)| p.line);
            reovim_base::editor_globals::set_skip_update_topline(false);
            lnum
        } else {
            0
        }
    } else {
        curwin.map_or(0, |cw| {
            var2fpos_win(&args[0], true, &mut number, false, cw).map_or(0, |(p, _)| p.line)
        })
    };
    safe_tv::set_number(ret, i64::from(line));
}

pub(crate) fn reovim_f_line2byte(args: &mut [Value], ret: &mut Value) {
    let line = tv_get_lnum(&args[0]);
    let mut byte_off = match crate::value::window::host::curbuf_live() {
        Some(buf) if is_valid_line_for_byte(line, buf.line_count()) => {
            i64::from(ml_find_line_or_offset_buf(buf, line, None))
        }
        _ => -1,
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
        crate::value::window::host::curbuf_live().map_or(-1, |buf| {
            ml_find_line_or_offset_buf(buf, 0, Some(&mut offset))
        })
    };
    safe_tv::set_number(ret, i64::from(line));
}

pub(crate) fn reovim_f_charcol(args: &mut [Value], ret: &mut Value) {
    get_col(args, ret, true);
}

pub(crate) fn reovim_f_col(args: &mut [Value], ret: &mut Value) {
    get_col(args, ret, false);
}

fn blank_line(buf: LiveBuffer<'_>, line: i32) -> bool {
    crate::storage::memline::native::with_buf_line(buf, line, is_blank_bytes)
}

fn scan_nonblank_line(arg: &Value, forward: bool) -> i32 {
    let Some(buf) = crate::value::window::host::curbuf_live() else {
        return 0;
    };
    let line = tv_get_lnum(arg);
    let count = buf.line_count();
    if forward {
        if line < 0 {
            return 0;
        }
        (line..=count).find(|&l| !blank_line(buf, l)).unwrap_or(0)
    } else {
        if line < 1 || line > count {
            return 0;
        }
        (1..=line).rev().find(|&l| !blank_line(buf, l)).unwrap_or(0)
    }
}

pub(crate) fn reovim_f_nextnonblank(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, i64::from(scan_nonblank_line(&args[0], true)));
}

pub(crate) fn reovim_f_prevnonblank(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, i64::from(scan_nonblank_line(&args[0], false)));
}

pub(crate) fn reovim_f_gettagstack(args: &mut [Value], ret: &mut Value) {
    let mut ret_val = ValueMut::from_value(ret);
    let Some(mut dict) = ret_val.alloc_dict() else {
        return;
    };
    let window = match args.first() {
        Some(arg0) => find_win_live(arg0),
        None => crate::value::window::host::curwin_live(),
    };
    let Some(win) = window else {
        return;
    };
    // SAFETY: `win` and `dict` are live non-null window/dict pointers on the editor main thread.
    unsafe { funcs_retired::native::get_tagstack(win.as_ptr(), dict.as_ptr().cast()) };
}

pub(crate) fn reovim_f_settagstack(args: &mut [Value], ret: &mut Value) {
    safe_tv::set_number(ret, -1);
    let Some(win) = find_win_live(&args[0]) else {
        return;
    };
    if !safe_tv::check_dict_arg(args, 1) {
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
    // SAFETY: `win` and `d` are live non-null window/dict pointers on the editor main thread.
    if unsafe { funcs_retired::native::set_tagstack(win.as_ptr(), d.cast(), i32::from(action)) }
        == 1
    {
        safe_tv::set_number(ret, 0);
    }
}

pub(crate) fn reovim_f_tabpagebuflist(args: &mut [Value], ret: &mut Value) {
    let first_win = match args.first() {
        Some(arg0) => {
            let Some(tp) = find_tab_live(safe_tv::get_number(arg0) as i32) else {
                return;
            };
            first_win_in_tab(tp)
        }
        None => crate::value::window::host::firstwin_live(),
    };
    let Some(first) = first_win else {
        return;
    };
    let mut out = safe_tv::ListOut::alloc_ret(ret, -3);
    for win in core::iter::successors(Some(first), |w| w.next()) {
        if let Some(buf) = win.buffer() {
            out.push_number(i64::from(buf.number()));
        }
    }
}

pub(crate) fn reovim_f_visualmode(args: &mut [Value], ret: &mut Value) {
    let clear = args.first().is_some_and(safe_tv::is_non_zero);
    let mode = crate::value::window::host::curbuf_live_mut().map_or(0, |mut buf| {
        let mode = buf.read(VISUAL_MODE_EVAL) as u8;
        if clear {
            buf.write(VISUAL_MODE_EVAL, 0);
        }
        mode
    });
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
    let Some(buf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    // SAFETY: `buf` is a live `buf_T*` on the editor main thread.
    let sw = unsafe {
        match col {
            Some(c) => funcs_retired::native::get_sw_value_col(buf.as_ptr(), c, false),
            None => funcs_retired::native::get_sw_value(buf.as_ptr()),
        }
    };
    safe_tv::set_number(ret, i64::from(sw));
}

#[path = "cursor_funcs_retired.rs"]
pub mod cursor_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        PositionTarget, clamp_one_based_col, cluster_len_bytes, format_one_based_col,
        is_blank_bytes, is_valid_line_for_byte, parse_position_target, parse_tagstack_action,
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

    #[test]
    fn cluster_len_bytes_handles_empty_ascii_and_multibyte() {
        assert_eq!(cluster_len_bytes(b"", false), 0);
        assert_eq!(cluster_len_bytes(b"\0x", false), 0);
        assert_eq!(cluster_len_bytes(b"abc", false), 1);
        assert_eq!(cluster_len_bytes("éx".as_bytes(), false), "é".len());
        assert_eq!(cluster_len_bytes("😀x".as_bytes(), false), "😀".len());
    }
}
